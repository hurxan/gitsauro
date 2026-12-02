//! Remotes and network operations (fetch, pull, push).

use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};

use super::branch::check_branch_name;
use super::error::{GitError, Result};
use super::runner;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

/// Lists configured remotes.
pub fn list(repo: &Path) -> Result<Vec<Remote>> {
    let out = runner::run(repo, &["remote", "-v"])?;
    let mut remotes: Vec<Remote> = Vec::new();
    for line in String::from_utf8_lossy(&out).lines() {
        // "<name>\t<url> (fetch)" — the name has no tabs, the url no trailing " (x)".
        let Some((name, rest)) = line.split_once('\t') else {
            continue;
        };
        let Some((url, kind)) = rest.rsplit_once(' ') else {
            continue;
        };
        let i = match remotes.iter().position(|r| r.name == name) {
            Some(i) => i,
            None => {
                remotes.push(Remote {
                    name: name.into(),
                    fetch_url: String::new(),
                    push_url: String::new(),
                });
                remotes.len() - 1
            }
        };
        match kind {
            "(fetch)" => remotes[i].fetch_url = url.into(),
            "(push)" => remotes[i].push_url = url.into(),
            _ => {}
        }
    }
    Ok(remotes)
}

/// Validates a remote name: a valid ref component that can't be read as an option.
pub fn check_remote_name(repo: &Path, name: &str) -> Result<()> {
    let bad = || GitError::InvalidInput(format!("invalid remote name: {name:?}"));
    if name.is_empty() || name.starts_with('-') || name.contains('/') {
        return Err(bad());
    }
    let probe = format!("refs/remotes/{name}/x");
    runner::run(repo, &["check-ref-format", &probe]).map_err(|_| bad())?;
    Ok(())
}

fn check_url(url: &str) -> Result<()> {
    // A leading '-' could smuggle options (e.g. --upload-pack) into git.
    if url.trim().is_empty() || url.starts_with('-') || url.chars().any(char::is_control) {
        return Err(GitError::InvalidInput(format!("invalid url: {url:?}")));
    }
    Ok(())
}

pub fn add(repo: &Path, name: &str, url: &str) -> Result<()> {
    check_remote_name(repo, name)?;
    check_url(url)?;
    runner::run(repo, &["remote", "add", "--", name, url]).map(drop)
}

pub fn remove(repo: &Path, name: &str) -> Result<()> {
    check_remote_name(repo, name)?;
    runner::run(repo, &["remote", "remove", "--", name]).map(drop)
}

pub fn rename(repo: &Path, old: &str, new: &str) -> Result<()> {
    check_remote_name(repo, old)?;
    check_remote_name(repo, new)?;
    runner::run(repo, &["remote", "rename", "--", old, new]).map(drop)
}

/// Fetches every remote and prunes deleted remote branches.
pub fn fetch(repo: &Path, cancel: &AtomicBool, progress: impl FnMut(&str)) -> Result<()> {
    runner::run_streaming(
        repo,
        &["fetch", "--all", "--prune", "--progress"],
        cancel,
        progress,
    )
    .map(drop)
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PullMode {
    /// Whatever `pull.rebase` / `pull.ff` say.
    Config,
    Merge,
    Rebase,
}

/// Pulls the current branch's upstream.
pub fn pull(
    repo: &Path,
    mode: PullMode,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    let mut args = vec!["pull", "--progress", "--no-edit"];
    match mode {
        PullMode::Config => {}
        PullMode::Merge => args.push("--no-rebase"),
        PullMode::Rebase => args.push("--rebase"),
    }
    runner::run_streaming(repo, &args, cancel, progress)
        .map(drop)
        .map_err(|e| {
            e.refine("divergent branches", |stderr| GitError::Divergent {
                stderr,
            })
        })
}

/// Pushes the current branch. Without an upstream, pushes to `origin` (or the only
/// remote) and sets it as upstream. `force` uses `--force-with-lease`.
pub fn push(
    repo: &Path,
    force: bool,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    let branch = String::from_utf8_lossy(&runner::run(repo, &["symbolic-ref", "--short", "HEAD"])?)
        .trim_end()
        .to_string();
    push_branch(repo, &branch, force, cancel, progress)
}

/// `(remote, branch)` that local `branch` tracks, if any.
fn upstream_of(repo: &Path, branch: &str) -> Result<Option<(String, String)>> {
    let key = |k: &str| -> Result<Option<String>> {
        let out = runner::run_with(
            repo,
            &["config", "--get", &format!("branch.{branch}.{k}")],
            None,
            &[0, 1],
        )?;
        let v = String::from_utf8_lossy(&out).trim().to_string();
        Ok((!v.is_empty()).then_some(v))
    };
    match (key("remote")?, key("merge")?) {
        (Some(r), Some(m)) if r != "." => {
            Ok(Some((r, m.trim_start_matches("refs/heads/").to_string())))
        }
        _ => Ok(None),
    }
}

/// `branch.<b>.pushRemote`, else `remote.pushDefault`, if set.
fn push_remote(repo: &Path, branch: &str) -> Result<Option<String>> {
    for key in [
        format!("branch.{branch}.pushRemote"),
        "remote.pushDefault".into(),
    ] {
        let out = runner::run_with(repo, &["config", "--get", &key], None, &[0, 1])?;
        let v = String::from_utf8_lossy(&out).trim().to_string();
        if !v.is_empty() {
            return Ok(Some(v));
        }
    }
    Ok(None)
}

/// The remote to use for a branch without upstream: `origin`, else the first one.
fn default_remote(repo: &Path) -> Result<String> {
    let remotes = list(repo)?;
    remotes
        .iter()
        .find(|r| r.name == "origin")
        .or(remotes.first())
        .map(|r| r.name.clone())
        .ok_or(GitError::NoRemote)
}

/// Pushes local `branch` (not necessarily checked out) to its upstream, or sets one on
/// the default remote.
pub fn push_branch(
    repo: &Path,
    branch: &str,
    force: bool,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    check_branch_name(repo, branch)?;
    let mut args = vec!["push".to_string(), "--progress".to_string()];
    if force {
        args.push("--force-with-lease".into());
    }
    match (push_remote(repo, branch)?, upstream_of(repo, branch)?) {
        // A separate push remote (triangular workflow) gets the same branch name, like `git push`.
        (Some(pr), up) if up.as_ref().is_none_or(|(r, _)| *r != pr) => {
            args.extend([pr, format!("refs/heads/{branch}:refs/heads/{branch}")])
        }
        (_, Some((remote, up))) => {
            args.extend([remote, format!("refs/heads/{branch}:refs/heads/{up}")])
        }
        (_, None) => args.extend(["-u".into(), default_remote(repo)?, branch.to_string()]),
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    runner::run_streaming(repo, &args, cancel, progress)
        .map(drop)
        .map_err(|e| e.refine("[rejected]", |stderr| GitError::PushRejected { stderr }))
        .map_err(|e| runner::blame_hook(repo, &["pre-push"], e))
}

/// Fast-forwards local `branch` (not the checked-out one) to its upstream without
/// checking it out. Refuses when the branches have diverged.
pub fn update_branch(
    repo: &Path,
    branch: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    check_branch_name(repo, branch)?;
    // Without tracking config, use the same-named branch on the default remote (as `git push` would).
    let (remote, up) = match upstream_of(repo, branch)? {
        Some(u) => u,
        None => (default_remote(repo)?, branch.to_string()),
    };
    let spec = format!("refs/heads/{up}:refs/heads/{branch}");
    // fetch refuses to update the checked-out branch and non-fast-forward moves by itself.
    runner::run_streaming(
        repo,
        &["fetch", "--progress", "--end-of-options", &remote, &spec],
        cancel,
        progress,
    )
    .map(drop)
    .map_err(|e| e.refine("non-fast-forward", |stderr| GitError::Divergent { stderr }))
}

/// Fetches one remote, pruning deleted branches.
pub fn fetch_remote(
    repo: &Path,
    remote: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    check_remote_name(repo, remote)?;
    runner::run_streaming(
        repo,
        &["fetch", "--prune", "--progress", "--end-of-options", remote],
        cancel,
        progress,
    )
    .map(drop)
}

/// Deletes `branch` on `remote`.
pub fn delete_branch(
    repo: &Path,
    remote: &str,
    branch: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    check_remote_name(repo, remote)?;
    check_branch_name(repo, branch)?;
    runner::run_streaming(
        repo,
        // Full ref: a tag with the same name would make the bare name ambiguous.
        &[
            "push",
            "--progress",
            "--delete",
            remote,
            &format!("refs/heads/{branch}"),
        ],
        cancel,
        progress,
    )
    .map(drop)
}
