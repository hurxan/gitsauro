//! Staging, unstaging and discarding: whole files, hunks or single lines.

use std::path::Path;

use serde::Deserialize;

use super::diff::{self, DiffLine, DiffSide, LineKind};
use super::error::{GitError, Result};
use super::{check_rel_path, runner};

/// Stages `paths` (including deletions and new files).
pub fn stage(repo: &Path, paths: &[String]) -> Result<()> {
    with_paths(repo, &["add", "-A", "--"], paths)
}

/// Unstages `paths`; also works before the first commit.
pub fn unstage(repo: &Path, paths: &[String]) -> Result<()> {
    with_paths(repo, &["reset", "-q", "--"], paths)
}

/// Throws away unstaged changes to tracked `paths` (restores them from the index).
pub fn discard(repo: &Path, paths: &[String]) -> Result<()> {
    with_paths(repo, &["restore", "--worktree", "--"], paths)
}

/// Deletes untracked `paths`. `git clean` refuses anything tracked, so nothing committed can be lost here.
pub fn delete_untracked(repo: &Path, paths: &[String]) -> Result<()> {
    with_paths(repo, &["clean", "-f", "-q", "--"], paths)
}

fn with_paths(repo: &Path, cmd: &[&str], paths: &[String]) -> Result<()> {
    for p in paths {
        check_rel_path(p)?;
    }
    if paths.is_empty() {
        return Ok(());
    }
    let mut args = cmd.to_vec();
    args.extend(paths.iter().map(String::as_str));
    runner::run(repo, &args).map(drop)
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PatchAction {
    /// Unstaged → index.
    Stage,
    /// Index → unstaged.
    Unstage,
    /// Remove from the working tree (unstaged changes only).
    Discard,
}

/// Applies part of a file's diff: hunk `hunk` (whose header must still be `header`,
/// so a diff that changed meanwhile is refused), restricted to the line indices in
/// `lines` when given.
pub fn apply_selection(
    repo: &Path,
    path: &str,
    action: PatchAction,
    hunk: usize,
    header: &str,
    lines: Option<&[usize]>,
) -> Result<()> {
    check_rel_path(path)?;
    let side = match action {
        PatchAction::Unstage => DiffSide::Staged,
        PatchAction::Stage | PatchAction::Discard => DiffSide::Unstaged,
    };
    let current = diff::diff_file(repo, path, None, side)?;
    let h = current
        .hunks
        .get(hunk)
        .filter(|h| h.header == header)
        .ok_or_else(|| GitError::InvalidInput("the diff changed; refresh and try again".into()))?;
    if let Some(sel) = lines {
        if sel.iter().any(|&i| i >= h.lines.len()) {
            return Err(GitError::InvalidInput("line index out of range".into()));
        }
    }
    // Diff lines are decoded lossily: rebuilding a patch from them would rewrite non-UTF-8 bytes.
    if lines.is_some() && h.lines.iter().any(|l| l.text.contains('\u{FFFD}')) {
        return Err(GitError::InvalidInput(
            "this change isn't UTF-8 text: stage the whole hunk or file".into(),
        ));
    }
    let reverse = action != PatchAction::Stage;
    let patch = build_patch(path, (h.old_start, h.new_start), &h.lines, lines, reverse)?;
    let mut args = vec!["apply", "--recount", "--whitespace=nowarn"];
    if action != PatchAction::Discard {
        args.push("--cached");
    }
    if reverse {
        args.push("--reverse");
    }
    args.push("-");
    runner::run_with(repo, &args, Some(patch.as_bytes()), &[0]).map(drop)
}

/// Builds a one-hunk patch for `path` keeping only the selected changed lines
/// (all of them when `sel` is `None`). Unselected changes are neutralised on the
/// side the patch is matched against: forward patches match the old side, so an
/// unselected deletion becomes context and an unselected addition is dropped;
/// reverse patches match the new side, so it's the other way round.
/// `starts` are the hunk's original line numbers, so git applies it at the right
/// place even when the same context appears elsewhere in the file.
/// Refuses when no changed line is selected, or when the selection would glue a line
/// that has no final newline to the next one.
pub fn build_patch(
    path: &str,
    starts: (u32, u32),
    lines: &[DiffLine],
    sel: Option<&[usize]>,
    reverse: bool,
) -> Result<String> {
    let picked = |i: usize| sel.is_none_or(|s| s.contains(&i));
    // Per change block, the side the patch is matched against (old when forward, new
    // when reverse) keeps its order, unselected lines turned into context; the other
    // side's selected lines sit next to the selected ones, so a replaced line keeps
    // its place ("-b +B" out of "b c → B C" gives "B c", not "c B").
    let mut ordered: Vec<(char, &DiffLine)> = Vec::new();
    let mut block: Vec<(usize, &DiffLine)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if l.kind == LineKind::Context {
            ordered.extend(arrange_block(&block, &picked, reverse));
            block.clear();
            ordered.push((' ', l));
        } else {
            block.push((i, l));
        }
    }
    ordered.extend(arrange_block(&block, &picked, reverse));
    let any = ordered.iter().any(|&(p, _)| p != ' ');
    let mut body = String::new();
    // Sides (old, new) whose last line was already written without a newline.
    let mut ended = (false, false);
    for (prefix, l) in ordered {
        let glued = match prefix {
            '-' => ended.0,
            '+' => ended.1,
            _ => ended.0 || ended.1,
        };
        if glued {
            return Err(GitError::InvalidInput(
                "the last line has no newline: select it together with the lines after it".into(),
            ));
        }
        body.push(prefix);
        body.push_str(&l.text);
        body.push('\n');
        if l.no_newline {
            body.push_str("\\ No newline at end of file\n");
            match prefix {
                '-' => ended.0 = true,
                '+' => ended.1 = true,
                _ => ended = (true, true),
            }
        }
    }
    // Line counts are placeholders; `git apply --recount` recomputes them.
    let (old, new) = starts;
    let (a, b) = (quote(&format!("a/{path}")), quote(&format!("b/{path}")));
    if !any {
        return Err(GitError::InvalidInput("nothing selected".into()));
    }
    Ok(format!(
        "diff --git {a} {b}\n--- {a}\n+++ {b}\n@@ -{old} +{new} @@\n{body}"
    ))
}

/// Orders one run of changed lines for [`build_patch`].
fn arrange_block<'a>(
    block: &[(usize, &'a DiffLine)],
    picked: &impl Fn(usize) -> bool,
    reverse: bool,
) -> Vec<(char, &'a DiffLine)> {
    let (kept, moved, mark) = if reverse {
        (LineKind::Add, LineKind::Del, ('+', '-'))
    } else {
        (LineKind::Del, LineKind::Add, ('-', '+'))
    };
    let mut out: Vec<(char, &DiffLine)> = block
        .iter()
        .filter(|(_, l)| l.kind == kept)
        .map(|&(i, l)| (if picked(i) { mark.0 } else { ' ' }, l))
        .collect();
    let others = block
        .iter()
        .filter(|&&(i, l)| l.kind == moved && picked(i))
        .map(|&(_, l)| (mark.1, l));
    // Forward: additions after the last selected deletion; reverse: deletions before the first selected addition.
    let at = if reverse {
        out.iter().position(|&(p, _)| p == mark.0).unwrap_or(0)
    } else {
        out.iter()
            .rposition(|&(p, _)| p == mark.0)
            .map_or(out.len(), |i| i + 1)
    };
    out.splice(at..at, others);
    out
}

/// C-quotes a patch path the way git does when it holds quotes, backslashes or control characters.
fn quote(p: &str) -> String {
    if !p.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
        return p.to_string();
    }
    let mut out = String::from("\"");
    for c in p.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\{:03o}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
