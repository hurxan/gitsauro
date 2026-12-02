//! Dev tool for UI testing in a plain browser: serves the Git layer over HTTP on
//! 127.0.0.1 so `tests/ui/index.html` can run the real frontend against a real
//! repository without the Tauri window. Not shipped; run with
//! `cargo run --example ui_bridge -- <repo> [port]`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;

use gitsauro_lib::git::{self, error::GitError};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

fn arg<T: DeserializeOwned>(a: &Value, k: &str) -> Result<T, GitError> {
    serde_json::from_value(a.get(k).cloned().unwrap_or(Value::Null))
        .map_err(|e| GitError::InvalidInput(format!("{k}: {e}")))
}

fn ok<T: serde::Serialize>(r: Result<T, GitError>) -> Result<Value, GitError> {
    r.map(|v| serde_json::to_value(v).unwrap_or(Value::Null))
}

struct Bridge {
    repo: PathBuf,
    walk: git::log::LogWalk,
}

impl Bridge {
    fn call(&mut self, cmd: &str, a: &Value) -> Result<Value, GitError> {
        let r = self.repo.clone();
        let r = r.as_path();
        match cmd {
            "git_version" => ok(git::runner::check_version()),
            "open_repo" => {
                self.repo = git::open(&arg::<String>(a, "path")?)?;
                ok(Ok(self.repo.to_string_lossy().into_owned()))
            }
            "status" => ok(git::status::status(r)),
            "diff_file" => ok(git::diff::diff_file(
                r,
                &arg::<String>(a, "path")?,
                arg::<Option<String>>(a, "origPath")?.as_deref(),
                arg(a, "side")?,
            )),
            "stage" => ok(git::index::stage(r, &arg::<Vec<String>>(a, "paths")?)),
            "unstage" => ok(git::index::unstage(r, &arg::<Vec<String>>(a, "paths")?)),
            "commit" => ok(git::commit::commit(
                r,
                &arg::<String>(a, "message")?,
                arg(a, "amend")?,
            )),
            "head_message" => ok(git::commit::head_message(r)),
            "log_page" => {
                if arg::<bool>(a, "reset")? {
                    let f = arg::<Option<git::log::LogFilter>>(a, "filter")?.unwrap_or_default();
                    self.walk = git::log::LogWalk::with_filter(r, f)?;
                }
                ok(self.walk.next_page(r, 500))
            }
            "refs" => ok(git::log::refs(r)),
            "commit_detail" => ok(git::log::commit_detail(r, &arg::<String>(a, "hash")?)),
            "compare" => ok(git::log::compare(
                r,
                &arg::<String>(a, "from")?,
                arg::<Option<String>>(a, "to")?.as_deref(),
            )),
            "compare_file_diff" => ok(git::log::compare_file_diff(
                r,
                &arg::<String>(a, "from")?,
                arg::<Option<String>>(a, "to")?.as_deref(),
                &arg::<String>(a, "path")?,
                arg::<Option<String>>(a, "origPath")?.as_deref(),
            )),
            "commit_file_diff" => ok(git::log::commit_file_diff(
                r,
                &arg::<String>(a, "hash")?,
                &arg::<String>(a, "path")?,
                arg::<Option<String>>(a, "origPath")?.as_deref(),
            )),
            "search" => ok(git::log::search(
                r,
                arg(a, "field")?,
                &arg::<String>(a, "query")?,
                1000,
            )),
            "create_branch" => ok(git::branch::create(
                r,
                &arg::<String>(a, "name")?,
                arg::<Option<String>>(a, "start")?.as_deref(),
                arg(a, "checkout")?,
            )),
            "checkout_branch" => ok(git::branch::checkout(r, &arg::<String>(a, "name")?)),
            "remotes" => ok(git::remote::list(r)),
            "stashes" => ok(git::stash::list(r)),
            "submodules" => ok(git::worktree::submodules(r)),
            "worktrees" => ok(git::worktree::worktrees(r)),
            "last_action" => ok(git::reflog::last_action(r)),
            "undo" => ok(git::reflog::undo(r, &arg(a, "expected")?)),
            "identity" => ok(git::reflog::identity(r)),
            "set_identity" => ok(git::reflog::set_identity(
                r,
                &arg::<String>(a, "name")?,
                &arg::<String>(a, "email")?,
                arg(a, "global")?,
            )),
            "reflog" => ok(git::reflog::reflog(r, 300)),
            "blame" => ok(git::blame::blame(
                r,
                &arg::<String>(a, "path")?,
                arg::<Option<String>>(a, "rev")?.as_deref(),
            )),
            "file_history" => ok(git::blame::file_history(r, &arg::<String>(a, "path")?)),
            "conflict_file" => ok(git::conflict::load(r, &arg::<String>(a, "path")?)),
            "resolve_conflict" => ok(git::conflict::resolve(
                r,
                &arg::<String>(a, "path")?,
                arg(a, "how")?,
            )),
            "read_blob" => ok(git::blob::read(
                r,
                &arg::<String>(a, "path")?,
                arg(a, "source")?,
            )),
            "rebase_todo" => ok(git::rebase::todo(r, &arg::<String>(a, "base")?)),
            "merge" => ok(git::merge::merge(
                r,
                &arg::<String>(a, "rev")?,
                arg(a, "mode")?,
            )),
            "control_operation" => ok(git::merge::control(r, arg(a, "action")?)),
            "discard" => ok(git::index::discard(r, &arg::<Vec<String>>(a, "paths")?)),
            "apply_selection" => ok(git::index::apply_selection(
                r,
                &arg::<String>(a, "path")?,
                arg(a, "action")?,
                arg(a, "hunk")?,
                &arg::<String>(a, "header")?,
                arg::<Option<Vec<usize>>>(a, "lines")?.as_deref(),
            )),
            "stash_push" => ok(git::stash::push(
                r,
                &arg::<String>(a, "message")?,
                arg(a, "includeUntracked")?,
                &arg::<Vec<String>>(a, "paths")?,
            )),
            "stash_act" => ok(git::stash::act(
                r,
                arg(a, "index")?,
                &arg::<String>(a, "hash")?,
                arg(a, "action")?,
            )),
            "rebase_interactive" => ok(git::rebase::interactive(
                r,
                &arg::<String>(a, "base")?,
                &arg::<Vec<git::rebase::Step>>(a, "steps")?,
            )),
            "set_timeouts" | "set_git_path" | "askpass_reply" | "cancel_operation" => {
                Ok(Value::Null)
            }
            other => Err(GitError::InvalidInput(format!(
                "ui_bridge: command not bridged: {other}"
            ))),
        }
    }
}

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let repo =
        git::open(&args.next().unwrap_or_else(|| ".".into())).map_err(std::io::Error::other)?;
    let port = args.next().unwrap_or_else(|| "1430".into());
    let listener = TcpListener::bind(format!("127.0.0.1:{port}"))?;
    eprintln!("ui_bridge: {} on http://127.0.0.1:{port}", repo.display());
    let mut bridge = Bridge {
        repo,
        walk: Default::default(),
    };
    for stream in listener.incoming() {
        let mut stream = stream?;
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut len = 0usize;
        let mut line = String::new();
        let mut first = String::new();
        reader.read_line(&mut first)?;
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 || line == "\r\n" {
                break;
            }
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0; len];
        reader.read_exact(&mut body)?;
        let reply = if first.starts_with("OPTIONS") {
            Value::Null
        } else {
            let req: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let cmd = req["cmd"].as_str().unwrap_or("");
            match bridge.call(cmd, &req["args"]) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            }
        };
        let text = reply.to_string();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: http://localhost:1420\r\nAccess-Control-Allow-Headers: content-type\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
            text.len()
        )?;
    }
    Ok(())
}
