//! Integration tests for stash, tags, cherry-pick, revert, reset and rebase.

mod common;

use common::Repo;
use gitsauro_lib::git::commit::{self, Outcome, ResetMode};
use gitsauro_lib::git::rebase::{self, Step, TodoAction};
use gitsauro_lib::git::stash::{self, StashAction};
use gitsauro_lib::git::{log, status, tag, GitError};

fn rev(r: &Repo, spec: &str) -> String {
    r.git(&["rev-parse", spec]).trim().to_string()
}

fn subjects(r: &Repo) -> Vec<String> {
    r.git(&["log", "--format=%s"])
        .lines()
        .map(str::to_string)
        .collect()
}

/// main: c0 ← c1 ← c2 ← c3, each adding its own file.
fn linear() -> Repo {
    let r = Repo::new();
    for i in 0..4 {
        r.commit_file(&format!("f{i}"), &format!("{i}\n"), &format!("c{i}"));
    }
    r
}

#[test]
fn stash_push_list_apply_pop_drop() {
    let r = Repo::new();
    r.commit_file("a", "1\n", "init");
    r.write("a", "2\n");
    r.write("b", "new\n");
    r.write("c", "new\n");
    r.git(&["add", "c"]);
    stash::push(r.path(), "only a", false, &["a".into()]).unwrap();
    assert_eq!(std::fs::read_to_string(r.path().join("a")).unwrap(), "1\n");
    assert!(r.path().join("b").exists(), "untracked file left alone");

    stash::push(r.path(), "", true, &[]).unwrap();
    assert!(!r.path().join("b").exists(), "untracked stashed");
    let list = stash::list(r.path()).unwrap();
    assert_eq!(list.len(), 2);
    assert!(list[1].message.ends_with("only a"), "{:?}", list[1]);

    // Stale index/hash pairs are refused.
    assert!(stash::act(r.path(), 0, &list[1].hash, StashAction::Drop).is_err());
    stash::act(r.path(), 0, &list[0].hash, StashAction::Pop).unwrap();
    assert!(r.path().join("b").exists());
    let list = stash::list(r.path()).unwrap();
    stash::act(r.path(), 0, &list[0].hash, StashAction::Apply).unwrap();
    assert_eq!(
        stash::list(r.path()).unwrap().len(),
        1,
        "apply keeps the stash"
    );
    stash::act(r.path(), 0, &list[0].hash, StashAction::Drop).unwrap();
    assert!(stash::list(r.path()).unwrap().is_empty());
}

#[test]
fn tags_lightweight_annotated_delete() {
    let r = linear();
    let c1 = rev(&r, "HEAD~2");
    tag::create(r.path(), "v1", &c1, "").unwrap();
    tag::create(r.path(), "v2", &rev(&r, "HEAD"), "Release 2\n\nNotes").unwrap();
    assert_eq!(r.git(&["cat-file", "-t", "v1"]).trim(), "commit");
    assert_eq!(r.git(&["cat-file", "-t", "v2"]).trim(), "tag");
    let refs = log::refs(r.path()).unwrap();
    assert_eq!(
        refs.refs.iter().find(|x| x.name == "v1").unwrap().target,
        c1
    );
    for bad in ["-x", "a..b", "with space", ""] {
        assert!(
            matches!(
                tag::create(r.path(), bad, &c1, ""),
                Err(GitError::InvalidInput(_))
            ),
            "{bad}"
        );
    }
    tag::delete(r.path(), "v1").unwrap();
    assert!(!r.git(&["tag"]).contains("v1"));
}

#[test]
fn cherry_pick_multiple_and_revert() {
    let r = linear();
    r.git(&["checkout", "-q", "-b", "other", "HEAD~3"]);
    let picks = vec![rev(&r, "main~1"), rev(&r, "main")];
    assert_eq!(
        commit::cherry_pick(r.path(), &picks).unwrap(),
        Outcome::Done
    );
    assert_eq!(subjects(&r)[..2], ["c3".to_string(), "c2".to_string()]);

    assert_eq!(
        commit::revert(r.path(), &[rev(&r, "HEAD")]).unwrap(),
        Outcome::Done
    );
    assert!(!r.path().join("f3").exists());
    assert!(subjects(&r)[0].starts_with("Revert \"c3\""));
    assert!(commit::cherry_pick(r.path(), &["HEAD".into()]).is_err());
}

#[test]
fn cherry_pick_conflict_reports_operation() {
    let r = Repo::new();
    r.commit_file("f", "base\n", "base");
    r.git(&["checkout", "-q", "-b", "other"]);
    r.commit_file("f", "theirs\n", "theirs");
    r.git(&["checkout", "-q", "main"]);
    r.commit_file("f", "ours\n", "ours");
    assert_eq!(
        commit::cherry_pick(r.path(), &[rev(&r, "other")]).unwrap(),
        Outcome::Conflicts
    );
    assert!(status::status(r.path()).unwrap().operation.is_some());
}

#[test]
fn cherry_pick_single_merge_uses_first_parent() {
    let r = Repo::new();
    r.commit_file("a", "1\n", "init");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.commit_file("feat", "x\n", "feat work");
    r.git(&["checkout", "-q", "main"]);
    r.git(&["merge", "-q", "--no-ff", "-m", "merge feat", "feat"]);
    let merge = rev(&r, "HEAD");
    r.git(&["checkout", "-q", "-b", "elsewhere", "HEAD~1"]);
    assert_eq!(
        commit::cherry_pick(r.path(), std::slice::from_ref(&merge)).unwrap(),
        Outcome::Done
    );
    assert!(r.path().join("feat").exists());
    assert!(commit::cherry_pick(r.path(), &[merge, rev(&r, "feat")]).is_err());
}

#[test]
fn reset_modes() {
    let r = linear();
    let target = rev(&r, "HEAD~1");
    commit::reset(r.path(), &target, ResetMode::Soft).unwrap();
    assert_eq!(status::status(r.path()).unwrap().files[0].index, 'A');
    commit::reset(r.path(), &target, ResetMode::Mixed).unwrap();
    assert_eq!(status::status(r.path()).unwrap().files[0].index, '?');
    r.git(&["add", "-A"]);
    commit::reset(r.path(), &target, ResetMode::Hard).unwrap();
    assert!(status::status(r.path()).unwrap().files.is_empty());
    assert_eq!(rev(&r, "HEAD"), target);
}

#[test]
fn rebase_onto_branch() {
    let r = linear();
    r.git(&["checkout", "-q", "-b", "topic", "HEAD~2"]);
    r.commit_file("t", "t\n", "topic work");
    assert_eq!(
        rebase::rebase_onto(r.path(), "main").unwrap(),
        Outcome::Done
    );
    assert_eq!(
        subjects(&r)[..2],
        ["topic work".to_string(), "c3".to_string()]
    );
}

fn step(action: TodoAction, hash: &str, message: Option<&str>) -> Step {
    Step {
        action,
        hash: hash.to_string(),
        message: message.map(str::to_string),
    }
}

#[test]
fn interactive_rebase_reorders_rewords_squashes_drops() {
    let r = linear();
    let base = rev(&r, "HEAD~3");
    let todo = rebase::todo(r.path(), &base).unwrap();
    let names: Vec<_> = todo.iter().map(|t| t.subject.as_str()).collect();
    assert_eq!(names, ["c1", "c2", "c3"]);
    let (c1, c2, c3) = (&todo[0].hash, &todo[1].hash, &todo[2].hash);

    let steps = vec![
        step(
            TodoAction::Reword,
            c3,
            Some("c3 renamed \"with quotes\" and 'apostrophes'"),
        ),
        step(TodoAction::Pick, c1, None),
        step(TodoAction::Fixup, c2, None),
    ];
    assert_eq!(
        rebase::interactive(r.path(), &base, &steps).unwrap(),
        Outcome::Done
    );
    assert_eq!(
        subjects(&r),
        ["c1", "c3 renamed \"with quotes\" and 'apostrophes'", "c0"]
    );
    assert!(r.path().join("f2").exists(), "fixup keeps the changes");

    let base = rev(&r, "HEAD~2");
    let todo = rebase::todo(r.path(), &base).unwrap();
    let steps = vec![
        step(TodoAction::Drop, &todo[0].hash, None),
        step(TodoAction::Pick, &todo[1].hash, None),
    ];
    rebase::interactive(r.path(), &base, &steps).unwrap();
    assert_eq!(subjects(&r), ["c1", "c0"]);
    assert!(!r.path().join("f3").exists());
}

#[test]
fn interactive_rebase_edit_stops() {
    let r = linear();
    let base = rev(&r, "HEAD~2");
    let todo = rebase::todo(r.path(), &base).unwrap();
    let steps = vec![
        step(TodoAction::Edit, &todo[0].hash, None),
        step(TodoAction::Pick, &todo[1].hash, None),
    ];
    assert_eq!(
        rebase::interactive(r.path(), &base, &steps).unwrap(),
        Outcome::Stopped
    );
    gitsauro_lib::git::merge::control(r.path(), gitsauro_lib::git::merge::OpAction::Continue)
        .unwrap();
    assert_eq!(status::status(r.path()).unwrap().operation, None);
    assert_eq!(subjects(&r).len(), 4);
}

#[test]
fn interactive_rebase_validation() {
    let r = linear();
    let base = rev(&r, "HEAD~2");
    let todo = rebase::todo(r.path(), &base).unwrap();
    let missing = vec![step(TodoAction::Pick, &todo[0].hash, None)];
    assert!(matches!(
        rebase::interactive(r.path(), &base, &missing),
        Err(GitError::InvalidInput(_))
    ));
    let foreign = vec![
        step(TodoAction::Pick, &todo[0].hash, None),
        step(TodoAction::Pick, &base, None),
    ];
    assert!(rebase::interactive(r.path(), &base, &foreign).is_err());
    let squash_first = vec![
        step(TodoAction::Squash, &todo[0].hash, None),
        step(TodoAction::Pick, &todo[1].hash, None),
    ];
    assert!(rebase::interactive(r.path(), &base, &squash_first).is_err());
    let empty_reword = vec![
        step(TodoAction::Reword, &todo[0].hash, Some(" ")),
        step(TodoAction::Pick, &todo[1].hash, None),
    ];
    assert!(rebase::interactive(r.path(), &base, &empty_reword).is_err());
    assert_eq!(subjects(&r).len(), 4, "nothing rewritten");
}

#[test]
fn stash_pop_with_conflicts_keeps_the_stash() {
    let r = Repo::new();
    r.commit_file("f", "a\n", "init");
    r.write("f", "b\n");
    stash::push(r.path(), "", false, &[]).unwrap();
    r.commit_file("f", "c\n", "other");
    let list = stash::list(r.path()).unwrap();
    let e = stash::act(r.path(), 0, &list[0].hash, StashAction::Pop).unwrap_err();
    assert!(matches!(e, GitError::StashConflicts), "{e:?}");
    assert_eq!(stash::list(r.path()).unwrap().len(), 1);
}
