//! Integration tests for history, refs, commit details and search.

mod common;

use common::Repo;
use gitsauro_lib::git::log::{self, LogWalk, RefKind, SearchField};
use gitsauro_lib::git::GitError;

/// main: init → b1 → merge(feature) ; feature: f1 (renames a file) ; tag v1 (annotated) on init.
fn sample() -> Repo {
    let r = Repo::new();
    r.commit_file("a.txt", "one\ntwo\nthree\nfour\n", "init");
    r.git(&["tag", "-a", "v1", "-m", "version 1"]);
    r.git(&["checkout", "-q", "-b", "feature"]);
    r.git(&["mv", "a.txt", "renamed.txt"]);
    r.git(&["commit", "-q", "-m", "rename on feature"]);
    r.git(&["checkout", "-q", "main"]);
    r.commit_file("b.txt", "b\n", "Add B file");
    r.git(&["merge", "-q", "--no-ff", "-m", "Merge feature", "feature"]);
    r
}

fn hash(r: &Repo, rev: &str) -> String {
    r.git(&["rev-parse", rev]).trim().to_string()
}

#[test]
fn empty_repository_has_empty_history() {
    let r = Repo::new();
    let page = LogWalk::default().next_page(r.path(), 10).unwrap();
    assert!(page.commits.is_empty() && page.done);
    let refs = log::refs(r.path()).unwrap();
    assert_eq!(
        (refs.head, refs.head_branch.as_deref()),
        (None, Some("main"))
    );
    assert!(log::search(r.path(), SearchField::Message, "x", 10)
        .unwrap()
        .is_empty());
}

#[test]
fn history_order_metadata_and_graph() {
    let r = sample();
    let page = LogWalk::default().next_page(r.path(), 100).unwrap();
    assert!(page.done);
    let subjects: Vec<_> = page.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects.len(), 4);
    assert_eq!(subjects[0], "Merge feature");
    assert_eq!(subjects[3], "init");
    let merge = &page.commits[0];
    assert_eq!(merge.parents.len(), 2);
    assert_eq!(merge.author, "Test");
    assert!(merge.time > 1_500_000_000);
    assert_eq!(merge.graph.out.len(), 2, "merge opens a second lane");
    assert!(page.commits[3].graph.out.is_empty(), "root commit");
}

#[test]
fn pages_continue_the_same_graph() {
    let r = sample();
    for i in 0..3 {
        r.commit_file("c.txt", &i.to_string(), &format!("more {i}"));
    }
    let whole = LogWalk::default().next_page(r.path(), 100).unwrap().commits;
    let mut walk = LogWalk::default();
    let mut paged = Vec::new();
    loop {
        let p = walk.next_page(r.path(), 2).unwrap();
        paged.extend(p.commits);
        if p.done {
            break;
        }
    }
    assert_eq!(paged, whole);
}

#[test]
fn refs_peel_tags_and_list_branches() {
    let r = sample();
    let refs = log::refs(r.path()).unwrap();
    assert_eq!(refs.head_branch.as_deref(), Some("main"));
    assert_eq!(refs.head, Some(hash(&r, "HEAD")));
    let tag = refs.refs.iter().find(|x| x.name == "v1").unwrap();
    assert_eq!(tag.kind, RefKind::Tag);
    assert_eq!(
        tag.target,
        hash(&r, "v1^{commit}"),
        "annotated tag points at the commit, not the tag object"
    );
    let names: Vec<_> = refs
        .refs
        .iter()
        .filter(|x| x.kind == RefKind::Local)
        .map(|x| x.name.as_str())
        .collect();
    assert_eq!(names, vec!["feature", "main"]);

    r.git(&["checkout", "-q", "--detach", "HEAD~1"]);
    let refs = log::refs(r.path()).unwrap();
    assert_eq!(refs.head_branch, None);
    assert_eq!(refs.head, Some(hash(&r, "HEAD")));
}

#[test]
fn remote_branches_skip_symbolic_head() {
    let up = sample();
    let dst = tempfile::TempDir::new().unwrap();
    let path = dst.path().join("clone");
    up.git(&[
        "clone",
        "-q",
        up.path().to_str().unwrap(),
        path.to_str().unwrap(),
    ]);
    let refs = log::refs(&path).unwrap();
    let remotes: Vec<_> = refs
        .refs
        .iter()
        .filter(|x| x.kind == RefKind::Remote)
        .map(|x| x.name.as_str())
        .collect();
    assert_eq!(remotes, vec!["origin/feature", "origin/main"]);
}

#[test]
fn commit_detail_for_root_rename_and_merge() {
    let r = sample();
    let root = log::commit_detail(r.path(), &hash(&r, "v1^{commit}")).unwrap();
    assert!(root.parents.is_empty());
    assert_eq!(root.message, "init");
    assert_eq!(root.files.len(), 1);
    assert_eq!(
        (root.files[0].status, root.files[0].path.as_str()),
        ('A', "a.txt")
    );

    let ren = log::commit_detail(r.path(), &hash(&r, "feature")).unwrap();
    assert_eq!(ren.files[0].status, 'R');
    assert_eq!(ren.files[0].orig_path.as_deref(), Some("a.txt"));
    assert_eq!(ren.files[0].path, "renamed.txt");

    // A merge shows what it brought in relative to the first parent.
    let merge = log::commit_detail(r.path(), &hash(&r, "main")).unwrap();
    assert_eq!(merge.parents.len(), 2);
    assert_eq!(merge.files[0].status, 'R');
}

#[test]
fn commit_file_diff_root_and_child() {
    let r = sample();
    let d = log::commit_file_diff(r.path(), &hash(&r, "v1^{commit}"), "a.txt", None).unwrap();
    assert_eq!(d.hunks[0].lines.len(), 4);
    let d = log::commit_file_diff(r.path(), &hash(&r, "main~1"), "b.txt", None).unwrap();
    assert_eq!(d.hunks[0].lines[0].text, "b");
}

#[test]
fn rejects_non_hash_revisions() {
    let r = sample();
    for bad in ["HEAD", "--all", "main", "abc", "1234567890abcdef^"] {
        assert!(
            matches!(
                log::commit_detail(r.path(), bad),
                Err(GitError::InvalidInput(_))
            ),
            "{bad}"
        );
    }
}

#[test]
fn search_by_each_field() {
    let r = sample();
    let s = |f, q: &str| log::search(r.path(), f, q, 100).unwrap();
    assert_eq!(s(SearchField::Message, "add b"), vec![hash(&r, "main~1")]);
    assert_eq!(
        s(SearchField::Message, "[regex"),
        Vec::<String>::new(),
        "fixed strings, not regex"
    );
    assert_eq!(s(SearchField::Author, "test").len(), 4);
    let h = hash(&r, "feature");
    assert_eq!(
        s(SearchField::Hash, &h[..7].to_uppercase()),
        vec![h.clone()]
    );
    assert_eq!(s(SearchField::Hash, "zzz"), Vec::<String>::new());
    let by_file = s(SearchField::File, "RENAMED");
    assert!(by_file.contains(&h), "{by_file:?}");
}

#[test]
fn compare_commits_and_worktree_and_search_content() {
    use gitsauro_lib::git::log::{self as glog, SearchField};
    let r = Repo::new();
    r.commit_file("a.txt", "alpha\n", "one");
    let one = r.git(&["rev-parse", "HEAD"]).trim().to_string();
    r.commit_file("b.txt", "needle\n", "two");
    let two = r.git(&["rev-parse", "HEAD"]).trim().to_string();
    let files = glog::compare(r.path(), &one, Some(&two)).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "b.txt");
    std::fs::write(r.path().join("a.txt"), "beta\n").unwrap();
    let wt = glog::compare(r.path(), &one, None).unwrap();
    assert_eq!(wt.len(), 2);
    let d = glog::compare_file_diff(r.path(), &one, None, "a.txt", None).unwrap();
    assert!(!d.hunks.is_empty());
    assert_eq!(
        glog::search(r.path(), SearchField::Content, "needle", 10).unwrap(),
        vec![two.clone()]
    );
    let detail = glog::commit_detail(r.path(), &two).unwrap();
    assert_eq!(detail.signature, "N");
    assert_eq!(detail.message, "two");
}

#[test]
fn history_ignores_log_show_signature() {
    let r = sample();
    r.git(&["config", "log.showSignature", "true"]);
    let page = LogWalk::default().next_page(r.path(), 100).unwrap();
    assert_eq!(page.commits[0].hash, hash(&r, "main"));
    assert!(page.commits.iter().all(|c| c.hash.len() == 40));
}
