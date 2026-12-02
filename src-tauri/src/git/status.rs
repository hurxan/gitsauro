//! Working tree status via `git status --porcelain=v2 -z`.

use std::path::Path;

use serde::Serialize;

use super::error::{GitError, Result};
use super::runner;

/// Branch and file status of a working tree.
#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub branch: BranchInfo,
    pub files: Vec<FileStatus>,
    /// Merge, rebase, cherry-pick or revert in progress.
    pub operation: Option<super::merge::Operation>,
}

/// Current branch, as reported by `--branch`.
#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    /// Branch name; `None` when HEAD is detached.
    pub head: Option<String>,
    /// Commit id of HEAD; `None` before the first commit.
    pub oid: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

/// One changed path. `index` and `worktree` are git's XY codes (`.` = unchanged,
/// `M`, `T`, `A`, `D`, `R`, `C`, `U`, and `?` for untracked).
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileStatus {
    pub path: String,
    /// Source path of a rename or copy.
    pub orig_path: Option<String>,
    pub index: char,
    pub worktree: char,
    pub kind: EntryKind,
}

#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    Changed,
    Renamed,
    Unmerged,
    Untracked,
}

/// Reads the status of the working tree at `repo`.
pub fn status(repo: &Path) -> Result<Status> {
    // --no-optional-locks: don't take index.lock just to refresh stat info (avoids clashing with the user's git).
    let out = runner::run(
        repo,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
        ],
    )?;
    let mut st = parse(&out)?;
    st.operation = super::merge::operation(repo)?;
    Ok(st)
}

/// Parses `git status --porcelain=v2 -z --branch` output.
pub fn parse(out: &[u8]) -> Result<Status> {
    let mut st = Status::default();
    // shortcut: non-UTF-8 paths are decoded lossily and can't be staged; upgrade to OsString paths if users hit it.
    let mut records = out
        .split(|&b| b == 0)
        .filter(|r| !r.is_empty())
        .map(String::from_utf8_lossy);
    while let Some(rec) = records.next() {
        let bad = || GitError::Parse(rec.to_string());
        let fields = |n: usize| -> Result<Vec<&str>> {
            let f: Vec<&str> = rec.splitn(n, ' ').collect();
            if f.len() == n {
                Ok(f)
            } else {
                Err(bad())
            }
        };
        match rec.as_bytes()[0] {
            b'#' => parse_header(&rec, &mut st.branch),
            b'1' => {
                let f = fields(9)?;
                st.files
                    .push(entry(f[1], f[8], None, EntryKind::Changed).ok_or_else(bad)?);
            }
            b'2' => {
                let f = fields(10)?;
                let orig = records.next().ok_or_else(bad)?.into_owned();
                st.files
                    .push(entry(f[1], f[9], Some(orig), EntryKind::Renamed).ok_or_else(bad)?);
            }
            b'u' => {
                let f = fields(11)?;
                st.files
                    .push(entry(f[1], f[10], None, EntryKind::Unmerged).ok_or_else(bad)?);
            }
            b'?' => st.files.push(FileStatus {
                path: rec[2..].to_string(),
                orig_path: None,
                index: '?',
                worktree: '?',
                kind: EntryKind::Untracked,
            }),
            b'!' => {} // ignored files are never requested
            _ => return Err(bad()),
        }
    }
    Ok(st)
}

fn entry(xy: &str, path: &str, orig_path: Option<String>, kind: EntryKind) -> Option<FileStatus> {
    let mut c = xy.chars();
    Some(FileStatus {
        index: c.next()?,
        worktree: c.next()?,
        path: path.to_string(),
        orig_path,
        kind,
    })
}

fn parse_header(rec: &str, b: &mut BranchInfo) {
    let Some(rest) = rec.strip_prefix("# branch.") else {
        return;
    };
    let (key, value) = rest.split_once(' ').unwrap_or((rest, ""));
    match key {
        "oid" => b.oid = (value != "(initial)").then(|| value.to_string()),
        "head" => b.head = (value != "(detached)").then(|| value.to_string()),
        "upstream" => b.upstream = Some(value.to_string()),
        "ab" => {
            let mut it = value.split(' ');
            b.ahead = it
                .next()
                .and_then(|s| s.trim_start_matches('+').parse().ok())
                .unwrap_or(0);
            b.behind = it
                .next()
                .and_then(|s| s.trim_start_matches('-').parse().ok())
                .unwrap_or(0);
        }
        _ => {}
    }
}
