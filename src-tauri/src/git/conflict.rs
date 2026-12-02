//! Data for resolving a conflicted file: the three stages and the working copy.

use std::path::Path;

use serde::Serialize;

use super::error::{GitError, Result};
use super::{check_rel_path, runner};

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFile {
    /// Common ancestor (stage 1); `None` when both sides added the file.
    pub base: Option<String>,
    /// Our version (stage 2); `None` when we deleted it.
    pub ours: Option<String>,
    /// Their version (stage 3); `None` when they deleted it.
    pub theirs: Option<String>,
    /// Working-tree file with conflict markers; `None` if it doesn't exist.
    pub merged: Option<String>,
    /// Some version isn't valid UTF-8 text: resolve by picking a whole side.
    pub binary: bool,
}

/// Reads a stage of the index; `None` if that stage is absent.
fn stage(repo: &Path, n: u8, path: &str) -> Result<Option<Vec<u8>>> {
    let spec = format!(":{n}:{path}");
    match runner::run(repo, &["cat-file", "blob", &spec]) {
        Ok(b) => Ok(Some(b)),
        Err(GitError::Failed { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Loads every version of the conflicted `path`.
pub fn load(repo: &Path, path: &str) -> Result<ConflictFile> {
    check_rel_path(path)?;
    let stages = [
        stage(repo, 1, path)?,
        stage(repo, 2, path)?,
        stage(repo, 3, path)?,
    ];
    if stages.iter().all(Option::is_none) {
        return Err(GitError::InvalidInput(format!("{path} is not in conflict")));
    }
    let merged = std::fs::read(repo.join(path)).ok();
    let mut binary = false;
    let mut text = |b: Option<Vec<u8>>| {
        b.and_then(|b| match String::from_utf8(b) {
            Ok(s) if !s.contains('\0') => Some(s),
            _ => {
                binary = true;
                None
            }
        })
    };
    let [b, o, t] = stages;
    let (base, ours, theirs, merged) = (text(b), text(o), text(t), text(merged));
    Ok(ConflictFile {
        base,
        ours,
        theirs,
        merged,
        binary,
    })
}

/// How to resolve a conflicted file.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Resolution {
    /// Write this text to the file.
    Text {
        content: String,
    },
    /// Take one side's version as is (works for binary files).
    Ours,
    Theirs,
    /// Resolve by deleting the file.
    Delete,
}

/// Resolves `path` and marks it resolved in the index.
pub fn resolve(repo: &Path, path: &str, how: Resolution) -> Result<()> {
    check_rel_path(path)?;
    if [1, 2, 3]
        .iter()
        .all(|&n| stage(repo, n, path).ok().flatten().is_none())
    {
        return Err(GitError::InvalidInput(format!("{path} is not in conflict")));
    }
    match how {
        Resolution::Text { content } => {
            std::fs::write(repo.join(path), content)?;
            runner::run(repo, &["add", "--", path])?;
        }
        Resolution::Ours | Resolution::Theirs => {
            let (n, flag) = if matches!(how, Resolution::Ours) {
                (2, "--ours")
            } else {
                (3, "--theirs")
            };
            if stage(repo, n, path)?.is_none() {
                // That side deleted the file: taking it means deleting.
                runner::run(repo, &["rm", "-q", "--", path])?;
            } else {
                runner::run(repo, &["checkout", flag, "--", path])?;
                runner::run(repo, &["add", "--", path])?;
            }
        }
        Resolution::Delete => {
            runner::run(repo, &["rm", "-q", "--", path])?;
        }
    }
    Ok(())
}

/// Opens the merge tool configured in git (`merge.tool`/`merge.guitool`) on `path`
/// and waits for it to close.
pub fn mergetool(repo: &Path, path: &str) -> Result<()> {
    check_rel_path(path)?;
    // Terminal tools (vimdiff) can't work without a TTY; a GUI tool must be configured.
    runner::run_untimed(repo, &["mergetool", "--gui", "--no-prompt", "--", path]).map(drop)
}
