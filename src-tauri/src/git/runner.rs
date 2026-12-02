//! The only place in GitSauro that spawns processes.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::error::{GitError, Result};

/// Minimum supported Git version (major, minor).
pub const MIN_VERSION: (u32, u32) = (2, 30);

/// Git executable chosen in the settings; `None` means `git` from PATH.
static GIT_PATH: RwLock<Option<PathBuf>> = RwLock::new(None);
/// Environment that routes credential prompts to the UI, set once at startup.
static ASKPASS_ENV: OnceLock<Vec<(OsString, OsString)>> = OnceLock::new();
/// Git processes running now, and when the last one ended (ms since the epoch).
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static LAST_END: AtomicU64 = AtomicU64::new(0);
/// Limits in seconds: a local command's total run time, and a network command's
/// time without any output. Generous by default: commit signing may wait for a PIN.
static LOCAL_TIMEOUT: AtomicU64 = AtomicU64::new(300);
static NETWORK_IDLE_TIMEOUT: AtomicU64 = AtomicU64::new(300);

/// Sets both timeouts in seconds (minimum 5).
pub fn set_timeouts(local: u64, network_idle: u64) {
    LOCAL_TIMEOUT.store(local.max(5), Ordering::Relaxed);
    NETWORK_IDLE_TIMEOUT.store(network_idle.max(5), Ordering::Relaxed);
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Marks a git process as running for as long as it lives.
struct Activity;
impl Activity {
    fn start() -> Activity {
        ACTIVE.fetch_add(1, Ordering::SeqCst);
        Activity
    }
}
impl Drop for Activity {
    fn drop(&mut self) {
        LAST_END.store(now_ms(), Ordering::SeqCst);
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

/// True while GitSauro runs git or within `window` after it finished: file
/// changes seen then are most likely GitSauro's own.
pub fn busy_within(window: Duration) -> bool {
    ACTIVE.load(Ordering::SeqCst) > 0
        || now_ms().saturating_sub(LAST_END.load(Ordering::SeqCst)) < window.as_millis() as u64
}

/// Uses `path` as the git executable (`None`: from PATH) after checking its version.
pub fn set_git_path(path: Option<PathBuf>) -> Result<String> {
    let old = std::mem::replace(
        &mut *GIT_PATH
            .write()
            .map_err(|_| std::io::Error::other("lock"))?,
        path,
    );
    let checked = check_version();
    if checked.is_err() {
        *GIT_PATH
            .write()
            .map_err(|_| std::io::Error::other("lock"))? = old;
    }
    checked
}

/// Makes network commands ask credentials through `helper` (see `crate::askpass`).
pub fn set_askpass_env(env: Vec<(OsString, OsString)>) {
    let _ = ASKPASS_ENV.set(env);
}

/// Runs `git <args>` in `repo` and returns stdout. Fails unless the exit code is 0.
pub fn run(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    run_with(repo, args, None, &[0])
}

/// Runs `git <args>` in `repo`, optionally feeding `stdin`, and accepts any exit
/// code listed in `ok_codes` (e.g. `diff --no-index` exits 1 when files differ).
pub fn run_with(
    repo: &Path,
    args: &[&str],
    stdin: Option<&[u8]>,
    ok_codes: &[i32],
) -> Result<Vec<u8>> {
    run_env(repo, args, stdin, ok_codes, &[])
}

/// Like [`run_with`], with extra environment variables (e.g. `GIT_SEQUENCE_EDITOR`).
pub fn run_env(
    repo: &Path,
    args: &[&str],
    stdin: Option<&[u8]>,
    ok_codes: &[i32],
    env: &[(&str, &std::ffi::OsStr)],
) -> Result<Vec<u8>> {
    let limit = Duration::from_secs(LOCAL_TIMEOUT.load(Ordering::Relaxed));
    exec(repo, args, stdin, ok_codes, env, Some(limit))
}

/// Runs a command that waits on the user (e.g. an external merge tool): no time limit.
pub fn run_untimed(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    exec(repo, args, None, &[0], &[], None)
}

fn exec(
    repo: &Path,
    args: &[&str],
    stdin: Option<&[u8]>,
    ok_codes: &[i32],
    env: &[(&str, &std::ffi::OsStr)],
    limit: Option<Duration>,
) -> Result<Vec<u8>> {
    let _activity = Activity::start();
    let mut cmd = base_command();
    cmd.envs(env.iter().copied());
    cmd.current_dir(repo)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(spawn_error)?;

    // Feed stdin from another thread so a large input can't deadlock against a full stdout pipe.
    let writer = match (stdin, child.stdin.take()) {
        (Some(data), Some(mut pipe)) => {
            let data = data.to_vec();
            Some(std::thread::spawn(move || pipe.write_all(&data)))
        }
        _ => None,
    };
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        })
    };
    let out_t = read(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err_t = read(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    // Poll with a growing pause: fast commands return within a millisecond or two.
    let started = std::time::Instant::now();
    let mut pause = Duration::from_micros(200);
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if limit.is_some_and(|l| started.elapsed() > l) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(GitError::Timeout(args.join(" ")));
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    };
    let reader_err = || std::io::Error::other("output reader panicked");
    let out = std::process::Output {
        status,
        stdout: out_t.join().map_err(|_| reader_err())?,
        stderr: err_t.join().map_err(|_| reader_err())?,
    };
    if let Some(w) = writer {
        w.join()
            .map_err(|_| GitError::Io(std::io::Error::other("stdin writer panicked")))??;
    }

    match out.status.code() {
        Some(code) if ok_codes.contains(&code) => Ok(out.stdout),
        code => Err(GitError::Failed {
            args: args.join(" "),
            code,
            stderr: String::from_utf8_lossy(&out.stderr).trim_end().to_string(),
        }
        .classify()),
    }
}

/// A git process whose stdout is read on demand (the history walk); killed when dropped.
/// Not counted as activity: it only reads, so the watcher needn't ignore anything for it.
#[derive(Debug)]
pub struct Stream {
    child: Child,
    out: BufReader<ChildStdout>,
    err: Option<std::thread::JoinHandle<Vec<u8>>>,
    args: String,
}

impl Stream {
    /// Next NUL-terminated field (without the NUL), or `None` once git exited successfully.
    pub fn next_field(&mut self) -> Result<Option<Vec<u8>>> {
        let mut buf = Vec::new();
        if self.out.read_until(0, &mut buf)? > 0 {
            if buf.last() == Some(&0) {
                buf.pop();
            }
            return Ok(Some(buf));
        }
        let status = self.child.wait()?;
        let stderr = self
            .err
            .take()
            .and_then(|t| t.join().ok())
            .unwrap_or_default();
        if status.success() {
            return Ok(None);
        }
        Err(GitError::Failed {
            args: self.args.clone(),
            code: status.code(),
            stderr: String::from_utf8_lossy(&stderr).trim_end().to_string(),
        }
        .classify())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts git with its stdout left for the caller to read through [`Stream`].
pub fn spawn_stream(repo: &Path, args: &[&str]) -> Result<Stream> {
    let mut child = base_command()
        .current_dir(repo)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(spawn_error)?;
    let out = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("no stdout"))?;
    // Drain stderr on a thread so a chatty git can't block on a full pipe.
    let err = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = e.read_to_end(&mut buf);
            buf
        })
    });
    Ok(Stream {
        child,
        out: BufReader::with_capacity(1 << 16, out),
        err,
        args: args.join(" "),
    })
}

/// Runs a long operation (fetch, pull, push, clone), reporting each progress line
/// from stderr to `on_progress` and killing git as soon as `cancel` becomes true.
pub fn run_streaming(
    repo: &Path,
    args: &[&str],
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(&str),
) -> Result<Vec<u8>> {
    let _activity = Activity::start();
    let mut cmd = base_command();
    if let Some(env) = ASKPASS_ENV.get() {
        cmd.envs(env.iter().map(|(k, v)| (k, v)));
    }
    let mut child = cmd
        .current_dir(repo)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(spawn_error)?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("no stdout"))?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| std::io::Error::other("no stderr"))?;
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        stdout.read_to_end(&mut buf).map(|_| buf)
    });
    let (tx, rx) = mpsc::channel::<String>();
    let err_thread = std::thread::spawn(move || {
        let (mut all, mut line, mut chunk) = (Vec::new(), Vec::new(), [0u8; 4096]);
        while let Ok(n) = stderr.read(&mut chunk) {
            if n == 0 {
                break;
            }
            all.extend_from_slice(&chunk[..n]);
            // Progress meters redraw with \r; treat it like a line break.
            for &b in &chunk[..n] {
                if b == b'\r' || b == b'\n' {
                    if !line.is_empty() {
                        let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                        line.clear();
                    }
                } else {
                    line.push(b);
                }
            }
        }
        all
    });

    let mut cancelled = false;
    let mut timed_out = false;
    let idle_limit = Duration::from_secs(NETWORK_IDLE_TIMEOUT.load(Ordering::Relaxed));
    let mut last_output = std::time::Instant::now();
    loop {
        if !cancelled && cancel.load(Ordering::Relaxed) {
            cancelled = true;
            let _ = child.kill();
        }
        if !timed_out && !cancelled && last_output.elapsed() > idle_limit {
            timed_out = true;
            let _ = child.kill();
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(l) => {
                last_output = std::time::Instant::now();
                on_progress(&l)
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait()?;
    let stdout = out_thread
        .join()
        .map_err(|_| std::io::Error::other("stdout reader panicked"))??;
    let stderr = err_thread
        .join()
        .map_err(|_| std::io::Error::other("stderr reader panicked"))?;
    if cancelled {
        return Err(GitError::Cancelled);
    }
    if timed_out {
        return Err(GitError::Timeout(args.join(" ")));
    }
    match status.code() {
        Some(0) => Ok(stdout),
        code => Err(GitError::Failed {
            args: args.join(" "),
            code,
            stderr: String::from_utf8_lossy(&stderr).trim_end().to_string(),
        }
        .classify()),
    }
}

/// Extracts a percentage from a git progress line such as `Receiving objects:  45% (9/20)`.
pub fn progress_percent(line: &str) -> Option<u8> {
    let pct = line.find('%')?;
    let start = line[..pct]
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    line[start..pct].parse().ok()
}

/// Checks that git is installed and recent enough; returns its version string.
pub fn check_version() -> Result<String> {
    let out = base_command()
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(spawn_error)?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let found = parse_version(&text).ok_or_else(|| GitError::Parse(text.clone()))?;
    if found < MIN_VERSION {
        return Err(GitError::TooOld { found: text });
    }
    Ok(text)
}

/// Extracts (major, minor) from `git --version` output such as
/// `git version 2.43.0.windows.1` or `git version 2.39.5 (Apple Git-154)`.
fn parse_version(text: &str) -> Option<(u32, u32)> {
    let v = text.strip_prefix("git version ")?;
    let mut parts = v.split(|c: char| !c.is_ascii_digit());
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

fn base_command() -> Command {
    let program = GIT_PATH
        .read()
        .ok()
        .and_then(|p| p.clone())
        .unwrap_or_else(|| "git".into());
    let mut cmd = Command::new(program);
    // Stable, uncolored, non-interactive output that is safe to parse.
    // diff3 markers keep the base text, so the conflict editor can always show three columns.
    cmd.args([
        "-c",
        "color.ui=false",
        // Per-command color settings outrank color.ui, so they're forced off too.
        "-c",
        "color.diff=false",
        "-c",
        "color.status=false",
        "-c",
        "color.branch=false",
        "-c",
        "color.decorate=false",
        "-c",
        "color.grep=false",
        "-c",
        "core.quotepath=false",
        "-c",
        "merge.conflictStyle=diff3",
        // Signature lines would land in front of the parsed --format output.
        "-c",
        "log.showSignature=false",
    ])
    // Paths from the UI are file names, never patterns: "[ab].txt" must not match a.txt.
    .env("GIT_LITERAL_PATHSPECS", "1")
    .env("LC_ALL", "C")
    .env("GIT_TERMINAL_PROMPT", "0")
    // Read-only commands (status) must not rewrite the index: the watcher would see it.
    .env("GIT_OPTIONAL_LOCKS", "0")
    // ":" makes git skip the editor (merge messages keep their default text) instead of hanging.
    .env("GIT_EDITOR", ":");
    // Inherited from a parent git (a hook, direnv…) these would redirect every command to another repo.
    for v in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_COMMON_DIR",
        "GIT_NAMESPACE",
        "GIT_CEILING_DIRECTORIES",
        "GIT_PREFIX",
    ] {
        cmd.env_remove(v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn spawn_error(e: std::io::Error) -> GitError {
    if e.kind() == ErrorKind::NotFound {
        GitError::NotInstalled
    } else {
        GitError::Io(e)
    }
}

/// Turns a plain failure into [`GitError::HookFailed`] when one of `hooks` is installed,
/// so the UI can say a hook (not git) refused. Bypassing it stays the user's choice.
pub fn blame_hook(repo: &Path, hooks: &[&str], err: GitError) -> GitError {
    let GitError::Failed { stderr, .. } = &err else {
        return err;
    };
    for hook in hooks {
        let rel = format!("hooks/{hook}");
        if let Ok(out) = run(repo, &["rev-parse", "--git-path", &rel]) {
            let path = repo.join(String::from_utf8_lossy(&out).trim());
            if path.is_file() {
                return GitError::HookFailed {
                    hook: hook.to_string(),
                    stderr: stderr.clone(),
                };
            }
        }
    }
    err
}

/// Which installer instructions fit this machine.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SystemInfo {
    /// "macos", "windows" or "linux".
    pub os: &'static str,
    /// Linux distribution family from /etc/os-release (ID and ID_LIKE), lowercase.
    pub distro: Vec<String>,
}

pub fn system_info() -> SystemInfo {
    let distro = std::fs::read_to_string("/etc/os-release")
        .map(|s| parse_os_release(&s))
        .unwrap_or_default();
    SystemInfo {
        os: std::env::consts::OS,
        distro,
    }
}

/// ID and ID_LIKE values of an os-release file.
pub fn parse_os_release(s: &str) -> Vec<String> {
    s.lines()
        .filter_map(|l| l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")))
        .flat_map(|v| {
            v.trim_matches('"')
                .split_whitespace()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// macOS: opens Apple's installer for the command line tools (which include git).
/// Fixed program and arguments; nothing comes from the frontend.
pub fn install_apple_tools() -> Result<()> {
    if !cfg!(target_os = "macos") {
        return Err(GitError::InvalidInput("only available on macOS".into()));
    }
    Command::new("/usr/bin/xcode-select")
        .arg("--install")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(GitError::Io)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_distro_family() {
        let ids = super::parse_os_release(
            "NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
        );
        assert_eq!(ids, vec!["linuxmint", "ubuntu", "debian"]);
    }

    use super::{exec, parse_version, progress_percent, GitError};
    use std::time::Duration;

    #[test]
    fn local_timeout_kills_git() {
        let dir = std::env::temp_dir();
        let r = exec(
            &dir,
            &["help", "-a"],
            None,
            &[0],
            &[],
            Some(Duration::from_nanos(1)),
        );
        assert!(matches!(r, Err(GitError::Timeout(_))), "{r:?}");
        assert!(exec(&dir, &["--version"], None, &[0], &[], None).is_ok());
    }

    #[test]
    fn parses_progress() {
        assert_eq!(progress_percent("Receiving objects:  45% (9/20)"), Some(45));
        assert_eq!(
            progress_percent("remote: Counting objects: 100% (3/3), done."),
            Some(100)
        );
        assert_eq!(progress_percent("From github.com:x/y"), None);
    }

    #[test]
    fn parses_version_strings() {
        assert_eq!(
            parse_version("git version 2.54.0 (Apple Git-157)"),
            Some((2, 54))
        );
        assert_eq!(parse_version("git version 2.43.0.windows.1"), Some((2, 43)));
        assert_eq!(parse_version("git version 2.30.0"), Some((2, 30)));
        assert_eq!(parse_version("nonsense"), None);
    }
}
