//! Local branches: create, checkout, rename, delete.

use std::path::Path;

use super::error::{GitError, Result};
use super::{check_hash, runner};

/// Validates a branch name with `git check-ref-format --branch`.
pub fn check_branch_name(repo: &Path, name: &str) -> Result<()> {
    let bad = || GitError::InvalidInput(format!("invalid branch name: {name:?}"));
    // Leading '-' would read as an option; '@{' forms are expansions, not names.
    if name.is_empty() || name.starts_with('-') || name.contains("@{") || name == "HEAD" {
        return Err(bad());
    }
    runner::run(repo, &["check-ref-format", "--branch", name]).map_err(|_| bad())?;
    Ok(())
}

/// Creates `name` at commit `start` (HEAD when `None`), optionally checking it out.
pub fn create(repo: &Path, name: &str, start: Option<&str>, checkout: bool) -> Result<()> {
    check_branch_name(repo, name)?;
    if let Some(s) = start {
        check_hash(s)?;
    }
    let start = start.unwrap_or("HEAD");
    if checkout {
        runner::run(repo, &["switch", "-c", name, "--end-of-options", start]).map(drop)
    } else {
        runner::run(repo, &["branch", "--end-of-options", name, start]).map(drop)
    }
}

/// Checks out local branch `name`.
pub fn checkout(repo: &Path, name: &str) -> Result<()> {
    check_branch_name(repo, name)?;
    runner::run(repo, &["switch", "--no-guess", "--end-of-options", name]).map(drop)
}

/// Checks out remote branch `remote/branch`: switches to the local branch of the
/// same name if it exists, otherwise creates it tracking the remote one.
pub fn checkout_remote(repo: &Path, remote: &str, branch: &str) -> Result<()> {
    check_branch_name(repo, branch)?;
    super::remote::check_remote_name(repo, remote)?;
    let local = format!("refs/heads/{branch}");
    let exists = !runner::run_with(
        repo,
        &["rev-parse", "--verify", "-q", &local],
        None,
        &[0, 1],
    )?
    .is_empty();
    if exists {
        return checkout(repo, branch);
    }
    let upstream = format!("{remote}/{branch}");
    runner::run(
        repo,
        &[
            "switch",
            "-c",
            branch,
            "--track",
            "--end-of-options",
            &upstream,
        ],
    )
    .map(drop)
}

/// Detaches HEAD at commit `hash`.
pub fn checkout_commit(repo: &Path, hash: &str) -> Result<()> {
    check_hash(hash)?;
    runner::run(repo, &["switch", "--detach", "--end-of-options", hash]).map(drop)
}

pub fn rename(repo: &Path, old: &str, new: &str) -> Result<()> {
    check_branch_name(repo, old)?;
    check_branch_name(repo, new)?;
    runner::run(repo, &["branch", "-m", "--end-of-options", old, new]).map(drop)
}

/// Deletes `name`. Without `force`, git refuses unmerged branches ([`GitError::NotMerged`]).
pub fn delete(repo: &Path, name: &str, force: bool) -> Result<()> {
    check_branch_name(repo, name)?;
    let flag = if force { "-D" } else { "-d" };
    runner::run(repo, &["branch", flag, "--end-of-options", name])
        .map(drop)
        .map_err(|e| e.refine("not fully merged", |stderr| GitError::NotMerged { stderr }))
}
