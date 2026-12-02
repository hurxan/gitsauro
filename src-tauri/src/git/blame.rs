//! Blame and the history of a single file (following renames).

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use super::error::{GitError, Result};
use super::{check_hash, check_rel_path, runner};

#[derive(Debug, Serialize, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BlameCommit {
    pub author: String,
    pub time: i64,
    pub summary: String,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlameLine {
    pub hash: String,
    /// Line number in the blamed version, from 1.
    pub line: u32,
    pub text: String,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Blame {
    pub lines: Vec<BlameLine>,
    /// Details for every hash in `lines`. Uncommitted lines use the all-zero hash.
    pub commits: HashMap<String, BlameCommit>,
}

/// Blames `path` as of commit `rev`, or the working tree when `None`.
pub fn blame(repo: &Path, path: &str, rev: Option<&str>) -> Result<Blame> {
    check_rel_path(path)?;
    let mut args = vec!["blame", "--porcelain"];
    if let Some(r) = rev {
        check_hash(r)?;
        args.push(r);
    }
    args.extend(["--", path]);
    parse_blame(&runner::run(repo, &args)?)
}

/// Parses `git blame --porcelain`.
pub fn parse_blame(out: &[u8]) -> Result<Blame> {
    let mut lines = Vec::new();
    let mut commits: HashMap<String, BlameCommit> = HashMap::new();
    let mut current: Option<(String, u32)> = None;
    for raw in out.split(|&b| b == b'\n') {
        if let Some(content) = raw.strip_prefix(b"\t") {
            let (hash, line) = current
                .take()
                .ok_or_else(|| GitError::Parse("blame: content without header".into()))?;
            lines.push(BlameLine {
                hash,
                line,
                text: String::from_utf8_lossy(content).into_owned(),
            });
            continue;
        }
        let text = String::from_utf8_lossy(raw);
        match current.as_ref() {
            None if !text.is_empty() => {
                // "<hash> <orig-line> <final-line> [<group size>]"
                let mut f = text.split(' ');
                let (Some(hash), Some(_), Some(final_line)) = (f.next(), f.next(), f.next()) else {
                    return Err(GitError::Parse(text.into_owned()));
                };
                let line = final_line
                    .parse()
                    .map_err(|_| GitError::Parse(text.to_string()))?;
                commits.entry(hash.to_string()).or_insert(BlameCommit {
                    author: String::new(),
                    time: 0,
                    summary: String::new(),
                });
                current = Some((hash.to_string(), line));
            }
            Some((hash, _)) => {
                let c = commits
                    .get_mut(hash)
                    .ok_or_else(|| GitError::Parse(hash.clone()))?;
                if let Some(v) = text.strip_prefix("author ") {
                    c.author = v.to_string();
                } else if let Some(v) = text.strip_prefix("author-time ") {
                    c.time = v.parse().unwrap_or(0);
                } else if let Some(v) = text.strip_prefix("summary ") {
                    c.summary = v.to_string();
                }
            }
            None => {}
        }
    }
    Ok(Blame { lines, commits })
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileCommit {
    pub hash: String,
    pub author: String,
    pub time: i64,
    pub subject: String,
    /// The file's path in this commit (it changes across renames).
    pub path: String,
    /// Previous path, when this commit renamed the file.
    pub orig_path: Option<String>,
    pub status: char,
}

/// Commits that touched `path`, newest first, following renames.
pub fn file_history(repo: &Path, path: &str) -> Result<Vec<FileCommit>> {
    check_rel_path(path)?;
    let out = runner::run(
        repo,
        &[
            "log",
            "--follow",
            "-z",
            "--format=%H%x00%an%x00%at%x00%s",
            "--name-status",
            "--",
            path,
        ],
    )?;
    parse_file_history(&out)
}

/// Parses `log --follow -z --format=%H%x00%an%x00%at%x00%s --name-status`: four
/// fields, then (after a newline) a status code and one or two paths.
pub fn parse_file_history(out: &[u8]) -> Result<Vec<FileCommit>> {
    let tokens: Vec<String> = out
        .split(|&b| b == 0)
        .map(|t| {
            String::from_utf8_lossy(t)
                .trim_start_matches('\n')
                .to_string()
        })
        .collect();
    let is_status = |t: &str| {
        let mut c = t.chars();
        c.next().is_some_and(|k| "AMDRCTU".contains(k)) && c.all(|d| d.is_ascii_digit())
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 <= tokens.len() && !tokens[i].is_empty() {
        let (hash, author, time, subject) =
            (&tokens[i], &tokens[i + 1], &tokens[i + 2], &tokens[i + 3]);
        i += 4;
        let mut fc = FileCommit {
            hash: hash.clone(),
            author: author.clone(),
            time: time.parse().map_err(|_| GitError::Parse(time.clone()))?,
            subject: subject.clone(),
            path: String::new(),
            orig_path: None,
            status: 'M',
        };
        if i < tokens.len() && is_status(&tokens[i]) {
            fc.status = tokens[i].chars().next().unwrap_or('M');
            i += 1;
            let mut take = || -> Result<String> {
                let t = tokens
                    .get(i)
                    .cloned()
                    .ok_or_else(|| GitError::Parse("history: missing path".into()))?;
                i += 1;
                Ok(t)
            };
            if matches!(fc.status, 'R' | 'C') {
                fc.orig_path = Some(take()?);
            }
            fc.path = take()?;
        }
        out.push(fc);
    }
    // Commits without a status line (e.g. merges) inherit the path of the next newer one.
    for k in 1..out.len() {
        if out[k].path.is_empty() {
            out[k].path = out[k - 1]
                .orig_path
                .clone()
                .unwrap_or_else(|| out[k - 1].path.clone());
        }
    }
    Ok(out)
}
