mod common;
use common::Repo;
use gitsauro_lib::git::conflict::{self, Resolution};

/// main and feat both change line 2 of f.txt; feat also deletes g.txt, which main edits.
fn conflicted() -> Repo {
    let r = Repo::new();
    r.write("g.txt", "g\n");
    r.git(&["add", "g.txt"]);
    r.commit_file("f.txt", "1\nbase\n3\n", "base");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.git(&["rm", "-q", "g.txt"]);
    r.commit_file("f.txt", "1\ntheirs\n3\n", "theirs");
    r.git(&["checkout", "-q", "main"]);
    r.write("g.txt", "g2\n");
    r.git(&["add", "g.txt"]);
    r.commit_file("f.txt", "1\nours\n3\n", "ours");
    let out = std::process::Command::new("git")
        .current_dir(r.path())
        .args(["merge", "feat"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    r
}

#[test]
fn load_stages_and_resolve_with_text() {
    let r = conflicted();
    let c = conflict::load(r.path(), "f.txt").unwrap();
    assert_eq!(c.base.as_deref(), Some("1\nbase\n3\n"));
    assert_eq!(c.ours.as_deref(), Some("1\nours\n3\n"));
    assert_eq!(c.theirs.as_deref(), Some("1\ntheirs\n3\n"));
    assert!(c.merged.unwrap().contains("<<<<<<<"));
    conflict::resolve(
        r.path(),
        "f.txt",
        Resolution::Text {
            content: "1\nboth\n3\n".into(),
        },
    )
    .unwrap();
    assert!(conflict::load(r.path(), "f.txt").is_err());
    assert_eq!(
        std::fs::read_to_string(r.path().join("f.txt")).unwrap(),
        "1\nboth\n3\n"
    );
}

#[test]
fn modify_delete_conflict() {
    let r = conflicted();
    let c = conflict::load(r.path(), "g.txt").unwrap();
    assert_eq!(
        (c.ours.as_deref(), c.theirs.as_deref()),
        (Some("g2\n"), None)
    );
    // Taking "theirs" (a deletion) removes the file.
    conflict::resolve(r.path(), "g.txt", Resolution::Theirs).unwrap();
    assert!(!r.path().join("g.txt").exists());
    conflict::resolve(r.path(), "f.txt", Resolution::Ours).unwrap();
    assert_eq!(r.git(&["diff", "--name-only", "--diff-filter=U"]), "");
    assert!(conflict::resolve(r.path(), "f.txt", Resolution::Ours).is_err());
}
