//! Stashes: list, create (optionally only some paths), apply, pop, drop.

use std::path::Path;

use serde::Serialize;

use super::error::{GitError, Result};
use super::{check_hash, check_rel_path, runner};

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stash {
    /// Position in the stash list (`stash@{index}`).
    pub index: usize,
    pub hash: String,
    pub time: i64,
    /// e.g. `On main: my message` or `WIP on main: 1234abc subject`.
    pub message: String,
}

pub fn list(repo: &Path) -> Result<Vec<Stash>> {
    let out = runner::run(repo, &["stash", "list", "-z", "--format=%H%x00%at%x00%gs"])?;
    let mut fields: Vec<&[u8]> = out.split(|&b| b == 0).collect();
    if fields.last().is_some_and(|f| f.is_empty()) {
        fields.pop();
    }
    if !fields.len().is_multiple_of(3) {
        return Err(GitError::Parse(format!(
            "stash list: {} fields",
            fields.len()
        )));
    }
    fields
        .chunks(3)
        .enumerate()
        .map(|(index, f)| {
            let s = |i: usize| String::from_utf8_lossy(f[i]).into_owned();
            Ok(Stash {
                index,
                hash: s(0),
                time: s(1).parse().map_err(|_| GitError::Parse(s(1)))?,
                message: s(2),
            })
        })
        .collect()
}

/// Stashes local changes. With `paths`, only those files are stashed.
pub fn push(repo: &Path, message: &str, include_untracked: bool, paths: &[String]) -> Result<()> {
    for p in paths {
        check_rel_path(p)?;
    }
    let mut args = vec!["stash", "push"];
    if include_untracked {
        args.push("--include-untracked");
    }
    if !message.trim().is_empty() {
        args.extend(["-m", message]);
    }
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    // A whole-tree `stash -u` relies on pathspec magic internally; there are no user paths to protect.
    let literal = std::ffi::OsStr::new(if paths.is_empty() { "0" } else { "1" });
    runner::run_env(
        repo,
        &args,
        None,
        &[0],
        &[("GIT_LITERAL_PATHSPECS", literal)],
    )
    .map(drop)
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StashAction {
    Apply,
    Pop,
    Drop,
}

/// Applies, pops or drops `stash@{index}`, but only if it still is `hash`
/// (the list may have changed since the user looked at it).
pub fn act(repo: &Path, index: usize, hash: &str, action: StashAction) -> Result<()> {
    check_hash(hash)?;
    let name = format!("stash@{{{index}}}");
    let current = runner::run(repo, &["rev-parse", "--verify", "-q", &name]).unwrap_or_default();
    if String::from_utf8_lossy(&current).trim() != hash {
        return Err(GitError::InvalidInput(
            "the stash list changed; refresh and try again".into(),
        ));
    }
    let verb = match action {
        StashAction::Apply => "apply",
        StashAction::Pop => "pop",
        StashAction::Drop => "drop",
    };
    match runner::run(repo, &["stash", verb, "-q", &name]) {
        // Quiet mode hides git's CONFLICT lines: recognize them by the unmerged files left behind.
        Err(GitError::Failed { .. }) if action != StashAction::Drop && has_conflicts(repo) => {
            Err(GitError::StashConflicts)
        }
        r => r.map(drop),
    }
}

fn has_conflicts(repo: &Path) -> bool {
    runner::run(repo, &["diff", "--name-only", "--diff-filter=U"]).is_ok_and(|o| !o.is_empty())
}
