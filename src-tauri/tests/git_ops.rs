//! Integration tests: real git, real repositories.

mod common;

use common::Repo;
use gitsauro_lib::git::diff::{diff_file, DiffSide, LineKind};
use gitsauro_lib::git::status::{status, EntryKind, FileStatus};
use gitsauro_lib::git::{self, commit, index, runner, GitError};

fn find<'a>(files: &'a [FileStatus], path: &str) -> &'a FileStatus {
    files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} not in {files:?}"))
}

// ---- runner ----

#[test]
fn version_is_supported() {
    assert!(runner::check_version().unwrap().starts_with("git version"));
}

#[test]
fn failure_carries_stderr_and_code() {
    let r = Repo::new();
    match runner::run(r.path(), &["rev-parse", "--verify", "nope"]) {
        Err(GitError::Failed { code, stderr, .. }) => {
            assert_eq!(code, Some(128));
            assert!(stderr.contains("fatal"), "{stderr}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn stdin_and_allowed_exit_codes() {
    let r = Repo::new();
    let out = runner::run_with(
        r.path(),
        &["hash-object", "--stdin"],
        Some(b"hello\n"),
        &[0],
    )
    .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out).trim(),
        "ce013625030ba8dba906f756967f9e9ca394464a"
    );
    r.write("a", "1");
    r.write("b", "2");
    assert!(runner::run(r.path(), &["diff", "--no-index", "a", "b"]).is_err());
    assert!(runner::run_with(r.path(), &["diff", "--no-index", "a", "b"], None, &[0, 1]).is_ok());
}

#[test]
fn open_finds_toplevel_and_rejects_non_repos() {
    let r = Repo::new();
    r.write("sub/x", "");
    let root = git::open(r.path().join("sub").to_str().unwrap()).unwrap();
    assert_eq!(
        root.canonicalize().unwrap(),
        r.path().canonicalize().unwrap()
    );

    let plain = tempfile::TempDir::new().unwrap();
    assert!(matches!(
        git::open(plain.path().to_str().unwrap()),
        Err(GitError::NotARepo(_))
    ));
    assert!(matches!(
        git::open("/definitely/not/here"),
        Err(GitError::NotARepo(_))
    ));
}

// ---- status ----

#[test]
fn status_of_empty_repo() {
    let r = Repo::new();
    let st = status(r.path()).unwrap();
    assert_eq!(st.branch.head.as_deref(), Some("main"));
    assert_eq!(st.branch.oid, None);
    assert!(st.files.is_empty());
}

#[test]
fn status_reports_every_kind() {
    let r = Repo::new();
    r.commit_file("mod.txt", "a\n", "init");
    r.commit_file("del.txt", "x\n", "second");
    r.commit_file("old name.txt", "same content here\n", "third");

    r.write("mod.txt", "b\n");
    std::fs::remove_file(r.path().join("del.txt")).unwrap();
    r.write("staged.txt", "s\n");
    r.git(&["add", "staged.txt"]);
    r.git(&["mv", "old name.txt", "new name.txt"]);
    r.write("dir with space/ünïcode é.txt", "u\n");

    let st = status(r.path()).unwrap();
    let m = find(&st.files, "mod.txt");
    assert_eq!(
        (m.index, m.worktree, m.kind),
        ('.', 'M', EntryKind::Changed)
    );
    let d = find(&st.files, "del.txt");
    assert_eq!((d.index, d.worktree), ('.', 'D'));
    let s = find(&st.files, "staged.txt");
    assert_eq!((s.index, s.worktree), ('A', '.'));
    let n = find(&st.files, "new name.txt");
    assert_eq!((n.index, n.kind), ('R', EntryKind::Renamed));
    assert_eq!(n.orig_path.as_deref(), Some("old name.txt"));
    let u = find(&st.files, "dir with space/ünïcode é.txt");
    assert_eq!(u.kind, EntryKind::Untracked);
    assert_eq!(st.files.len(), 5);
}

#[cfg(unix)]
#[test]
fn status_handles_newline_in_filename() {
    let r = Repo::new();
    r.write("line\nbreak.txt", "x");
    let st = status(r.path()).unwrap();
    assert_eq!(st.files[0].path, "line\nbreak.txt");
}

#[test]
fn status_reports_conflicts() {
    let r = Repo::new();
    r.commit_file("f.txt", "base\n", "base");
    r.git(&["checkout", "-q", "-b", "other"]);
    r.commit_file("f.txt", "theirs\n", "theirs");
    r.git(&["checkout", "-q", "main"]);
    r.commit_file("f.txt", "ours\n", "ours");
    let _ = std::process::Command::new("git")
        .current_dir(r.path())
        .args(["merge", "-q", "other"])
        .output();
    let st = status(r.path()).unwrap();
    let f = find(&st.files, "f.txt");
    assert_eq!(
        (f.index, f.worktree, f.kind),
        ('U', 'U', EntryKind::Unmerged)
    );
}

#[test]
fn status_detached_and_ahead_behind() {
    let up = Repo::new();
    up.commit_file("a", "1\n", "one");
    up.commit_file("a", "2\n", "two");
    let clone = tempfile::TempDir::new().unwrap();
    let dst = clone.path().join("c");
    up.git(&[
        "clone",
        "-q",
        up.path().to_str().unwrap(),
        dst.to_str().unwrap(),
    ]);
    let cpath = dst.as_path();
    let run = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .current_dir(cpath)
            .args(args)
            .status()
            .unwrap();
        assert!(ok.success());
    };
    run(&["config", "user.name", "T"]);
    run(&["config", "user.email", "t@e.x"]);
    run(&["config", "commit.gpgsign", "false"]);
    run(&["reset", "-q", "--hard", "HEAD~1"]);
    std::fs::write(cpath.join("b"), "x").unwrap();
    run(&["add", "b"]);
    run(&["commit", "-q", "-m", "local"]);

    let st = status(cpath).unwrap();
    assert_eq!(st.branch.upstream.as_deref(), Some("origin/main"));
    assert_eq!((st.branch.ahead, st.branch.behind), (1, 1));

    run(&["checkout", "-q", "--detach"]);
    let st = status(cpath).unwrap();
    assert_eq!(st.branch.head, None);
    assert!(st.branch.oid.is_some());
}

// ---- diff ----

#[test]
fn unstaged_diff_with_line_numbers() {
    let r = Repo::new();
    r.commit_file("f.txt", "one\ntwo\nthree\n", "init");
    r.write("f.txt", "one\nTWO\nthree\nfour\n");
    let d = diff_file(r.path(), "f.txt", None, DiffSide::Unstaged).unwrap();
    assert!(!d.binary);
    let lines: Vec<_> = d.hunks[0]
        .lines
        .iter()
        .map(|l| (l.kind, l.old_line, l.new_line, l.text.as_str()))
        .collect();
    assert_eq!(
        lines,
        vec![
            (LineKind::Context, Some(1), Some(1), "one"),
            (LineKind::Del, Some(2), None, "two"),
            (LineKind::Add, None, Some(2), "TWO"),
            (LineKind::Context, Some(3), Some(3), "three"),
            (LineKind::Add, None, Some(4), "four"),
        ]
    );
}

#[test]
fn staged_untracked_binary_and_no_newline() {
    let r = Repo::new();
    r.commit_file("f.txt", "a\n", "init");
    r.write("f.txt", "a\nb");
    r.git(&["add", "f.txt"]);
    let d = diff_file(r.path(), "f.txt", None, DiffSide::Staged).unwrap();
    let last = d.hunks[0].lines.last().unwrap();
    assert_eq!(
        (last.kind, last.text.as_str(), last.no_newline),
        (LineKind::Add, "b", true)
    );
    assert!(diff_file(r.path(), "f.txt", None, DiffSide::Unstaged)
        .unwrap()
        .hunks
        .is_empty());

    r.write("new file.txt", "x\ny\n");
    let d = diff_file(r.path(), "new file.txt", None, DiffSide::Untracked).unwrap();
    assert_eq!(d.hunks[0].lines.len(), 2);
    assert!(d.hunks[0].lines.iter().all(|l| l.kind == LineKind::Add));

    r.write("img.bin", [0u8, 159, 146, 150, 0, 1]);
    let d = diff_file(r.path(), "img.bin", None, DiffSide::Untracked).unwrap();
    assert!(d.binary && d.hunks.is_empty());
}

#[test]
fn staged_rename_diff_uses_both_paths() {
    let r = Repo::new();
    r.commit_file("a.txt", "1\n2\n3\n4\n5\n", "init");
    r.git(&["mv", "a.txt", "b.txt"]);
    let d = diff_file(r.path(), "b.txt", Some("a.txt"), DiffSide::Staged).unwrap();
    assert!(
        d.hunks.is_empty(),
        "pure rename should have no hunks: {d:?}"
    );
}

#[test]
fn diff_rejects_escaping_paths() {
    let r = Repo::new();
    for p in ["../secret", "/etc/passwd"] {
        assert!(matches!(
            diff_file(r.path(), p, None, DiffSide::Untracked),
            Err(GitError::InvalidInput(_))
        ));
    }
}

// ---- stage / unstage / commit ----

#[test]
fn stage_unstage_round_trip() {
    let r = Repo::new();
    r.write("first.txt", "x\n");
    let paths = vec!["first.txt".to_string()];
    index::stage(r.path(), &paths).unwrap();
    assert_eq!(
        find(&status(r.path()).unwrap().files, "first.txt").index,
        'A'
    );
    // Unstage before any commit exists.
    index::unstage(r.path(), &paths).unwrap();
    assert_eq!(
        find(&status(r.path()).unwrap().files, "first.txt").kind,
        EntryKind::Untracked
    );

    index::stage(r.path(), &paths).unwrap();
    commit::commit(r.path(), "first", false).unwrap();
    std::fs::remove_file(r.path().join("first.txt")).unwrap();
    index::stage(r.path(), &paths).unwrap();
    assert_eq!(
        find(&status(r.path()).unwrap().files, "first.txt").index,
        'D'
    );
    index::unstage(r.path(), &paths).unwrap();
    let st = status(r.path()).unwrap();
    let f = find(&st.files, "first.txt");
    assert_eq!((f.index, f.worktree), ('.', 'D'));
}

#[test]
fn stage_rejects_option_like_and_escaping_paths() {
    let r = Repo::new();
    assert!(index::stage(r.path(), &["../x".into()]).is_err());
    // A file literally named like an option is staged as a file, thanks to `--`.
    r.write("--force", "x");
    index::stage(r.path(), &["--force".into()]).unwrap();
    assert_eq!(find(&status(r.path()).unwrap().files, "--force").index, 'A');
}

#[test]
fn commit_and_amend() {
    let r = Repo::new();
    r.write("a", "1");
    r.git(&["add", "a"]);
    commit::commit(
        r.path(),
        "first line\n\nbody with \"quotes\" and $HOME",
        false,
    )
    .unwrap();
    assert_eq!(
        commit::head_message(r.path()).unwrap(),
        "first line\n\nbody with \"quotes\" and $HOME"
    );
    commit::commit(r.path(), "reworded", true).unwrap();
    assert_eq!(commit::head_message(r.path()).unwrap(), "reworded");
    assert_eq!(r.git(&["rev-list", "--count", "HEAD"]).trim(), "1");

    assert!(matches!(
        commit::commit(r.path(), "  \n", false),
        Err(GitError::InvalidInput(_))
    ));
    assert!(matches!(
        commit::commit(r.path(), "nothing staged", false),
        Err(GitError::Failed { .. })
    ));
}

#[test]
fn lfs_track_and_list_when_installed() {
    use gitsauro_lib::git::lfs;
    let r = Repo::new();
    r.commit_file("a", "1", "init");
    let st = lfs::status(r.path()).unwrap();
    if !st.installed {
        eprintln!("git-lfs not installed; skipping");
        return;
    }
    r.git(&["lfs", "install", "--local"]);
    lfs::track(r.path(), "*.bin").unwrap();
    std::fs::write(r.path().join("x.bin"), [0u8, 1, 2]).unwrap();
    r.git(&["add", ".gitattributes", "x.bin"]);
    r.git(&["commit", "-qm", "lfs"]);
    let st = lfs::status(r.path()).unwrap();
    assert_eq!(st.patterns, vec!["*.bin"]);
    assert_eq!(st.files.len(), 1);
    assert!(st.files[0].downloaded);
    assert!(lfs::track(r.path(), "--x").is_err());
}
