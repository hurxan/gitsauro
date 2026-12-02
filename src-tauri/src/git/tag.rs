//! Tags: create (lightweight or annotated), delete, push.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::error::{GitError, Result};
use super::{check_hash, remote, runner};

pub fn check_tag_name(repo: &Path, name: &str) -> Result<()> {
    let bad = || GitError::InvalidInput(format!("invalid tag name: {name:?}"));
    if name.is_empty() || name.starts_with('-') {
        return Err(bad());
    }
    let full = format!("refs/tags/{name}");
    runner::run(repo, &["check-ref-format", &full]).map_err(|_| bad())?;
    Ok(())
}

/// Tags commit `hash`. A non-empty `message` makes an annotated tag (signed if
/// `tag.gpgSign` is configured).
pub fn create(repo: &Path, name: &str, hash: &str, message: &str) -> Result<()> {
    check_tag_name(repo, name)?;
    check_hash(hash)?;
    if message.trim().is_empty() {
        runner::run(repo, &["tag", "--end-of-options", name, hash]).map(drop)
    } else {
        runner::run_with(
            repo,
            &["tag", "-a", "-F", "-", "--end-of-options", name, hash],
            Some(message.as_bytes()),
            &[0],
        )
        .map(drop)
    }
}

pub fn delete(repo: &Path, name: &str) -> Result<()> {
    check_tag_name(repo, name)?;
    runner::run(repo, &["tag", "-d", "--end-of-options", name]).map(drop)
}

/// Pushes one tag, or every tag when `name` is `None`.
pub fn push(
    repo: &Path,
    remote_name: &str,
    name: Option<&str>,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    remote::check_remote_name(repo, remote_name)?;
    let full;
    let mut args = vec!["push", "--progress", remote_name];
    match name {
        Some(n) => {
            check_tag_name(repo, n)?;
            full = format!("refs/tags/{n}");
            args.push(&full);
        }
        None => args.push("--tags"),
    }
    runner::run_streaming(repo, &args, cancel, progress).map(drop)
}

/// Deletes a tag on the remote.
pub fn delete_remote(
    repo: &Path,
    remote_name: &str,
    name: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    remote::check_remote_name(repo, remote_name)?;
    check_tag_name(repo, name)?;
    let full = format!("refs/tags/{name}");
    runner::run_streaming(
        repo,
        &["push", "--progress", "--delete", remote_name, &full],
        cancel,
        progress,
    )
    .map(drop)
}
