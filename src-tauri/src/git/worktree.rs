//! Submodules (view, update) and worktrees (list, add, remove).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::Serialize;

use super::branch::check_branch_name;
use super::error::{GitError, Result};
use super::{check_hash, runner};

#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum SubmoduleState {
    /// Checked out at the recorded commit.
    Ok,
    NotInitialized,
    /// Checked out at a different commit than the one recorded.
    Modified,
    Conflict,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Submodule {
    pub path: String,
    pub hash: String,
    pub state: SubmoduleState,
}

pub fn submodules(repo: &Path) -> Result<Vec<Submodule>> {
    let out = runner::run(repo, &["submodule", "status", "--recursive"])?;
    String::from_utf8_lossy(&out)
        .lines()
        .filter(|l| !l.is_empty())
        .map(parse_submodule_line)
        .collect()
}

/// Parses one `git submodule status` line: `<state><hash> <path>[ (<describe>)]`.
pub fn parse_submodule_line(line: &str) -> Result<Submodule> {
    let bad = || GitError::Parse(line.to_string());
    let mut chars = line.chars();
    let state = match chars.next().ok_or_else(bad)? {
        ' ' => SubmoduleState::Ok,
        '-' => SubmoduleState::NotInitialized,
        '+' => SubmoduleState::Modified,
        'U' => SubmoduleState::Conflict,
        _ => return Err(bad()),
    };
    let (hash, rest) = chars.as_str().split_once(' ').ok_or_else(bad)?;
    let path = match rest.rfind(" (") {
        Some(i) if rest.ends_with(')') => &rest[..i],
        _ => rest,
    };
    Ok(Submodule {
        path: path.to_string(),
        hash: hash.to_string(),
        state,
    })
}

/// Initializes and updates every submodule (recursively). May fetch from the network.
pub fn update_submodules(
    repo: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<()> {
    runner::run_streaming(
        repo,
        &["submodule", "update", "--init", "--recursive", "--progress"],
        cancel,
        progress,
    )
    .map(drop)
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    pub head: Option<String>,
    /// Checked-out branch (short name); `None` when detached or bare.
    pub branch: Option<String>,
    pub bare: bool,
    pub locked: bool,
    /// The worktree's folder is gone; `git worktree prune` would remove it.
    pub prunable: bool,
}

pub fn worktrees(repo: &Path) -> Result<Vec<Worktree>> {
    let out = runner::run(repo, &["worktree", "list", "--porcelain"])?;
    Ok(parse_worktrees(&String::from_utf8_lossy(&out)))
}

/// Parses `git worktree list --porcelain`: blank-line separated blocks of `key value` lines.
pub fn parse_worktrees(text: &str) -> Vec<Worktree> {
    // shortcut: paths containing newlines break this format; use `-z` once Git 2.36 is the minimum.
    text.split("\n\n")
        .filter_map(|block| {
            let mut w = Worktree {
                path: String::new(),
                head: None,
                branch: None,
                bare: false,
                locked: false,
                prunable: false,
            };
            for line in block.lines() {
                let (k, v) = line.split_once(' ').unwrap_or((line, ""));
                match k {
                    "worktree" => w.path = v.to_string(),
                    "HEAD" => w.head = Some(v.to_string()),
                    "branch" => w.branch = Some(v.trim_start_matches("refs/heads/").to_string()),
                    "bare" => w.bare = true,
                    "locked" => w.locked = true,
                    "prunable" => w.prunable = true,
                    _ => {}
                }
            }
            (!w.path.is_empty()).then_some(w)
        })
        .collect()
}

/// Adds a worktree at absolute `path`: checks out `branch`, or creates `new_branch`
/// at commit `start`.
pub fn add(
    repo: &Path,
    path: &str,
    branch: Option<&str>,
    new_branch: Option<&str>,
    start: Option<&str>,
) -> Result<PathBuf> {
    let p = PathBuf::from(path);
    if !p.is_absolute() {
        return Err(GitError::InvalidInput(format!(
            "not an absolute path: {path:?}"
        )));
    }
    if p.exists() {
        return Err(GitError::InvalidInput(format!("{path} already exists")));
    }
    let mut args = vec!["worktree", "add"];
    match (branch, new_branch) {
        (Some(b), None) => {
            check_branch_name(repo, b)?;
            args.extend(["--", path, b]);
        }
        (None, Some(nb)) => {
            check_branch_name(repo, nb)?;
            let s = start.unwrap_or("HEAD");
            if s != "HEAD" {
                check_hash(s)?;
            }
            args.extend(["-b", nb, "--", path, s]);
        }
        _ => {
            return Err(GitError::InvalidInput(
                "choose a branch or a new branch name".into(),
            ))
        }
    }
    runner::run(repo, &args)?;
    Ok(p)
}

/// Removes the worktree at `path` (which must be listed). `force` also discards its local changes.
pub fn remove(repo: &Path, path: &str, force: bool) -> Result<()> {
    let list = worktrees(repo)?;
    if list.first().is_some_and(|main| main.path == path) {
        return Err(GitError::InvalidInput(
            "the main worktree can't be removed".into(),
        ));
    }
    if !list.iter().any(|w| w.path == path) {
        return Err(GitError::InvalidInput(format!(
            "not a worktree of this repository: {path}"
        )));
    }
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.extend(["--", path]);
    runner::run(repo, &args).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submodule_lines() {
        let s = parse_submodule_line("-1234567890123456789012345678901234567890 libs/with space")
            .unwrap();
        assert_eq!(
            (s.path.as_str(), s.state),
            ("libs/with space", SubmoduleState::NotInitialized)
        );
        let s = parse_submodule_line(
            "+1234567890123456789012345678901234567890 vendor/x (v1.2-3-gabc)",
        )
        .unwrap();
        assert_eq!(
            (s.path.as_str(), s.state),
            ("vendor/x", SubmoduleState::Modified)
        );
        assert!(parse_submodule_line("?bad").is_err());
    }

    #[test]
    fn worktree_blocks() {
        let w = parse_worktrees("worktree /a\nHEAD 1111\nbranch refs/heads/main\n\nworktree /b c\nHEAD 2222\ndetached\nlocked\n\n");
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].branch.as_deref(), Some("main"));
        assert_eq!(
            (w[1].path.as_str(), w[1].branch.as_deref(), w[1].locked),
            ("/b c", None, true)
        );
    }
}
