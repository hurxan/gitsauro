//! Parser tests on real git output saved by `fixtures/make_fixtures.sh`.

use gitsauro_lib::git::diff::{self, LineKind};
use gitsauro_lib::git::status::{self, EntryKind};

#[test]
fn status_fixture() {
    let st = status::parse(include_bytes!("fixtures/status_mixed.bin")).unwrap();
    assert_eq!(st.branch.head.as_deref(), Some("main"));
    assert_eq!(
        st.branch.oid.as_deref(),
        Some("12d50418291f8ef05757ded8e154200cd94004ac")
    );
    assert_eq!(st.branch.upstream, None);

    let got: Vec<_> = st
        .files
        .iter()
        .map(|f| {
            (
                f.path.as_str(),
                f.orig_path.as_deref(),
                f.index,
                f.worktree,
                f.kind,
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("del.txt", None, '.', 'D', EntryKind::Changed),
            ("mod.txt", None, '.', 'M', EntryKind::Changed),
            (
                "new name.txt",
                Some("old name.txt"),
                'R',
                '.',
                EntryKind::Renamed
            ),
            ("staged.txt", None, 'A', '.', EntryKind::Changed),
            ("conflict.txt", None, 'U', 'U', EntryKind::Unmerged),
            (
                "dir with space/ünïcode é.txt",
                None,
                '?',
                '?',
                EntryKind::Untracked
            ),
            ("line\nbreak.txt", None, '?', '?', EntryKind::Untracked),
        ]
    );
}

#[test]
fn status_rejects_garbage() {
    assert!(status::parse(b"1 M short\0").is_err());
    assert!(status::parse(b"x what\0").is_err());
    // A rename record without its source path.
    assert!(status::parse(b"2 R. N... 1 1 1 a b R100 new\0").is_err());
}

#[test]
fn diff_fixture_two_hunks_no_newline() {
    let d = diff::parse(include_bytes!("fixtures/diff_two_hunks.diff")).unwrap();
    assert!(!d.binary);
    assert_eq!(d.hunks.len(), 2);
    assert_eq!((d.hunks[1].old_start, d.hunks[1].old_lines), (10, 1));
    assert_eq!(d.hunks[1].header, "@@ -10 +10,2 @@ nine");
    let last = d.hunks[1].lines.last().unwrap();
    assert_eq!(
        (
            last.kind,
            last.new_line,
            last.text.as_str(),
            last.no_newline
        ),
        (LineKind::Add, Some(11), "eleven", true)
    );
    assert!(!d.hunks[1].lines[0].no_newline);
}

#[test]
fn diff_fixture_binary() {
    let d = diff::parse(include_bytes!("fixtures/diff_binary.diff")).unwrap();
    assert!(d.binary && d.hunks.is_empty());
}
