//! Git LFS through the `git lfs` extension, when it is installed.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::Serialize;

use super::error::{GitError, Result};
use super::runner;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LfsFile {
    pub path: String,
    /// False when only the pointer is checked out (content not downloaded).
    pub downloaded: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lfs {
    /// `git lfs` is available.
    pub installed: bool,
    /// Patterns tracked in .gitattributes.
    pub patterns: Vec<String>,
    pub files: Vec<LfsFile>,
}

/// What LFS tracks in this repository; empty when LFS isn't installed.
pub fn status(repo: &Path) -> Result<Lfs> {
    if runner::run(repo, &["lfs", "version"]).is_err() {
        return Ok(Lfs {
            installed: false,
            patterns: Vec::new(),
            files: Vec::new(),
        });
    }
    let files = parse_ls_files(&String::from_utf8_lossy(&runner::run(
        repo,
        &["lfs", "ls-files"],
    )?));
    let patterns = parse_track(&String::from_utf8_lossy(&runner::run(
        repo,
        &["lfs", "track"],
    )?));
    Ok(Lfs {
        installed: true,
        patterns,
        files,
    })
}

/// Parses `git lfs ls-files`: `<oid> <*|-> <path>` per line (`*` = content present).
pub fn parse_ls_files(out: &str) -> Vec<LfsFile> {
    out.lines()
        .filter_map(|l| {
            let (_, rest) = l.split_once(' ')?;
            let (mark, path) = rest.split_once(' ')?;
            Some(LfsFile {
                path: path.to_string(),
                downloaded: mark == "*",
            })
        })
        .collect()
}

/// Parses `git lfs track` (no args): indented `<pattern> (<file>)` lines.
pub fn parse_track(out: &str) -> Vec<String> {
    out.lines()
        .filter(|l| l.starts_with(' ') || l.starts_with('\t'))
        .filter_map(|l| l.trim().rsplit_once(" (").map(|(p, _)| p.to_string()))
        .collect()
}

/// Starts tracking `pattern` (writes .gitattributes; commit it like any change).
pub fn track(repo: &Path, pattern: &str) -> Result<()> {
    let p = pattern.trim();
    if p.is_empty() || p.starts_with('-') || p.contains(['\n', '\0']) {
        return Err(GitError::InvalidInput(format!(
            "invalid pattern: {pattern:?}"
        )));
    }
    runner::run(repo, &["lfs", "track", p]).map(drop)
}

/// Downloads LFS content for the current checkout.
pub fn pull(repo: &Path, cancel: &AtomicBool, progress: impl FnMut(&str)) -> Result<()> {
    runner::run_streaming(repo, &["lfs", "pull"], cancel, progress).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ls_files_and_track() {
        let files = parse_ls_files("4d7a2146c8 * img/logo big.png\n8f2e1c0a11 - data.bin\n");
        assert_eq!(
            files,
            vec![
                LfsFile {
                    path: "img/logo big.png".into(),
                    downloaded: true
                },
                LfsFile {
                    path: "data.bin".into(),
                    downloaded: false
                },
            ]
        );
        let pats = parse_track("Listing tracked patterns\n    *.psd (.gitattributes)\n    assets/** (assets/.gitattributes)\nListing excluded patterns\n");
        assert_eq!(pats, vec!["*.psd", "assets/**"]);
    }
}
