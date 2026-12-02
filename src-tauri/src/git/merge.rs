//! Merging, and controlling operations in progress (merge, rebase, cherry-pick, revert).

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::error::{GitError, Result};
use super::{check_hash, runner};

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FfMode {
    /// Fast-forward when possible, merge commit otherwise (git's default).
    Auto,
    /// Always create a merge commit.
    NoFf,
    /// Refuse unless a fast-forward is possible.
    FfOnly,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum MergeOutcome {
    Done,
    /// Stopped with conflicts; the merge is in progress.
    Conflicts,
}

/// Merges `rev` (a branch name or commit id) into the current branch.
pub fn merge(repo: &Path, rev: &str, mode: FfMode) -> Result<MergeOutcome> {
    check_rev(repo, rev)?;
    let flag = match mode {
        FfMode::Auto => "--ff",
        FfMode::NoFf => "--no-ff",
        FfMode::FfOnly => "--ff-only",
    };
    match runner::run(repo, &["merge", "--no-edit", flag, "--end-of-options", rev]) {
        Ok(_) => Ok(MergeOutcome::Done),
        Err(GitError::Failed { .. }) if operation(repo)? == Some(Operation::Merge) => {
            Ok(MergeOutcome::Conflicts)
        }
        Err(e) => Err(e),
    }
}

/// Accepts a commit id, or a branch/tag name (local `x` or remote `origin/x`) that resolves to a commit.
pub fn check_rev(repo: &Path, rev: &str) -> Result<()> {
    if check_hash(rev).is_ok() {
        return Ok(());
    }
    let bad = || GitError::InvalidInput(format!("not a branch or commit: {rev:?}"));
    if rev.starts_with('-')
        || rev.contains("..")
        || rev.contains("@{")
        || rev.contains(['^', '~', ':'])
    {
        return Err(bad());
    }
    let spec = format!("{rev}^{{commit}}");
    runner::run(
        repo,
        &["rev-parse", "--verify", "-q", "--end-of-options", &spec],
    )
    .map_err(|_| bad())?;
    Ok(())
}

/// A multi-step operation git is in the middle of.
#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl Operation {
    fn command(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
        }
    }
}

/// Detects the operation in progress from the marker files in the git directory.
pub fn operation(repo: &Path) -> Result<Option<Operation>> {
    let markers = [
        ("rebase-merge", Operation::Rebase),
        ("rebase-apply", Operation::Rebase),
        ("MERGE_HEAD", Operation::Merge),
        ("CHERRY_PICK_HEAD", Operation::CherryPick),
        ("REVERT_HEAD", Operation::Revert),
    ];
    let mut args = vec!["rev-parse", "--path-format=absolute"];
    for (m, _) in &markers {
        args.extend(["--git-path", m]);
    }
    let out = runner::run(repo, &args)?;
    let text = String::from_utf8_lossy(&out);
    for (path, (_, op)) in text.lines().zip(markers) {
        if Path::new(path).exists() {
            return Ok(Some(op));
        }
    }
    Ok(None)
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpAction {
    Continue,
    Skip,
    Abort,
}

/// Continues, skips or aborts the operation in progress.
pub fn control(repo: &Path, action: OpAction) -> Result<()> {
    let op = operation(repo)?
        .ok_or_else(|| GitError::InvalidInput("no operation in progress".into()))?;
    let flag = match action {
        OpAction::Continue => "--continue",
        OpAction::Skip if op == Operation::Merge => {
            return Err(GitError::InvalidInput("a merge can't be skipped".into()))
        }
        OpAction::Skip => "--skip",
        OpAction::Abort => "--abort",
    };
    runner::run(repo, &[op.command(), flag]).map(drop)
}
