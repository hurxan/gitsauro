//! Integration tests for partial staging, discarding, init and clone.

mod common;

use std::sync::atomic::AtomicBool;

use common::Repo;
use gitsauro_lib::git::diff::{diff_file, DiffSide, LineKind};
use gitsauro_lib::git::index::{self, PatchAction};
use gitsauro_lib::git::{repo, GitError};

const TEN: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n20\n";

fn staged(r: &Repo, path: &str) -> String {
    r.git(&["show", &format!(":{path}")])
}

fn header(r: &Repo, path: &str, side: DiffSide, hunk: usize) -> String {
    diff_file(r.path(), path, None, side).unwrap().hunks[hunk]
        .header
        .clone()
}

/// A file with two separate hunks: line 2 changed, line 19 changed.
fn two_hunks() -> Repo {
    let r = Repo::new();
    r.commit_file("f.txt", TEN, "init");
    r.write(
        "f.txt",
        TEN.replace("2\n3", "two\n3").replace("19\n", "nineteen\n"),
    );
    r
}

#[test]
fn stage_and_unstage_one_hunk() {
    let r = two_hunks();
    let h = header(&r, "f.txt", DiffSide::Unstaged, 1);
    index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 1, &h, None).unwrap();
    let idx = staged(&r, "f.txt");
    assert!(idx.contains("nineteen") && !idx.contains("two"), "{idx}");

    let h = header(&r, "f.txt", DiffSide::Staged, 0);
    index::apply_selection(r.path(), "f.txt", PatchAction::Unstage, 0, &h, None).unwrap();
    assert_eq!(staged(&r, "f.txt"), TEN);
    // Working tree untouched throughout.
    assert!(std::fs::read_to_string(r.path().join("f.txt"))
        .unwrap()
        .contains("two"));
}

#[test]
fn stage_single_lines() {
    let r = Repo::new();
    r.commit_file("f.txt", "a\nb\nc\n", "init");
    r.write("f.txt", "a\nB\nc\nd\n");
    let d = diff_file(r.path(), "f.txt", None, DiffSide::Unstaged).unwrap();
    let lines = &d.hunks[0].lines;
    let add_d = lines
        .iter()
        .position(|l| l.kind == LineKind::Add && l.text == "d")
        .unwrap();
    // Stage only the addition of "d", not the b→B change.
    index::apply_selection(
        r.path(),
        "f.txt",
        PatchAction::Stage,
        0,
        &d.hunks[0].header,
        Some(&[add_d]),
    )
    .unwrap();
    assert_eq!(staged(&r, "f.txt"), "a\nb\nc\nd\n");

    // Now stage just the deletion of "b" (without adding "B").
    let d = diff_file(r.path(), "f.txt", None, DiffSide::Unstaged).unwrap();
    let del_b = d.hunks[0]
        .lines
        .iter()
        .position(|l| l.kind == LineKind::Del)
        .unwrap();
    index::apply_selection(
        r.path(),
        "f.txt",
        PatchAction::Stage,
        0,
        &d.hunks[0].header,
        Some(&[del_b]),
    )
    .unwrap();
    assert_eq!(staged(&r, "f.txt"), "a\nc\nd\n");
}

#[test]
fn unstage_single_line() {
    let r = Repo::new();
    r.commit_file("f.txt", "a\nb\n", "init");
    r.write("f.txt", "a\nb\nc\nd\n");
    r.git(&["add", "f.txt"]);
    let d = diff_file(r.path(), "f.txt", None, DiffSide::Staged).unwrap();
    let c = d.hunks[0].lines.iter().position(|l| l.text == "c").unwrap();
    index::apply_selection(
        r.path(),
        "f.txt",
        PatchAction::Unstage,
        0,
        &d.hunks[0].header,
        Some(&[c]),
    )
    .unwrap();
    assert_eq!(staged(&r, "f.txt"), "a\nb\nd\n");
}

#[test]
fn discard_hunk_keeps_the_other() {
    let r = two_hunks();
    let h = header(&r, "f.txt", DiffSide::Unstaged, 0);
    index::apply_selection(r.path(), "f.txt", PatchAction::Discard, 0, &h, None).unwrap();
    let wt = std::fs::read_to_string(r.path().join("f.txt")).unwrap();
    assert!(!wt.contains("two") && wt.contains("nineteen"), "{wt}");
}

#[test]
fn repeated_context_applies_at_the_right_place() {
    let r = Repo::new();
    let body = "x\nx\nx\nx\nx\nx\nx\nx\nx\nx\nx\nx\n";
    r.commit_file("f.txt", body, "init");
    // Change line 10 only; its context looks exactly like line 3's.
    let mut lines: Vec<&str> = body.lines().collect();
    lines[9] = "CHANGED";
    r.write("f.txt", lines.join("\n") + "\n");
    let h = header(&r, "f.txt", DiffSide::Unstaged, 0);
    index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 0, &h, None).unwrap();
    let idx = staged(&r, "f.txt");
    assert_eq!(idx.lines().position(|l| l == "CHANGED"), Some(9), "{idx}");
}

#[test]
fn awkward_names_and_missing_newline() {
    let r = Repo::new();
    // A quote forces C-quoting in the patch header; Windows forbids it in file names.
    let name = if cfg!(unix) {
        "dir with space/quo\"te é.txt"
    } else {
        "dir with space/quote é.txt"
    };
    r.commit_file(name, "a\nb", "init");
    r.write(name, "a\nB");
    let h = header(&r, name, DiffSide::Unstaged, 0);
    index::apply_selection(r.path(), name, PatchAction::Stage, 0, &h, None).unwrap();
    assert_eq!(staged(&r, name), "a\nB");
}

#[test]
fn stale_or_bad_selection_is_refused() {
    let r = two_hunks();
    let err = index::apply_selection(
        r.path(),
        "f.txt",
        PatchAction::Stage,
        0,
        "@@ -1 +1 @@ old",
        None,
    );
    assert!(matches!(err, Err(GitError::InvalidInput(_))));
    let h = header(&r, "f.txt", DiffSide::Unstaged, 0);
    assert!(
        index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 0, &h, Some(&[999])).is_err()
    );
    // Only context lines selected → nothing to do.
    assert!(
        index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 0, &h, Some(&[0])).is_err()
    );
    assert!(index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 5, &h, None).is_err());
    assert!(index::apply_selection(r.path(), "../x", PatchAction::Stage, 0, &h, None).is_err());
}

#[test]
fn discard_files_and_delete_untracked() {
    let r = Repo::new();
    r.commit_file("t.txt", "orig\n", "init");
    r.write("t.txt", "changed\n");
    r.write("new.txt", "new\n");
    index::discard(r.path(), &["t.txt".into()]).unwrap();
    assert_eq!(
        std::fs::read_to_string(r.path().join("t.txt")).unwrap(),
        "orig\n"
    );
    // clean never touches tracked files.
    index::delete_untracked(r.path(), &["t.txt".into()]).unwrap();
    assert!(r.path().join("t.txt").exists());
    index::delete_untracked(r.path(), &["new.txt".into()]).unwrap();
    assert!(!r.path().join("new.txt").exists());
}

#[test]
fn init_and_clone() {
    let base = tempfile::TempDir::new().unwrap();
    let p = repo::init(base.path().join("fresh").to_str().unwrap()).unwrap();
    assert!(p.join(".git").is_dir());
    assert!(repo::init("relative/path").is_err());

    let src = Repo::new();
    src.commit_file("a", "1", "init");
    let parent = base.path().to_str().unwrap();
    let url = src.path().to_str().unwrap();
    let no = AtomicBool::new(false);
    let mut lines = 0;
    let dest = repo::clone(url, parent, "copy", &no, |_| lines += 1).unwrap();
    assert!(dest.join("a").exists());

    for (u, n) in [
        (url, "copy"),
        (url, "../evil"),
        (url, "-x"),
        ("--upload-pack=x", "ok"),
        (url, ".hidden"),
    ] {
        assert!(
            matches!(
                repo::clone(u, parent, n, &no, |_| {}),
                Err(GitError::InvalidInput(_))
            ),
            "{u} {n}"
        );
    }
}

#[test]
fn partial_staging_refuses_what_it_cannot_rebuild() {
    // A last line without newline can't be glued to the next one.
    let r = Repo::new();
    r.commit_file("f.txt", "x", "init");
    r.write("f.txt", "x\ny\n");
    let h = diff_file(r.path(), "f.txt", None, DiffSide::Unstaged)
        .unwrap()
        .hunks[0]
        .header
        .clone();
    let e = index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 0, &h, Some(&[2]));
    assert!(matches!(e, Err(GitError::InvalidInput(_))), "{e:?}");
    assert_eq!(staged(&r, "f.txt"), "x");

    // Non-UTF-8 bytes would be rewritten as U+FFFD.
    let r = Repo::new();
    r.commit_file("g.txt", "a\nb\n", "init");
    std::fs::write(r.path().join("g.txt"), b"a\ncaf\xe9\nb\n").unwrap();
    let h = diff_file(r.path(), "g.txt", None, DiffSide::Unstaged)
        .unwrap()
        .hunks[0]
        .header
        .clone();
    let e = index::apply_selection(r.path(), "g.txt", PatchAction::Stage, 0, &h, Some(&[1]));
    assert!(matches!(e, Err(GitError::InvalidInput(_))), "{e:?}");
    assert_eq!(staged(&r, "g.txt"), "a\nb\n");
}

/// `color.diff=always` outranks `color.ui=false`: escape codes would hide every hunk.
#[test]
fn user_color_config_does_not_break_parsing() {
    let r = Repo::new();
    r.commit_file("a.txt", "1\n2\n3\n", "one");
    for key in [
        "color.diff",
        "color.status",
        "color.branch",
        "color.decorate",
    ] {
        r.git(&["config", key, "always"]);
    }
    r.write("a.txt", "1\nX\n3\n");
    let d = diff_file(r.path(), "a.txt", None, DiffSide::Unstaged).unwrap();
    assert_eq!(d.hunks.len(), 1, "{d:?}");
    let h = d.hunks[0].header.clone();
    index::apply_selection(r.path(), "a.txt", PatchAction::Stage, 0, &h, None).unwrap();
    assert_eq!(staged(&r, "a.txt"), "1\nX\n3\n");
}

fn pick(r: &Repo, side: DiffSide, texts: &[&str]) -> (String, Vec<usize>) {
    let d = diff_file(r.path(), "f.txt", None, side).unwrap();
    let h = &d.hunks[0];
    let idx = h
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind != LineKind::Context && texts.contains(&l.text.as_str()))
        .map(|(i, _)| i)
        .collect();
    (h.header.clone(), idx)
}

/// Replacing one line of a changed block keeps it in place: an unselected deletion
/// stays after the selected addition, not before it.
#[test]
fn partial_line_replacement_keeps_order() {
    let r = Repo::new();
    r.commit_file("f.txt", "a\nb\nc\n", "one");
    r.write("f.txt", "a\nB\nC\n");
    let (h, idx) = pick(&r, DiffSide::Unstaged, &["b", "B"]);
    index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 0, &h, Some(&idx)).unwrap();
    assert_eq!(staged(&r, "f.txt"), "a\nB\nc\n");
    r.git(&["reset", "-q"]);
    let (h, idx) = pick(&r, DiffSide::Unstaged, &["c", "C"]);
    index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 0, &h, Some(&idx)).unwrap();
    assert_eq!(staged(&r, "f.txt"), "a\nb\nC\n");

    // Backwards: unstage only c→C from a fully staged change.
    r.git(&["add", "f.txt"]);
    let (h, idx) = pick(&r, DiffSide::Staged, &["c", "C"]);
    index::apply_selection(r.path(), "f.txt", PatchAction::Unstage, 0, &h, Some(&idx)).unwrap();
    assert_eq!(staged(&r, "f.txt"), "a\nB\nc\n");
}

/// Same, when the old last line has no final newline.
#[test]
fn partial_replacement_before_unterminated_line() {
    let r = Repo::new();
    r.commit_file("f.txt", "a\r\nb\r\nc", "one");
    r.write("f.txt", "a\r\nB\r\nc\r\nd");
    let (h, idx) = pick(&r, DiffSide::Unstaged, &["b\r", "B\r"]);
    index::apply_selection(r.path(), "f.txt", PatchAction::Stage, 0, &h, Some(&idx)).unwrap();
    assert_eq!(staged(&r, "f.txt"), "a\r\nB\r\nc");
}
