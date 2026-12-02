//! History: commit pages for the graph, refs, commit details and search.

use std::path::Path;

use serde::Serialize;

use super::diff::{self, FileDiff};
use super::error::{GitError, Result};
use super::{check_hash, check_rel_path, runner};
use crate::graph::{GraphBuilder, GraphRow};

/// Revisions shown in the graph: every branch, remote branch and tag, plus a detached HEAD.
const ALL_REFS: [&str; 4] = ["--branches", "--remotes", "--tags", "HEAD"];

/// One commit in the history list, with its graph row.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    /// Author time, seconds since the epoch.
    pub time: i64,
    pub subject: String,
    pub graph: GraphRow,
}

/// A page of history.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    pub commits: Vec<Commit>,
    /// True when the history has no more commits after this page.
    pub done: bool,
}

/// Streams history pages, keeping graph lanes consistent across pages.
#[derive(Debug, Default)]
pub struct LogWalk {
    graph: GraphBuilder,
    filter: LogFilter,
    /// One `git log` for the whole walk, read a page at a time.
    stream: Option<runner::Stream>,
    finished: bool,
}

/// Which refs the graph shows. Ref names are full (`refs/heads/x`).
#[derive(Debug, Default, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogFilter {
    /// Show only these refs (and their history); empty = everything.
    pub solo: Vec<String>,
    /// Leave these refs out (when `solo` is empty).
    pub hidden: Vec<String>,
}

impl LogFilter {
    /// Checks every name is an existing branch, remote branch or tag.
    fn validate(&self, repo: &Path) -> Result<()> {
        for r in self.solo.iter().chain(&self.hidden) {
            let ok = ["refs/heads/", "refs/remotes/", "refs/tags/"]
                .iter()
                .any(|p| r.starts_with(p))
                && runner::run(repo, &["show-ref", "--verify", "-q", r]).is_ok();
            if !ok {
                return Err(GitError::InvalidInput(format!("unknown ref: {r}")));
            }
        }
        Ok(())
    }

    /// Revision arguments for `git log`.
    fn args(&self) -> Vec<String> {
        if !self.solo.is_empty() {
            return self.solo.clone();
        }
        // --exclude only applies to the next --branches/--remotes/--tags, so repeat it.
        let mut out = Vec::new();
        // and patterns are relative to that set's namespace (no refs/heads/ prefix).
        for (set, ns) in [
            ("--branches", "refs/heads/"),
            ("--remotes", "refs/remotes/"),
            ("--tags", "refs/tags/"),
        ] {
            out.extend(
                self.hidden
                    .iter()
                    .filter_map(|h| h.strip_prefix(ns))
                    .map(|h| format!("--exclude={h}")),
            );
            out.push(set.to_string());
        }
        out.push("HEAD".into());
        out
    }
}

impl LogWalk {
    /// A fresh walk showing only what `filter` selects.
    pub fn with_filter(repo: &Path, filter: LogFilter) -> Result<LogWalk> {
        filter.validate(repo)?;
        Ok(LogWalk {
            filter,
            ..LogWalk::default()
        })
    }

    /// Loads the next `count` commits.
    pub fn next_page(&mut self, repo: &Path, count: usize) -> Result<LogPage> {
        let mut out = Vec::new();
        let mut n = 0;
        while !self.finished && n < count {
            if self.stream.is_none() {
                self.stream = Some(self.spawn(repo)?);
            }
            let Some(stream) = self.stream.as_mut() else {
                break;
            };
            for i in 0..6 {
                match stream.next_field() {
                    Ok(Some(f)) => {
                        out.extend_from_slice(&f);
                        out.push(0);
                    }
                    Ok(None) if i == 0 => {
                        self.finished = true;
                        break;
                    }
                    Ok(None) => return Err(GitError::Parse("log: truncated commit".into())),
                    // A repository without commits has no HEAD yet: empty history, not an error.
                    Err(GitError::Failed { .. }) if i == 0 && !has_commits(repo)? => {
                        self.finished = true;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
            if !self.finished {
                n += 1;
            }
        }
        if self.finished {
            self.stream = None;
        }
        let commits = parse_log(&out)?
            .into_iter()
            .map(|c| {
                let graph = self.graph.push(&c.hash, &c.parents);
                Commit { graph, ..c }
            })
            .collect();
        Ok(LogPage {
            commits,
            done: self.finished,
        })
    }

    fn spawn(&self, repo: &Path) -> Result<runner::Stream> {
        let revs = self.filter.args();
        let mut args = vec![
            "log",
            "--date-order",
            "-z",
            "--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%s",
        ];
        args.extend(revs.iter().map(String::as_str));
        args.push("--");
        runner::spawn_stream(repo, &args)
    }
}

fn has_commits(repo: &Path) -> Result<bool> {
    let out = runner::run_with(
        repo,
        &["rev-parse", "--verify", "-q", "HEAD"],
        None,
        &[0, 1],
    )?;
    Ok(!out.is_empty())
}

/// Parses `git log -z --format=%H%x00%P%x00%an%x00%ae%x00%at%x00%s`: six NUL-separated
/// fields per commit, commits also NUL-separated. The graph row is left empty.
pub fn parse_log(out: &[u8]) -> Result<Vec<Commit>> {
    const FIELDS: usize = 6;
    let mut fields: Vec<&[u8]> = out.split(|&b| b == 0).collect();
    if fields.last().is_some_and(|f| f.is_empty()) {
        fields.pop();
    }
    if !fields.len().is_multiple_of(FIELDS) {
        return Err(GitError::Parse(format!("log: {} fields", fields.len())));
    }
    fields
        .chunks(FIELDS)
        .map(|f| {
            let s = |i: usize| String::from_utf8_lossy(f[i]).into_owned();
            Ok(Commit {
                hash: s(0),
                parents: s(1).split_whitespace().map(str::to_string).collect(),
                author: s(2),
                email: s(3),
                time: s(4).parse().map_err(|_| GitError::Parse(s(4)))?,
                subject: s(5),
                graph: GraphRow::default(),
            })
        })
        .collect()
}

#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum RefKind {
    Local,
    Remote,
    Tag,
}

/// A branch or tag and the commit it points to.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RefInfo {
    /// Short name, e.g. `main`, `origin/main`, `v1.0`.
    pub name: String,
    pub kind: RefKind,
    /// The commit (annotated tags are peeled).
    pub target: String,
    /// Upstream of a local branch, e.g. `origin/main`.
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// The upstream branch was deleted on the remote.
    pub gone: bool,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Refs {
    /// Commit HEAD points to; `None` before the first commit.
    pub head: Option<String>,
    /// Checked-out branch; `None` when detached.
    pub head_branch: Option<String>,
    pub refs: Vec<RefInfo>,
}

/// Lists branches, remote branches and tags.
pub fn refs(repo: &Path) -> Result<Refs> {
    let out = runner::run(
        repo,
        &[
            "for-each-ref",
            "--format=%(objectname)%00%(*objectname)%00%(refname)%00%(upstream:short)%00%(upstream:track)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )?;
    let mut refs = Vec::new();
    // Ref names can't contain newlines or NUL (git check-ref-format), so line splitting is safe.
    for line in String::from_utf8_lossy(&out).lines() {
        let mut f = line.split('\0');
        let (Some(oid), Some(peeled), Some(full), Some(upstream), Some(track)) =
            (f.next(), f.next(), f.next(), f.next(), f.next())
        else {
            return Err(GitError::Parse(line.to_string()));
        };
        let (kind, name) = if let Some(n) = full.strip_prefix("refs/heads/") {
            (RefKind::Local, n)
        } else if let Some(n) = full.strip_prefix("refs/remotes/") {
            if n.ends_with("/HEAD") {
                continue; // symbolic origin/HEAD duplicates the default branch
            }
            (RefKind::Remote, n)
        } else if let Some(n) = full.strip_prefix("refs/tags/") {
            (RefKind::Tag, n)
        } else {
            continue;
        };
        let target = if peeled.is_empty() { oid } else { peeled };
        let (ahead, behind, gone) = parse_track(track);
        refs.push(RefInfo {
            name: name.to_string(),
            kind,
            target: target.to_string(),
            upstream: (!upstream.is_empty()).then(|| upstream.to_string()),
            ahead,
            behind,
            gone,
        });
    }
    let head = if has_commits(repo)? {
        Some(trimmed(runner::run(repo, &["rev-parse", "HEAD"])?))
    } else {
        None
    };
    let branch = trimmed(runner::run_with(
        repo,
        &["symbolic-ref", "-q", "--short", "HEAD"],
        None,
        &[0, 1],
    )?);
    Ok(Refs {
        head,
        head_branch: (!branch.is_empty()).then_some(branch),
        refs,
    })
}

/// Parses `%(upstream:track)`: `[ahead 1, behind 2]`, `[ahead 3]`, `[gone]` or empty.
fn parse_track(track: &str) -> (u32, u32, bool) {
    let inner = track.trim_start_matches('[').trim_end_matches(']');
    let (mut ahead, mut behind) = (0, 0);
    for part in inner.split(", ") {
        if let Some(n) = part.strip_prefix("ahead ") {
            ahead = n.parse().unwrap_or(0);
        } else if let Some(n) = part.strip_prefix("behind ") {
            behind = n.parse().unwrap_or(0);
        }
    }
    (ahead, behind, inner == "gone")
}

fn trimmed(out: Vec<u8>) -> String {
    String::from_utf8_lossy(&out).trim_end().to_string()
}

/// A file changed by a commit.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub path: String,
    pub orig_path: Option<String>,
    /// `A`, `M`, `D`, `R`, `C` or `T`.
    pub status: char,
}

/// Everything shown in the commit detail panel.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetail {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub author_time: i64,
    pub committer: String,
    pub committer_email: String,
    pub commit_time: i64,
    /// Full message.
    pub message: String,
    /// `%G?`: G good, B bad, U untrusted, X/Y expired, R revoked, E unverifiable, N unsigned.
    pub signature: String,
    /// Signer as reported by gpg/ssh (`%GS`), empty when unsigned.
    pub signer: String,
    /// Changes against the first parent (or the empty tree for a root commit).
    pub files: Vec<ChangedFile>,
}

/// Loads the detail of commit `hash`.
pub fn commit_detail(repo: &Path, hash: &str) -> Result<CommitDetail> {
    check_hash(hash)?;
    let out = runner::run(
        repo,
        &[
            "show",
            "-s",
            "-z",
            "--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%cn%x00%ce%x00%ct%x00%G?%x00%GS%x00%B",
            hash,
        ],
    )?;
    let f: Vec<String> = out
        .split(|&b| b == 0)
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    if f.len() < 11 {
        return Err(GitError::Parse(format!("show: {} fields", f.len())));
    }
    let time = |s: &str| s.parse::<i64>().map_err(|_| GitError::Parse(s.to_string()));
    let parents: Vec<String> = f[1].split_whitespace().map(str::to_string).collect();
    let files = changed_files(repo, hash, parents.first().map(String::as_str))?;
    Ok(CommitDetail {
        hash: f[0].clone(),
        author: f[2].clone(),
        email: f[3].clone(),
        author_time: time(&f[4])?,
        committer: f[5].clone(),
        committer_email: f[6].clone(),
        commit_time: time(&f[7])?,
        signature: f[8].clone(),
        signer: f[9].clone(),
        message: f[10].trim_end().to_string(),
        parents,
        files,
    })
}

fn changed_files(repo: &Path, hash: &str, parent: Option<&str>) -> Result<Vec<ChangedFile>> {
    let mut args = vec![
        "diff-tree",
        "-r",
        "-z",
        "-M",
        "--name-status",
        "--no-commit-id",
    ];
    match parent {
        Some(p) => args.extend([p, hash]),
        None => args.extend(["--root", hash]),
    }
    parse_name_status(&runner::run(repo, &args)?)
}

/// Parses `--name-status -z`: `X\0path\0`, or `R100\0old\0new\0` for renames and copies.
pub fn parse_name_status(out: &[u8]) -> Result<Vec<ChangedFile>> {
    let mut it = out
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf8_lossy);
    let mut files = Vec::new();
    while let Some(code) = it.next() {
        let status = code
            .chars()
            .next()
            .ok_or_else(|| GitError::Parse(code.to_string()))?;
        let mut path = || {
            it.next()
                .map(|p| p.into_owned())
                .ok_or_else(|| GitError::Parse(code.to_string()))
        };
        let (orig_path, path) = if matches!(status, 'R' | 'C') {
            (Some(path()?), path()?)
        } else {
            (None, path()?)
        };
        files.push(ChangedFile {
            path,
            orig_path,
            status,
        });
    }
    Ok(files)
}

/// Diff of one file in commit `hash` against its first parent.
pub fn commit_file_diff(
    repo: &Path,
    hash: &str,
    path: &str,
    orig_path: Option<&str>,
) -> Result<FileDiff> {
    check_hash(hash)?;
    check_rel_path(path)?;
    if let Some(o) = orig_path {
        check_rel_path(o)?;
    }
    let parent_spec = format!("{hash}^");
    let has_parent = runner::run_with(
        repo,
        &["rev-parse", "--verify", "-q", &parent_spec],
        None,
        &[0, 1],
    )?;
    let mut args = vec![
        "diff-tree",
        "-p",
        "-M",
        "--no-ext-diff",
        "--no-textconv",
        "--no-commit-id",
    ];
    if has_parent.is_empty() {
        args.extend(["--root", hash]);
    } else {
        args.extend([parent_spec.as_str(), hash]);
    }
    args.push("--");
    args.extend(orig_path);
    args.push(path);
    diff::parse(&runner::run(repo, &args)?)
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchField {
    Message,
    Author,
    Hash,
    File,
    /// Commits that add or remove this exact text (`git log -S`).
    Content,
}

/// Hashes of commits (newest first, graph order) matching `query`, at most `limit`.
pub fn search(repo: &Path, field: SearchField, query: &str, limit: usize) -> Result<Vec<String>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if !has_commits(repo)? {
        return Ok(Vec::new());
    }
    let max = format!("--max-count={limit}");
    let glob;
    let mut args = vec!["log", "--date-order", "--format=%H"];
    if field != SearchField::Hash {
        args.push(&max); // hash prefixes are filtered below, so scan everything
    }
    args.extend(ALL_REFS);
    match field {
        SearchField::Message => args.extend(["-i", "--fixed-strings", "--grep", query]),
        SearchField::Author => args.extend(["-i", "--fixed-strings", "--author", query]),
        SearchField::Hash => {
            if !query.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Ok(Vec::new());
            }
        }
        SearchField::Content => args.extend(["-S", query]),
        SearchField::File => {
            if query.contains('\0') {
                return Err(GitError::InvalidInput("NUL in query".into()));
            }
            // Case-insensitive substring match on any path, at any depth.
            glob = format!(":(glob,icase)**/*{}*", escape_glob(query));
            args.extend(["--", glob.as_str()]);
        }
    }
    // The file search is the one deliberate pattern: re-enable pathspec magic for it.
    let off = std::ffi::OsStr::new("0");
    let out = runner::run_env(repo, &args, None, &[0], &[("GIT_LITERAL_PATHSPECS", off)])?;
    let text = String::from_utf8_lossy(&out);
    let hashes = text.lines().map(str::to_string);
    Ok(match field {
        SearchField::Hash => {
            let q = query.to_ascii_lowercase();
            hashes.filter(|h| h.starts_with(&q)).take(limit).collect()
        }
        _ => hashes.collect(),
    })
}

fn escape_glob(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '*' | '?' | '[' | ']' | '\\' => vec!['\\', c],
            _ => vec![c],
        })
        .collect()
}

/// Files changed from `from` to `to`, or to the working tree when `to` is `None`.
pub fn compare(repo: &Path, from: &str, to: Option<&str>) -> Result<Vec<ChangedFile>> {
    check_hash(from)?;
    let mut args = vec!["diff", "-z", "-M", "--name-status", "--no-ext-diff", from];
    if let Some(to) = to {
        check_hash(to)?;
        args.push(to);
    }
    args.push("--");
    parse_name_status(&runner::run(repo, &args)?)
}

/// Diff of one file from `from` to `to` (or the working tree).
pub fn compare_file_diff(
    repo: &Path,
    from: &str,
    to: Option<&str>,
    path: &str,
    orig_path: Option<&str>,
) -> Result<FileDiff> {
    check_hash(from)?;
    check_rel_path(path)?;
    let mut args = vec!["diff", "-M", "--no-ext-diff", "--no-textconv", from];
    if let Some(to) = to {
        check_hash(to)?;
        args.push(to);
    }
    args.push("--");
    if let Some(o) = orig_path {
        check_rel_path(o)?;
        args.push(o);
    }
    args.push(path);
    diff::parse(&runner::run(repo, &args)?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn track_strings() {
        assert_eq!(super::parse_track("[ahead 1, behind 2]"), (1, 2, false));
        assert_eq!(super::parse_track("[behind 7]"), (0, 7, false));
        assert_eq!(super::parse_track("[gone]"), (0, 0, true));
        assert_eq!(super::parse_track(""), (0, 0, false));
    }
}
