//! Creating repositories: init and clone.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::error::{GitError, Result};
use super::runner;

/// Initializes a repository in `dir` (created if missing) and returns its path.
pub fn init(dir: &str) -> Result<PathBuf> {
    let path = PathBuf::from(dir);
    if !path.is_absolute() {
        return Err(GitError::InvalidInput(format!(
            "not an absolute path: {dir:?}"
        )));
    }
    std::fs::create_dir_all(&path)?;
    runner::run(&path, &["init", "-q"])?;
    Ok(path)
}

/// Clones `url` into `parent/name` and returns the new repository's path.
pub fn clone(
    url: &str,
    parent: &str,
    name: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<PathBuf> {
    let parent = Path::new(parent);
    if !parent.is_absolute() || !parent.is_dir() {
        return Err(GitError::InvalidInput(format!(
            "not a folder: {}",
            parent.display()
        )));
    }
    if url.trim().is_empty() || url.starts_with('-') || url.chars().any(char::is_control) {
        return Err(GitError::InvalidInput(format!("invalid url: {url:?}")));
    }
    // One plain path component: no separators, no "..", nothing option-like.
    if name.is_empty()
        || name.starts_with(['-', '.'])
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(GitError::InvalidInput(format!(
            "invalid folder name: {name:?}"
        )));
    }
    let dest = parent.join(name);
    if dest.exists() {
        return Err(GitError::InvalidInput(format!(
            "{} already exists",
            dest.display()
        )));
    }
    let result = runner::run_streaming(
        parent,
        &["clone", "--progress", "--", url, name],
        cancel,
        progress,
    );
    if result.is_err() && dest.exists() {
        // git removes its own partial clone, except when killed by a cancel.
        let _ = std::fs::remove_dir_all(&dest);
    }
    result.map(|_| dest)
}

/// Suggests a folder name for `url`: its last path segment without `.git`.
pub fn name_from_url(url: &str) -> String {
    let last = url
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\', ':'])
        .next()
        .unwrap_or("");
    last.strip_suffix(".git").unwrap_or(last).to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_from_urls() {
        assert_eq!(super::name_from_url("git@github.com:org/proj.git"), "proj");
        assert_eq!(super::name_from_url("https://host/a/b/repo/"), "repo");
        assert_eq!(super::name_from_url("/local/path/x.git"), "x");
    }
}
