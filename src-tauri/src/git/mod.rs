//! Git operations, built on the system `git` binary via [`runner`].

pub mod blame;
pub mod blob;
pub mod branch;
pub mod commit;
pub mod conflict;
pub mod diff;
pub mod error;
pub mod gitflow;
pub mod index;
pub mod lfs;
pub mod log;
pub mod merge;
pub mod rebase;
pub mod reflog;
pub mod remote;
pub mod repo;
pub mod runner;
pub mod stash;
pub mod status;
pub mod tag;
pub mod worktree;

use std::path::{Component, Path, PathBuf};

pub use error::{GitError, Result};

/// Resolves `path` to the root of the working tree that contains it.
pub fn open(path: &str) -> Result<PathBuf> {
    let dir = Path::new(path);
    if !dir.is_dir() {
        return Err(GitError::NotARepo(path.to_string()));
    }
    let out = runner::run(dir, &["rev-parse", "--show-toplevel"])
        .map_err(|_| GitError::NotARepo(path.to_string()))?;
    let root = String::from_utf8_lossy(&out).trim_end().to_string();
    Ok(PathBuf::from(root))
}

/// Rejects paths from the frontend that could escape the repository or be read as options.
pub fn check_rel_path(path: &str) -> Result<()> {
    let bad = || GitError::InvalidInput(format!("path not allowed: {path:?}"));
    if path.is_empty() || path.contains('\0') {
        return Err(bad());
    }
    if !Path::new(path)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(bad());
    }
    Ok(())
}

/// Accepts only full or abbreviated hex object ids, so a hash can't be read as an option or revision expression.
pub fn check_hash(hash: &str) -> Result<()> {
    if (4..=64).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(GitError::InvalidInput(format!("not a commit id: {hash:?}")))
    }
}

#[cfg(test)]
mod tests {
    use super::check_rel_path;

    #[test]
    fn path_validation() {
        for ok in ["a.txt", "dir/a b.txt", "è/ü.rs", "-weird"] {
            assert!(check_rel_path(ok).is_ok(), "{ok}");
        }
        for bad in ["", "../x", "a/../../x", "/etc/passwd", "./a", "a\0b"] {
            assert!(check_rel_path(bad).is_err(), "{bad}");
        }
    }
}
