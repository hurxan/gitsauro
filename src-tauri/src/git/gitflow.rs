//! Git-flow branching model on plain git: feature, release and hotfix branches.
//! Reads and writes the same `gitflow.*` config keys as the git-flow tools.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::error::{GitError, Result};
use super::merge::{self, FfMode, MergeOutcome};
use super::{branch, runner, tag};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Feature,
    Release,
    Hotfix,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    /// False until `init` stored the branch names.
    pub initialized: bool,
    pub main: String,
    pub develop: String,
    pub feature: String,
    pub release: String,
    pub hotfix: String,
}

impl Flow {
    fn prefix(&self, kind: Kind) -> &str {
        match kind {
            Kind::Feature => &self.feature,
            Kind::Release => &self.release,
            Kind::Hotfix => &self.hotfix,
        }
    }
}

fn get(repo: &Path, key: &str) -> Result<Option<String>> {
    let out = runner::run_with(repo, &["config", "--get", key], None, &[0, 1])?;
    let v = String::from_utf8_lossy(&out).trim().to_string();
    Ok((!v.is_empty()).then_some(v))
}

/// Commit id of a local branch (branch::create takes ids, not names).
fn tip(repo: &Path, name: &str) -> Result<String> {
    let out = runner::run(
        repo,
        &["rev-parse", "--verify", "-q", &format!("refs/heads/{name}")],
    )?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

fn branch_exists(repo: &Path, name: &str) -> bool {
    runner::run(
        repo,
        &["show-ref", "--verify", "-q", &format!("refs/heads/{name}")],
    )
    .is_ok()
}

/// The configured model, or git-flow's defaults (`main`, else `master`).
pub fn config(repo: &Path) -> Result<Flow> {
    let main = match get(repo, "gitflow.branch.master")? {
        Some(m) => m,
        None if !branch_exists(repo, "main") && branch_exists(repo, "master") => "master".into(),
        None => "main".into(),
    };
    let or = |k: &str, d: &str| -> Result<String> { Ok(get(repo, k)?.unwrap_or_else(|| d.into())) };
    Ok(Flow {
        initialized: get(repo, "gitflow.branch.develop")?.is_some(),
        develop: or("gitflow.branch.develop", "develop")?,
        feature: or("gitflow.prefix.feature", "feature/")?,
        release: or("gitflow.prefix.release", "release/")?,
        hotfix: or("gitflow.prefix.hotfix", "hotfix/")?,
        main,
    })
}

/// Stores the model in the repository config and creates `develop` from main if missing.
pub fn init(repo: &Path) -> Result<Flow> {
    let f = config(repo)?;
    if !branch_exists(repo, &f.main) {
        return Err(GitError::InvalidInput(format!(
            "branch {} does not exist",
            f.main
        )));
    }
    if !branch_exists(repo, &f.develop) {
        branch::create(repo, &f.develop, Some(&tip(repo, &f.main)?), false)?;
    }
    for (k, v) in [
        ("gitflow.branch.master", &f.main),
        ("gitflow.branch.develop", &f.develop),
        ("gitflow.prefix.feature", &f.feature),
        ("gitflow.prefix.release", &f.release),
        ("gitflow.prefix.hotfix", &f.hotfix),
    ] {
        runner::run(repo, &["config", "--local", k, v])?;
    }
    config(repo)
}

/// Creates and checks out `<prefix><name>`: features from develop, releases and hotfixes from main.
pub fn start(repo: &Path, kind: Kind, name: &str) -> Result<()> {
    let f = initialized(repo)?;
    let full = format!("{}{name}", f.prefix(kind));
    branch::check_branch_name(repo, name)?;
    // A branch named like the prefix ("feature") makes "feature/x" impossible in git's ref store.
    let dir = f.prefix(kind).trim_end_matches('/');
    if !dir.is_empty() && dir != f.prefix(kind) && branch_exists(repo, dir) {
        return Err(GitError::InvalidInput(format!(
            "a branch named \"{dir}\" exists, so \"{full}\" can't be created: rename that branch first"
        )));
    }
    let base = if kind == Kind::Feature {
        &f.develop
    } else {
        &f.main
    };
    branch::create(repo, &full, Some(&tip(repo, base)?), true)
}

/// Merges the branch (--no-ff) into develop, and for releases and hotfixes also into main
/// with a tag named `name`, then deletes it. Stops on conflicts; running it again after
/// resolving them picks up where it stopped (finished merges and the tag are skipped).
pub fn finish(repo: &Path, kind: Kind, name: &str) -> Result<MergeOutcome> {
    let f = initialized(repo)?;
    branch::check_branch_name(repo, name)?;
    let full = format!("{}{name}", f.prefix(kind));
    if !branch_exists(repo, &full) {
        return Err(GitError::InvalidInput(format!(
            "branch {full} does not exist"
        )));
    }
    if kind != Kind::Feature {
        if merge_into(repo, &f.main, &full)? == MergeOutcome::Conflicts {
            return Ok(MergeOutcome::Conflicts);
        }
        tag::check_tag_name(repo, name)?;
        let tagged = runner::run(
            repo,
            &["show-ref", "--verify", "-q", &format!("refs/tags/{name}")],
        )
        .is_ok();
        if !tagged {
            let head = runner::run(repo, &["rev-parse", "HEAD"])?;
            tag::create(repo, name, String::from_utf8_lossy(&head).trim(), name)?;
        }
    }
    if merge_into(repo, &f.develop, &full)? == MergeOutcome::Conflicts {
        return Ok(MergeOutcome::Conflicts);
    }
    branch::delete(repo, &full, false)?;
    Ok(MergeOutcome::Done)
}

fn initialized(repo: &Path) -> Result<Flow> {
    let f = config(repo)?;
    if !f.initialized {
        return Err(GitError::InvalidInput("git-flow is not initialized".into()));
    }
    Ok(f)
}

/// Checks out `target` and merges `branch` into it unless it is already contained.
fn merge_into(repo: &Path, target: &str, branch: &str) -> Result<MergeOutcome> {
    branch::checkout(repo, target)?;
    // Exit 0 = already contained; anything else means merge (which reports real errors).
    let contained = runner::run(
        repo,
        &[
            "merge-base",
            "--is-ancestor",
            "--end-of-options",
            branch,
            "HEAD",
        ],
    )
    .is_ok();
    if contained {
        return Ok(MergeOutcome::Done);
    }
    merge::merge(repo, branch, FfMode::NoFf)
}
