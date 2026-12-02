//! Raw file contents for previews (images), base64-encoded for the webview.

use std::path::Path;

use super::error::{GitError, Result};
use super::{check_hash, check_rel_path, runner};

/// Biggest file we'll send to the UI.
const MAX: usize = 20 * 1024 * 1024;

/// Where to read a file from.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Source {
    /// The version in a commit.
    Commit { hash: String },
    /// The staged version.
    Index,
    /// The file on disk.
    Worktree,
}

/// Contents of `path` from `source`, base64-encoded; `None` when it doesn't exist there or is too big.
pub fn read(repo: &Path, path: &str, source: Source) -> Result<Option<String>> {
    check_rel_path(path)?;
    let bytes = match source {
        Source::Worktree => match std::fs::read(repo.join(path)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        },
        Source::Commit { hash } => {
            check_hash(&hash)?;
            blob(repo, &format!("{hash}:{path}"))?.unwrap_or_default()
        }
        Source::Index => blob(repo, &format!(":{path}"))?.unwrap_or_default(),
    };
    Ok((!bytes.is_empty() && bytes.len() <= MAX).then(|| base64(&bytes)))
}

/// Largest file the in-app editor opens.
pub const EDIT_MAX: u64 = 2 * 1024 * 1024;

/// Resolves a working-tree file for the editor. Refuses paths under `.git` and paths that
/// pass through a symlink, so reads and writes can't reach outside the repository.
fn worktree_target(repo: &Path, path: &str) -> Result<std::path::PathBuf> {
    check_rel_path(path)?;
    let rel = Path::new(path);
    let bad = |why: &str| GitError::InvalidInput(format!("cannot edit {path:?}: {why}"));
    if rel
        .components()
        .next()
        .is_some_and(|c| c.as_os_str().eq_ignore_ascii_case(".git"))
    {
        return Err(bad("inside .git"));
    }
    let target = repo.join(rel);
    let mut cur = repo.to_path_buf();
    for c in rel.components() {
        cur.push(c);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => return Err(bad("symbolic link")),
            Ok(m) if cur != target && !m.is_dir() => return Err(bad("not a directory")),
            Ok(m) if cur == target && m.is_dir() => return Err(bad("is a directory")),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(target)
}

/// UTF-8 text of a working-tree file for editing ("" if missing). Errors instead of
/// returning partial or lossy text, since saving it back would destroy content.
pub fn read_worktree_text(repo: &Path, path: &str) -> Result<String> {
    let target = worktree_target(repo, path)?;
    match std::fs::metadata(&target) {
        Ok(m) if m.len() > EDIT_MAX => {
            return Err(GitError::InvalidInput(format!(
                "{path:?} is too big to edit here"
            )))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        _ => {}
    }
    let bytes = std::fs::read(&target)?;
    if bytes.contains(&0) {
        return Err(GitError::InvalidInput(format!("{path:?} is binary")));
    }
    String::from_utf8(bytes)
        .map_err(|_| GitError::InvalidInput(format!("{path:?} is not UTF-8 text")))
}

/// Overwrites (or creates) a working-tree file with `content`.
pub fn write_worktree(repo: &Path, path: &str, content: &str) -> Result<()> {
    let target = worktree_target(repo, path)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(target, content)?;
    Ok(())
}

fn blob(repo: &Path, spec: &str) -> Result<Option<Vec<u8>>> {
    match runner::run(repo, &["cat-file", "blob", spec]) {
        Ok(b) => Ok(Some(b)),
        Err(GitError::Failed { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Standard base64 with padding.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_rfc4648() {
        for (i, o) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(super::base64(i.as_bytes()), o);
        }
    }
}
