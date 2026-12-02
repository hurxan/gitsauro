mod common;
use common::Repo;
use gitsauro_lib::git::blob::{self, Source};
use gitsauro_lib::git::log::{LogFilter, LogWalk};
use gitsauro_lib::git::reflog::{self, Undo};

#[test]
fn undo_commit_keeps_changes_staged() {
    let r = Repo::new();
    r.commit_file("a", "1", "one");
    r.commit_file("a", "2", "two");
    let u = reflog::last_action(r.path()).unwrap().unwrap();
    assert!(
        matches!(&u, Undo::Reset { soft: true, description, .. } if description == "commit: two")
    );
    reflog::undo(r.path(), &u).unwrap();
    assert_eq!(r.git(&["log", "-1", "--format=%s"]).trim(), "one");
    assert_eq!(r.git(&["diff", "--cached", "--name-only"]).trim(), "a");
    // The same undo can't be applied twice.
    assert!(reflog::undo(r.path(), &u).is_err());
    let log = reflog::reflog(r.path(), 10).unwrap();
    assert_eq!(log[0].selector, "HEAD@{0}");
    assert!(log[0].subject.starts_with("reset:"));
    assert!(log[0].time > 1_600_000_000);
}

#[test]
fn undo_checkout_and_merge() {
    let r = Repo::new();
    r.commit_file("a", "1", "one");
    r.git(&["switch", "-q", "-c", "feat"]);
    r.commit_file("b", "1", "feat work");
    r.git(&["switch", "-q", "main"]);
    let u = reflog::last_action(r.path()).unwrap().unwrap();
    assert_eq!(
        u,
        Undo::Checkout {
            description: "checkout: moving from feat to main".into(),
            to: "feat".into()
        }
    );
    reflog::undo(r.path(), &u).unwrap();
    assert_eq!(r.git(&["branch", "--show-current"]).trim(), "feat");

    r.git(&["switch", "-q", "main"]);
    r.git(&["merge", "-q", "--no-ff", "-m", "merge feat", "feat"]);
    assert!(r.git(&["reflog", "-1", "main"]).contains("merge feat"));
    let u = reflog::last_action(r.path()).unwrap().unwrap();
    assert!(matches!(&u, Undo::Reset { soft: false, .. }));
    reflog::undo(r.path(), &u).unwrap();
    assert_eq!(r.git(&["log", "-1", "--format=%s"]).trim(), "one");
}

#[test]
fn identity_roundtrip() {
    let r = Repo::new();
    let id = reflog::identity(r.path()).unwrap();
    assert_eq!(id.name.as_deref(), Some("Test"));
    reflog::set_identity(r.path(), "Ada", "ada@example.com", false).unwrap();
    assert_eq!(
        reflog::identity(r.path()).unwrap().email.as_deref(),
        Some("ada@example.com")
    );
    assert!(reflog::set_identity(r.path(), "", "x", false).is_err());
}

#[test]
fn graph_filter_hides_and_solos() {
    let r = Repo::new();
    r.commit_file("a", "1", "base");
    r.git(&["switch", "-q", "-c", "side"]);
    r.commit_file("s", "1", "side work");
    r.git(&["switch", "-q", "main"]);
    r.commit_file("m", "1", "main work");
    let subjects = |f: LogFilter| -> Vec<String> {
        let mut w = LogWalk::with_filter(r.path(), f).unwrap();
        w.next_page(r.path(), 100)
            .unwrap()
            .commits
            .into_iter()
            .map(|c| c.subject)
            .collect()
    };
    assert_eq!(subjects(LogFilter::default()).len(), 3);
    let hidden = subjects(LogFilter {
        solo: vec![],
        hidden: vec!["refs/heads/side".into()],
    });
    assert_eq!(hidden, ["main work", "base"]);
    let solo = subjects(LogFilter {
        solo: vec!["refs/heads/side".into()],
        hidden: vec![],
    });
    assert_eq!(solo, ["side work", "base"]);
    assert!(LogWalk::with_filter(
        r.path(),
        LogFilter {
            solo: vec!["--all".into()],
            hidden: vec![]
        }
    )
    .is_err());
}

#[test]
fn blobs_from_every_source() {
    let r = Repo::new();
    r.commit_file("img.bin", "foo", "c");
    let head = r.git(&["rev-parse", "HEAD"]).trim().to_string();
    r.write("img.bin", "foobar");
    assert_eq!(
        blob::read(r.path(), "img.bin", Source::Commit { hash: head })
            .unwrap()
            .as_deref(),
        Some("Zm9v")
    );
    assert_eq!(
        blob::read(r.path(), "img.bin", Source::Index)
            .unwrap()
            .as_deref(),
        Some("Zm9v")
    );
    assert_eq!(
        blob::read(r.path(), "img.bin", Source::Worktree)
            .unwrap()
            .as_deref(),
        Some("Zm9vYmFy")
    );
    assert_eq!(
        blob::read(r.path(), "missing", Source::Worktree).unwrap(),
        None
    );
}

#[test]
fn undo_conflicted_merge_commit_restores_pre_merge_state() {
    let r = Repo::new();
    r.commit_file("a", "base\n", "base");
    r.git(&["switch", "-q", "-c", "feat"]);
    r.commit_file("a", "feat\n", "feat");
    r.git(&["switch", "-q", "main"]);
    r.commit_file("a", "main\n", "main");
    let _ = std::process::Command::new("git")
        .current_dir(r.path())
        .args(["merge", "feat"])
        .output();
    r.write("a", "both\n");
    r.git(&["add", "a"]);
    r.git(&["-c", "core.editor=true", "commit", "-q", "--no-edit"]);
    let u = reflog::last_action(r.path()).unwrap().unwrap();
    assert!(
        matches!(&u, Undo::Reset { soft: false, description, .. } if description.starts_with("commit (merge)"))
    );
    reflog::undo(r.path(), &u).unwrap();
    assert_eq!(r.git(&["log", "-1", "--format=%s"]).trim(), "main");
    assert_eq!(r.git(&["status", "--porcelain"]), "");
}

#[test]
fn undoing_an_undo_redoes_the_commit() {
    let r = Repo::new();
    r.commit_file("a", "1", "one");
    r.commit_file("a", "2", "two");
    let u = reflog::last_action(r.path()).unwrap().unwrap();
    reflog::undo(r.path(), &u).unwrap();
    let redo = reflog::last_action(r.path()).unwrap().unwrap();
    assert!(matches!(&redo, Undo::Reset { soft: true, .. }));
    reflog::undo(r.path(), &redo).unwrap();
    assert_eq!(r.git(&["log", "-1", "--format=%s"]).trim(), "two");
    assert_eq!(r.git(&["status", "--porcelain"]).trim(), "");
}
