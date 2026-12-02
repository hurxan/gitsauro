//! Reflog listing, undo of the last action, and the commit identity check.

use std::path::Path;

use serde::Serialize;

use super::error::{GitError, Result};
use super::runner;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReflogEntry {
    pub hash: String,
    /// `HEAD@{n}`.
    pub selector: String,
    /// What moved HEAD, e.g. "commit: fix typo" or "checkout: moving from a to b".
    pub subject: String,
    pub time: i64,
}

/// The last `limit` positions of HEAD, newest first.
pub fn reflog(repo: &Path, limit: usize) -> Result<Vec<ReflogEntry>> {
    entries(repo, "HEAD", limit)
}

fn entries(repo: &Path, refname: &str, limit: usize) -> Result<Vec<ReflogEntry>> {
    let max = format!("--max-count={limit}");
    let out = match runner::run(
        repo,
        &[
            "log",
            "-g",
            "-z",
            "--date=unix",
            "--format=%H%x00%gd%x00%gs",
            &max,
            "--end-of-options",
            refname,
            "--",
        ],
    ) {
        Ok(o) => o,
        // No commits yet, or the ref has no reflog.
        Err(GitError::Failed { .. }) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    parse_reflog(&out, refname)
}

/// Parses `log -g -z --date=unix --format=%H%x00%gd%x00%gs`; `%gd` is `<ref>@{<unix time>}`.
pub fn parse_reflog(out: &[u8], refname: &str) -> Result<Vec<ReflogEntry>> {
    let text = String::from_utf8_lossy(out);
    let fields: Vec<&str> = text
        .split('\0')
        .map(|f| f.trim_start_matches('\n'))
        .collect();
    fields
        .chunks(3)
        .filter(|c| c.len() == 3 && !c[0].is_empty())
        .enumerate()
        .map(|(i, c)| {
            let time = c[1]
                .rsplit_once("@{")
                .and_then(|(_, t)| t.strip_suffix('}'))
                .and_then(|t| t.parse().ok())
                .ok_or_else(|| GitError::Parse(c[1].to_string()))?;
            Ok(ReflogEntry {
                hash: c[0].to_string(),
                selector: format!("{refname}@{{{i}}}"),
                subject: c[2].to_string(),
                time,
            })
        })
        .collect()
}

#[derive(Debug, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Undo {
    /// Go back to the branch or commit checked out before.
    Checkout { description: String, to: String },
    /// Move `branch` back to `target`; `soft` keeps the undone commit's changes staged.
    Reset {
        description: String,
        branch: String,
        target: String,
        soft: bool,
    },
}

fn current_branch(repo: &Path) -> Result<Option<String>> {
    let out = runner::run_with(
        repo,
        &["symbolic-ref", "-q", "--short", "HEAD"],
        None,
        &[0, 1],
    )?;
    let b = String::from_utf8_lossy(&out).trim().to_string();
    Ok((!b.is_empty()).then_some(b))
}

/// What "undo" would revert right now, if anything.
pub fn last_action(repo: &Path) -> Result<Option<Undo>> {
    if super::merge::operation(repo)?.is_some() {
        return Ok(None); // continue/abort the operation instead
    }
    let head = entries(repo, "HEAD", 1)?;
    if let Some(top) = head.first() {
        if let Some(rest) = top.subject.strip_prefix("checkout: moving from ") {
            if let Some((from, _)) = rest.split_once(" to ") {
                let exists = runner::run_with(
                    repo,
                    &["rev-parse", "-q", "--verify", "--end-of-options", from],
                    None,
                    &[0, 1],
                )?;
                if !exists.is_empty() && !from.starts_with('-') {
                    return Ok(Some(Undo::Checkout {
                        description: top.subject.clone(),
                        to: from.to_string(),
                    }));
                }
            }
            return Ok(None);
        }
    }
    let Some(branch) = current_branch(repo)? else {
        return Ok(None);
    };
    let log = entries(repo, &format!("refs/heads/{branch}"), 2)?;
    let (Some(now), Some(before)) = (log.first(), log.get(1)) else {
        return Ok(None);
    };
    if now.subject.starts_with("branch:") {
        return Ok(None); // the branch was just created; nothing of ours to undo
    }
    Ok(Some(Undo::Reset {
        description: now.subject.clone(),
        branch,
        target: before.hash.clone(),
        // A merge commit is undone like a merge (--keep): its changes shouldn't stay staged.
        // An index that already matches the target (undoing an undo) needs only the ref moved.
        soft: (now.subject.starts_with("commit") && !now.subject.starts_with("commit (merge)"))
            || index_matches(repo, &before.hash)?,
    }))
}

/// Undoes the last action, provided it is still `expected` (what the user confirmed).
/// Whether the index holds exactly the tree of `rev` (`diff --quiet` exits 0).
fn index_matches(repo: &Path, rev: &str) -> Result<bool> {
    match runner::run(
        repo,
        &["diff", "--cached", "--quiet", "--end-of-options", rev],
    ) {
        Ok(_) => Ok(true),
        Err(GitError::Failed { .. }) => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn undo(repo: &Path, expected: &Undo) -> Result<()> {
    if last_action(repo)?.as_ref() != Some(expected) {
        return Err(GitError::InvalidInput(
            "the repository changed; nothing was undone".into(),
        ));
    }
    match expected {
        Undo::Checkout { to, .. } => {
            // A branch name checks out the branch; anything else detaches.
            let is_branch = runner::run(
                repo,
                &["show-ref", "--verify", "-q", &format!("refs/heads/{to}")],
            )
            .is_ok();
            if is_branch {
                runner::run(repo, &["switch", "--", to]).map(drop)
            } else {
                runner::run(repo, &["switch", "--detach", "--end-of-options", to]).map(drop)
            }
        }
        // --keep refuses instead of overwriting local changes the reset would touch.
        Undo::Reset { target, soft, .. } => runner::run(
            repo,
            &[
                "reset",
                "-q",
                if *soft { "--soft" } else { "--keep" },
                "--end-of-options",
                target,
            ],
        )
        .map(drop),
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub name: Option<String>,
    pub email: Option<String>,
}

fn config_get(repo: &Path, key: &str) -> Result<Option<String>> {
    let out = runner::run_with(repo, &["config", "--get", key], None, &[0, 1])?;
    let v = String::from_utf8_lossy(&out).trim().to_string();
    Ok((!v.is_empty()).then_some(v))
}

/// The identity commits will use (any config level).
pub fn identity(repo: &Path) -> Result<Identity> {
    Ok(Identity {
        name: config_get(repo, "user.name")?,
        email: config_get(repo, "user.email")?,
    })
}

/// Sets user.name and user.email for this repository, or for every repository (`global`).
pub fn set_identity(repo: &Path, name: &str, email: &str, global: bool) -> Result<()> {
    for v in [name, email] {
        if v.trim().is_empty() || v.contains(['\n', '\0']) {
            return Err(GitError::InvalidInput("name and email are required".into()));
        }
    }
    let scope = if global { "--global" } else { "--local" };
    runner::run(repo, &["config", scope, "user.name", name.trim()])?;
    runner::run(repo, &["config", scope, "user.email", email.trim()]).map(drop)
}
