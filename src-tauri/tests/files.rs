mod common;
use common::Repo;
use gitsauro_lib::git::{blame, worktree};

#[test]
fn blame_and_history_follow_renames() {
    let r = Repo::new();
    r.commit_file("old.txt", "a\nb\n", "first");
    r.git(&["mv", "old.txt", "new name.txt"]);
    r.git(&["commit", "-q", "-m", "rename"]);
    r.commit_file("new name.txt", "a\nB\n", "edit");

    let b = blame::blame(r.path(), "new name.txt", None).unwrap();
    assert_eq!(b.lines.len(), 2);
    assert_eq!(b.commits[&b.lines[0].hash].summary, "first");
    assert_eq!(b.commits[&b.lines[1].hash].summary, "edit");
    assert_eq!(b.lines[1].text, "B");

    let h = blame::file_history(r.path(), "new name.txt").unwrap();
    let subj: Vec<_> = h.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subj, ["edit", "rename", "first"]);
    assert_eq!(h[1].orig_path.as_deref(), Some("old.txt"));
    assert_eq!(h[2].path, "old.txt");
    assert!(blame::blame(r.path(), "../x", None).is_err());
}

#[test]
fn worktree_add_list_remove() {
    let r = Repo::new();
    r.commit_file("f", "x", "c");
    let parent = tempfile::TempDir::new().unwrap();
    let wt = parent.path().join("wt");
    let wt_s = wt.to_string_lossy().into_owned();
    worktree::add(r.path(), &wt_s, None, Some("feat"), None).unwrap();
    let list = worktree::worktrees(r.path()).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].branch.as_deref(), Some("feat"));
    let main = list[0].path.clone();
    assert!(worktree::remove(r.path(), &main, false).is_err());
    worktree::remove(r.path(), &list[1].path, false).unwrap();
    assert_eq!(worktree::worktrees(r.path()).unwrap().len(), 1);
    assert!(worktree::submodules(r.path()).unwrap().is_empty());
}

#[test]
fn write_worktree_stays_inside_the_repository() {
    use gitsauro_lib::git::blob;
    let r = Repo::new();
    blob::write_worktree(r.path(), "dir/new.txt", "hello\n").unwrap();
    assert_eq!(
        std::fs::read_to_string(r.path().join("dir/new.txt")).unwrap(),
        "hello\n"
    );
    assert!(blob::write_worktree(r.path(), ".git/config", "x").is_err());
    assert!(blob::write_worktree(r.path(), ".GIT/config", "x").is_err());
    assert!(blob::write_worktree(r.path(), "../escape.txt", "x").is_err());
    assert!(blob::write_worktree(r.path(), "/etc/passwd", "x").is_err());
    assert!(blob::write_worktree(r.path(), "dir", "x").is_err());
    assert_eq!(
        blob::read_worktree_text(r.path(), "dir/new.txt").unwrap(),
        "hello\n"
    );
    assert_eq!(
        blob::read_worktree_text(r.path(), "missing.txt").unwrap(),
        ""
    );
    std::fs::write(r.path().join("bin"), [0u8, 159, 146]).unwrap();
    assert!(blob::read_worktree_text(r.path(), "bin").is_err());
    std::fs::write(
        r.path().join("big"),
        vec![b'a'; blob::EDIT_MAX as usize + 1],
    )
    .unwrap();
    assert!(blob::read_worktree_text(r.path(), "big").is_err());
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), r.path().join("link")).unwrap();
        assert!(blob::write_worktree(r.path(), "link/evil.txt", "x").is_err());
        assert!(!outside.path().join("evil.txt").exists());
    }
}

#[test]
fn paths_are_literal_not_patterns() {
    use gitsauro_lib::git::index;
    let r = Repo::new();
    r.commit_file("t.c", "one\n", "init");
    std::fs::write(r.path().join("t.c"), "changed\n").unwrap();
    for f in ["[ab].txt", "a.txt", "b.txt"] {
        std::fs::write(r.path().join(f), "x\n").unwrap();
    }
    index::delete_untracked(r.path(), &["[ab].txt".into()]).unwrap();
    assert!(!r.path().join("[ab].txt").exists());
    assert!(r.path().join("a.txt").exists() && r.path().join("b.txt").exists());
    // Windows forbids "*" in file names.
    #[cfg(unix)]
    {
        std::fs::write(r.path().join("*.c"), "x\n").unwrap();
        index::stage(r.path(), &["*.c".into()]).unwrap();
        assert_eq!(r.git(&["diff", "--cached", "--name-only"]), "*.c\n");
    }
}
