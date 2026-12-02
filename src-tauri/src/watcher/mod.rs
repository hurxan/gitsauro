//! Notices changes in the working tree and in `.git`, and tells the frontend
//! (debounced), ignoring what GitSauro's own git commands just did.

use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

use notify::{RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter};

const DEBOUNCE: Duration = Duration::from_millis(300);

/// Paths whose changes never matter to the UI (object store, reflogs, locks).
pub fn ignored(repo: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(repo) else {
        return true;
    };
    let parts: Vec<_> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect();
    let in_git = parts.first() == Some(&".git");
    path.extension().is_some_and(|e| e == "lock")
        || (in_git
            && matches!(
                parts.get(1),
                Some(&"objects" | &"logs" | &"gitsauro" | &"fsmonitor--daemon")
            ))
}

/// Watches `repo` until the returned watcher is dropped; emits `repo-changed`.
pub fn watch(app: AppHandle, repo: PathBuf) -> notify::Result<notify::RecommendedWatcher> {
    let (tx, rx) = channel::<()>();
    let root = repo.clone();
    // A linked worktree keeps HEAD and index in a git dir outside `repo` (`.git` is a file).
    let git_dir = crate::git::runner::run(&repo, &["rev-parse", "--absolute-git-dir"])
        .ok()
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o).trim()))
        .filter(|d| !d.starts_with(&repo));
    let outside = git_dir.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        let noise = |p: &PathBuf| match &outside {
            Some(d) if p.starts_with(d) => p.extension().is_some_and(|e| e == "lock"),
            _ => ignored(&root, p),
        };
        if ev.kind.is_access() || ev.paths.iter().all(noise) {
            return;
        }
        if !crate::git::runner::busy_within(DEBOUNCE) {
            let _ = tx.send(());
        }
    })?;
    watcher.watch(&repo, RecursiveMode::Recursive)?;
    if let Some(d) = &git_dir {
        // shortcut: refs in the shared common dir aren't watched; focus refresh covers branch moves made elsewhere.
        watcher.watch(d, RecursiveMode::NonRecursive)?;
    }
    std::thread::spawn(move || {
        // Ends when the watcher (and with it the sender) is dropped.
        while rx.recv().is_ok() {
            loop {
                match rx.recv_timeout(DEBOUNCE) {
                    Ok(()) => continue,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            let _ = app.emit("repo-changed", ());
        }
    });
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_noise() {
        let r = Path::new("/r");
        assert!(ignored(r, Path::new("/r/.git/objects/ab/cd")));
        assert!(ignored(r, Path::new("/r/.git/index.lock")));
        assert!(ignored(r, Path::new("/elsewhere/x")));
        assert!(!ignored(r, Path::new("/r/.git/HEAD")));
        assert!(!ignored(r, Path::new("/r/src/objects/x.rs")));
    }
}
