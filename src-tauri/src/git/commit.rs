//! Creating and amending commits. Signing follows the user's git config.

use std::path::Path;

use super::error::{GitError, Result};
use super::runner;

/// Commits the index with `message`; with `amend`, replaces HEAD.
pub fn commit(repo: &Path, message: &str, amend: bool) -> Result<()> {
    if message.trim().is_empty() {
        return Err(GitError::InvalidInput("empty commit message".into()));
    }
    let mut args = vec!["commit", "-F", "-"];
    if amend {
        args.push("--amend");
    }
    runner::run_with(repo, &args, Some(message.as_bytes()), &[0])
        .map(drop)
        .map_err(|e| runner::blame_hook(repo, &["pre-commit", "commit-msg"], e))
}

/// Full message of HEAD, used to prefill an amend.
pub fn head_message(repo: &Path) -> Result<String> {
    let out = runner::run(repo, &["log", "-1", "--format=%B", "HEAD"])?;
    Ok(String::from_utf8_lossy(&out).trim_end().to_string())
}

/// Result of an operation that can stop halfway (cherry-pick, revert, rebase).
#[derive(Debug, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Done,
    /// Stopped with conflicts to resolve.
    Conflicts,
    /// Stopped on purpose (an `edit` step of an interactive rebase).
    Stopped,
}

/// Maps a failed multi-step command to `Conflicts` when it left an operation in progress.
pub(crate) fn outcome(repo: &Path, result: Result<Vec<u8>>) -> Result<Outcome> {
    match result {
        Ok(_) if super::merge::operation(repo)?.is_some() => Ok(Outcome::Stopped),
        Ok(_) => Ok(Outcome::Done),
        Err(GitError::Failed { .. }) if super::merge::operation(repo)?.is_some() => {
            Ok(Outcome::Conflicts)
        }
        Err(e) => Err(e),
    }
}

fn is_merge(repo: &Path, hash: &str) -> Result<bool> {
    let spec = format!("{hash}^2");
    Ok(!runner::run_with(repo, &["rev-parse", "--verify", "-q", &spec], None, &[0, 1])?.is_empty())
}

/// Shared by cherry-pick and revert: validates ids and adds `-m 1` for a single merge commit.
fn pick_like(repo: &Path, cmd: &[&str], hashes: &[String]) -> Result<Outcome> {
    if hashes.is_empty() {
        return Err(GitError::InvalidInput("no commits selected".into()));
    }
    for h in hashes {
        super::check_hash(h)?;
    }
    let merges = hashes
        .iter()
        .filter(|h| is_merge(repo, h).unwrap_or(false))
        .count();
    let mut args = cmd.to_vec();
    if merges > 0 {
        if hashes.len() > 1 {
            return Err(GitError::InvalidInput(
                "merge commits must be picked one at a time".into(),
            ));
        }
        args.extend(["-m", "1"]); // relative to the first parent: the branch it was merged into
    }
    args.push("--end-of-options");
    args.extend(hashes.iter().map(String::as_str));
    outcome(repo, runner::run(repo, &args))
}

/// Applies `hashes` (oldest first) on top of HEAD.
pub fn cherry_pick(repo: &Path, hashes: &[String]) -> Result<Outcome> {
    pick_like(repo, &["cherry-pick"], hashes)
}

/// Creates commits undoing `hashes` (newest first).
pub fn revert(repo: &Path, hashes: &[String]) -> Result<Outcome> {
    pick_like(repo, &["revert", "--no-edit"], hashes)
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResetMode {
    /// Move the branch only; changes stay staged.
    Soft,
    /// Move the branch and reset the index; changes stay in the working tree.
    Mixed,
    /// Move the branch and discard all local changes.
    Hard,
}

/// Moves the current branch to `hash`.
pub fn reset(repo: &Path, hash: &str, mode: ResetMode) -> Result<()> {
    super::check_hash(hash)?;
    let flag = match mode {
        ResetMode::Soft => "--soft",
        ResetMode::Mixed => "--mixed",
        ResetMode::Hard => "--hard",
    };
    runner::run(repo, &["reset", "-q", flag, "--end-of-options", hash]).map(drop)
}
