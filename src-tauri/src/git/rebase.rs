//! Rebase, including interactive rebase driven by a todo list prepared in the UI.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::commit::{outcome, Outcome};
use super::error::{GitError, Result};
use super::{check_hash, merge, runner};

/// Rebases the current branch onto `rev` (a branch name or commit id).
pub fn rebase_onto(repo: &Path, rev: &str) -> Result<Outcome> {
    merge::check_rev(repo, rev)?;
    outcome(
        repo,
        runner::run(repo, &["rebase", "--end-of-options", rev]),
    )
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    pub hash: String,
    pub subject: String,
    /// Full message, used to prefill a reword.
    pub message: String,
}

/// Commits that an interactive rebase onto `base` would rewrite, oldest first.
pub fn todo(repo: &Path, base: &str) -> Result<Vec<TodoItem>> {
    check_hash(base)?;
    if runner::run(repo, &["merge-base", "--is-ancestor", base, "HEAD"]).is_err() {
        return Err(GitError::InvalidInput(
            "the commit is not an ancestor of HEAD".into(),
        ));
    }
    let range = format!("{base}..HEAD");
    let out = runner::run(
        repo,
        &[
            "log",
            "--reverse",
            "-z",
            "--format=%H%x00%P%x00%s%x00%B",
            &range,
        ],
    )?;
    let mut fields: Vec<String> = out
        .split(|&b| b == 0)
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect();
    if fields.last().is_some_and(|f| f.is_empty()) {
        fields.pop();
    }
    if !fields.len().is_multiple_of(4) {
        return Err(GitError::Parse(format!(
            "rebase todo: {} fields",
            fields.len()
        )));
    }
    fields
        .chunks(4)
        .map(|f| {
            if f[1].split_whitespace().count() > 1 {
                // shortcut: merges in the range aren't supported; add --rebase-merges if users need it.
                return Err(GitError::InvalidInput(
                    "the range contains merge commits".into(),
                ));
            }
            Ok(TodoItem {
                hash: f[0].clone(),
                subject: f[2].clone(),
                message: f[3].trim_end().to_string(),
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TodoAction {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub action: TodoAction,
    pub hash: String,
    /// New message for `Reword`.
    pub message: Option<String>,
}

/// Runs `git rebase -i base` with `steps` as the todo list (any order; every commit
/// from [`todo`] must appear exactly once).
pub fn interactive(repo: &Path, base: &str, steps: &[Step]) -> Result<Outcome> {
    let expected = todo(repo, base)?;
    let mut want: Vec<&str> = expected.iter().map(|t| t.hash.as_str()).collect();
    let mut got: Vec<&str> = steps.iter().map(|s| s.hash.as_str()).collect();
    want.sort_unstable();
    got.sort_unstable();
    if want != got {
        return Err(GitError::InvalidInput(
            "the todo list doesn't match the commits to rebase".into(),
        ));
    }
    let first_kept = steps.iter().find(|s| s.action != TodoAction::Drop);
    if first_kept.is_some_and(|s| matches!(s.action, TodoAction::Squash | TodoAction::Fixup)) {
        return Err(GitError::InvalidInput(
            "the first commit can't be squashed into a previous one".into(),
        ));
    }

    let dir = work_dir(repo)?;
    let mut text = String::new();
    for (i, s) in steps.iter().enumerate() {
        check_hash(&s.hash)?;
        let verb = match s.action {
            TodoAction::Pick | TodoAction::Reword => "pick",
            TodoAction::Edit => "edit",
            TodoAction::Squash => "squash",
            TodoAction::Fixup => "fixup",
            TodoAction::Drop => "drop",
        };
        text.push_str(&format!("{verb} {}\n", s.hash));
        if s.action == TodoAction::Reword {
            let msg = s.message.as_deref().unwrap_or_default();
            if msg.trim().is_empty() {
                return Err(GitError::InvalidInput("empty commit message".into()));
            }
            // Reword without an editor: amend right after picking, from a message file.
            let file = dir.join(format!("reword-{i}"));
            std::fs::write(&file, msg)?;
            text.push_str(&format!(
                "exec git commit --amend --allow-empty --no-verify -q -F {}\n",
                sh_quote(&file.to_string_lossy())
            ));
        }
    }
    let todo_file = dir.join("todo");
    std::fs::write(&todo_file, text)?;

    // git calls the sequence editor (through sh) with the todo path; we overwrite it with ours.
    let env: [(&str, &OsStr); 2] = [
        ("GIT_SEQUENCE_EDITOR", OsStr::new("cp \"$GITSAURO_TODO\"")),
        ("GITSAURO_TODO", todo_file.as_os_str()),
    ];
    let result = runner::run_env(
        repo,
        &["rebase", "-i", "--end-of-options", base],
        None,
        &[0],
        &env,
    );
    outcome(repo, result)
}

/// A fresh `.git/gitsauro/rebase` folder for todo and message files.
fn work_dir(repo: &Path) -> Result<PathBuf> {
    let out = runner::run(
        repo,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "gitsauro/rebase",
        ],
    )?;
    let dir = PathBuf::from(String::from_utf8_lossy(&out).trim_end());
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Single-quotes `s` for sh.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn quoting() {
        assert_eq!(super::sh_quote("/a b/c"), "'/a b/c'");
        assert_eq!(super::sh_quote("it's"), "'it'\\''s'");
    }
}
