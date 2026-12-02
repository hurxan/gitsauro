//! Single-file diffs, parsed from unified diff output.

use std::path::Path;

use serde::Serialize;

use super::error::{GitError, Result};
use super::{check_rel_path, runner};

/// The diff of one file.
#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub binary: bool,
    pub hunks: Vec<Hunk>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    /// The full `@@ -a,b +c,d @@ context` line.
    pub header: String,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: String,
    /// Followed by `\ No newline at end of file`.
    pub no_newline: bool,
}

#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Context,
    Add,
    Del,
}

/// Which side of a change to diff.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiffSide {
    /// Working tree vs index.
    Unstaged,
    /// Index vs HEAD.
    Staged,
    /// An untracked file, shown as all-new.
    Untracked,
}

/// Diffs `path` (and `orig_path` for renames) on the given side.
pub fn diff_file(
    repo: &Path,
    path: &str,
    orig_path: Option<&str>,
    side: DiffSide,
) -> Result<FileDiff> {
    check_rel_path(path)?;
    if let Some(o) = orig_path {
        check_rel_path(o)?;
    }
    let mut args = vec!["diff", "--no-ext-diff", "--no-textconv"];
    let mut ok = vec![0];
    match side {
        DiffSide::Unstaged => args.push("--"),
        DiffSide::Staged => args.extend(["--cached", "-M", "--"]),
        DiffSide::Untracked => {
            args.extend(["--no-index", "--", "/dev/null"]);
            ok.push(1); // --no-index exits 1 when the files differ
        }
    }
    args.extend(orig_path);
    args.push(path);
    parse(&runner::run_with(repo, &args, None, &ok)?)
}

/// Parses the unified diff of a single file.
pub fn parse(out: &[u8]) -> Result<FileDiff> {
    let mut d = FileDiff::default();
    let (mut rem_old, mut rem_new) = (0u32, 0u32);
    let (mut old, mut new) = (0u32, 0u32);
    let bad = |raw: &[u8]| GitError::Parse(String::from_utf8_lossy(raw).into_owned());

    for raw in out.split(|&b| b == b'\n') {
        if raw.starts_with(b"\\") {
            if let Some(l) = d.hunks.last_mut().and_then(|h| h.lines.last_mut()) {
                l.no_newline = true;
            }
            continue;
        }
        if rem_old > 0 || rem_new > 0 {
            let hunk = d.hunks.last_mut().ok_or_else(|| bad(raw))?;
            let text = String::from_utf8_lossy(raw.get(1..).unwrap_or_default()).into_owned();
            let (kind, old_line, new_line) = match raw.first() {
                Some(b' ') if rem_old > 0 && rem_new > 0 => {
                    (rem_old, rem_new, old, new) = (rem_old - 1, rem_new - 1, old + 1, new + 1);
                    (LineKind::Context, Some(old - 1), Some(new - 1))
                }
                Some(b'-') if rem_old > 0 => {
                    (rem_old, old) = (rem_old - 1, old + 1);
                    (LineKind::Del, Some(old - 1), None)
                }
                Some(b'+') if rem_new > 0 => {
                    (rem_new, new) = (rem_new - 1, new + 1);
                    (LineKind::Add, None, Some(new - 1))
                }
                _ => return Err(bad(raw)),
            };
            hunk.lines.push(DiffLine {
                kind,
                old_line,
                new_line,
                text,
                no_newline: false,
            });
            continue;
        }
        if raw.starts_with(b"@@ ") {
            let header = String::from_utf8_lossy(raw).into_owned();
            let (os, ol, ns, nl) = parse_hunk_header(&header).ok_or_else(|| bad(raw))?;
            (rem_old, rem_new, old, new) = (ol, nl, os, ns);
            d.hunks.push(Hunk {
                header,
                old_start: os,
                old_lines: ol,
                new_start: ns,
                new_lines: nl,
                lines: Vec::new(),
            });
        } else if raw.starts_with(b"Binary files ") {
            d.binary = true;
        }
    }
    if rem_old > 0 || rem_new > 0 {
        return Err(GitError::Parse("truncated hunk".into()));
    }
    Ok(d)
}

/// `@@ -a,b +c,d @@` → (a, b, c, d); a missing count means 1.
fn parse_hunk_header(h: &str) -> Option<(u32, u32, u32, u32)> {
    let mut parts = h.split(' ').skip(1);
    let (os, ol) = range(parts.next()?.strip_prefix('-')?)?;
    let (ns, nl) = range(parts.next()?.strip_prefix('+')?)?;
    Some((os, ol, ns, nl))
}

fn range(r: &str) -> Option<(u32, u32)> {
    match r.split_once(',') {
        Some((s, n)) => Some((s.parse().ok()?, n.parse().ok()?)),
        None => Some((r.parse().ok()?, 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunk_headers() {
        assert_eq!(
            parse_hunk_header("@@ -1,3 +1,4 @@ fn x"),
            Some((1, 3, 1, 4))
        );
        assert_eq!(parse_hunk_header("@@ -0,0 +1 @@"), Some((0, 0, 1, 1)));
        assert_eq!(parse_hunk_header("@@ -5 +5,0 @@"), Some((5, 1, 5, 0)));
        assert_eq!(parse_hunk_header("@@@ -1,2 -1,2 +1,3 @@@"), None);
    }

    #[test]
    fn rejects_truncated_hunk() {
        assert!(parse(b"@@ -1,2 +1,2 @@\n a\n").is_err());
    }
}
