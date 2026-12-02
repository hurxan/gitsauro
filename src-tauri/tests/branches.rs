//! Integration tests for branches, merge, operations in progress, remotes and network ops.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use common::Repo;
use gitsauro_lib::git::merge::{self, FfMode, MergeOutcome, OpAction, Operation};
use gitsauro_lib::git::remote::{self, PullMode};
use gitsauro_lib::git::{branch, log, status, GitError};

fn head_branch(r: &Path) -> Option<String> {
    log::refs(r).unwrap().head_branch
}

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}

/// A bare "server" repository plus a clone of it that already has one pushed commit.
struct Net {
    _dir: tempfile::TempDir,
    bare: PathBuf,
    a: Repo,
}

fn net() -> Net {
    let dir = tempfile::TempDir::new().unwrap();
    let bare = dir.path().join("server.git");
    let a = Repo::new();
    a.git(&["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
    a.commit_file("f.txt", "1\n", "one");
    a.git(&["remote", "add", "origin", bare.to_str().unwrap()]);
    a.git(&["push", "-q", "-u", "origin", "main"]);
    Net { _dir: dir, bare, a }
}

/// A second clone of the server, configured like `Repo::new`.
fn clone_of(bare: &Path) -> Repo {
    let r = Repo {
        dir: tempfile::TempDir::new().unwrap(),
    };
    r.git(&["clone", "-q", bare.to_str().unwrap(), "."]);
    r.git(&["config", "user.name", "Other"]);
    r.git(&["config", "user.email", "other@example.com"]);
    r.git(&["config", "commit.gpgsign", "false"]);
    r
}

#[test]
fn create_checkout_rename_delete() {
    let r = Repo::new();
    r.commit_file("a", "1", "init");
    branch::create(r.path(), "feature/x", None, true).unwrap();
    assert_eq!(head_branch(r.path()).as_deref(), Some("feature/x"));
    branch::checkout(r.path(), "main").unwrap();
    branch::rename(r.path(), "feature/x", "feature/y").unwrap();
    branch::delete(r.path(), "feature/y", false).unwrap();
    assert!(!r.git(&["branch"]).contains("feature"));

    let base = r.git(&["rev-parse", "HEAD"]).trim().to_string();
    r.commit_file("a", "2", "second");
    branch::create(r.path(), "old", Some(&base), false).unwrap();
    assert_eq!(r.git(&["rev-parse", "old"]).trim(), base);
    assert_eq!(head_branch(r.path()).as_deref(), Some("main"));
}

#[test]
fn rejects_bad_branch_names_and_starts() {
    let r = Repo::new();
    r.commit_file("a", "1", "init");
    for bad in [
        "",
        "-f",
        "a..b",
        "with space",
        "end.lock",
        "HEAD",
        "@{-1}",
        "x~1",
    ] {
        assert!(
            branch::create(r.path(), bad, None, false).is_err(),
            "{bad:?}"
        );
    }
    assert!(matches!(
        branch::create(r.path(), "ok", Some("HEAD~1"), false),
        Err(GitError::InvalidInput(_))
    ));
}

#[test]
fn deleting_unmerged_branch_needs_force() {
    let r = Repo::new();
    r.commit_file("a", "1", "init");
    branch::create(r.path(), "wip", None, true).unwrap();
    r.commit_file("b", "1", "unmerged work");
    branch::checkout(r.path(), "main").unwrap();
    assert!(matches!(
        branch::delete(r.path(), "wip", false),
        Err(GitError::NotMerged { .. })
    ));
    branch::delete(r.path(), "wip", true).unwrap();
}

#[test]
fn checkout_commit_detaches() {
    let r = Repo::new();
    r.commit_file("a", "1", "init");
    let h = r.git(&["rev-parse", "HEAD"]).trim().to_string();
    r.commit_file("a", "2", "two");
    branch::checkout_commit(r.path(), &h).unwrap();
    assert_eq!(head_branch(r.path()), None);
}

#[test]
fn merge_modes() {
    let r = Repo::new();
    r.commit_file("a", "1", "init");
    r.git(&["checkout", "-q", "-b", "ff"]);
    r.commit_file("b", "1", "ff work");
    r.git(&["checkout", "-q", "main"]);

    assert_eq!(
        merge::merge(r.path(), "ff", FfMode::NoFf).unwrap(),
        MergeOutcome::Done
    );
    assert_eq!(
        r.git(&["rev-list", "--count", "--merges", "HEAD"]).trim(),
        "1"
    );

    r.git(&["checkout", "-q", "-b", "side", "HEAD~1"]);
    r.commit_file("c", "1", "side work");
    r.git(&["checkout", "-q", "main"]);
    assert!(merge::merge(r.path(), "side", FfMode::FfOnly).is_err());
    assert!(matches!(
        merge::merge(r.path(), "--all", FfMode::Auto),
        Err(GitError::InvalidInput(_))
    ));
    assert!(matches!(
        merge::merge(r.path(), "side~1", FfMode::Auto),
        Err(GitError::InvalidInput(_))
    ));
}

#[test]
fn merge_conflict_then_abort() {
    let r = Repo::new();
    r.commit_file("f", "base\n", "base");
    r.git(&["checkout", "-q", "-b", "other"]);
    r.commit_file("f", "theirs\n", "theirs");
    r.git(&["checkout", "-q", "main"]);
    r.commit_file("f", "ours\n", "ours");

    assert_eq!(
        merge::merge(r.path(), "other", FfMode::Auto).unwrap(),
        MergeOutcome::Conflicts
    );
    let st = status::status(r.path()).unwrap();
    assert_eq!(st.operation, Some(Operation::Merge));
    assert!(merge::control(r.path(), OpAction::Skip).is_err());
    merge::control(r.path(), OpAction::Abort).unwrap();
    assert_eq!(status::status(r.path()).unwrap().operation, None);
    assert!(
        merge::control(r.path(), OpAction::Abort).is_err(),
        "nothing to abort"
    );
}

#[test]
fn merge_conflict_then_continue() {
    let r = Repo::new();
    r.commit_file("f", "base\n", "base");
    r.git(&["checkout", "-q", "-b", "other"]);
    r.commit_file("f", "theirs\n", "theirs");
    r.git(&["checkout", "-q", "main"]);
    r.commit_file("f", "ours\n", "ours");
    merge::merge(r.path(), "other", FfMode::Auto).unwrap();
    r.write("f", "resolved\n");
    r.git(&["add", "f"]);
    // GIT_EDITOR=":" keeps the default merge message instead of opening an editor.
    merge::control(r.path(), OpAction::Continue).unwrap();
    assert_eq!(status::status(r.path()).unwrap().operation, None);
    assert!(r
        .git(&["log", "-1", "--format=%s"])
        .starts_with("Merge branch 'other'"));
}

#[test]
fn remote_management() {
    let r = Repo::new();
    remote::add(r.path(), "up", "https://example.com/x.git").unwrap();
    remote::rename(r.path(), "up", "upstream").unwrap();
    let list = remote::list(r.path()).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "upstream");
    assert_eq!(list[0].fetch_url, "https://example.com/x.git");
    assert_eq!(list[0].push_url, "https://example.com/x.git");
    for (name, url) in [
        ("-x", "u"),
        ("a/b", "u"),
        ("ok", "--upload-pack=touch /tmp/pwned"),
        ("ok", "a\nb"),
    ] {
        assert!(
            matches!(
                remote::add(r.path(), name, url),
                Err(GitError::InvalidInput(_))
            ),
            "{name} {url}"
        );
    }
    remote::remove(r.path(), "upstream").unwrap();
    assert!(remote::list(r.path()).unwrap().is_empty());
}

#[test]
fn push_sets_upstream_and_tracking_counts() {
    let n = net();
    branch::create(n.a.path(), "topic", None, true).unwrap();
    n.a.commit_file("t", "1", "topic work");
    let mut lines = Vec::new();
    remote::push(n.a.path(), false, &no_cancel(), |l| {
        lines.push(l.to_string())
    })
    .unwrap();
    let refs = log::refs(n.a.path()).unwrap();
    let topic = refs.refs.iter().find(|r| r.name == "topic").unwrap();
    assert_eq!(topic.upstream.as_deref(), Some("origin/topic"));
    assert_eq!((topic.ahead, topic.behind), (0, 0));

    n.a.commit_file("t", "2", "ahead");
    let refs = log::refs(n.a.path()).unwrap();
    assert_eq!(
        refs.refs.iter().find(|r| r.name == "topic").unwrap().ahead,
        1
    );
}

#[test]
fn fetch_pull_and_rejected_push() {
    let n = net();
    let b = clone_of(&n.bare);
    b.commit_file("g.txt", "from b\n", "b work");
    b.git(&["push", "-q"]);

    // a is now behind; pushing a new commit is rejected.
    n.a.commit_file("h.txt", "from a\n", "a work");
    assert!(matches!(
        remote::push(n.a.path(), false, &no_cancel(), |_| {}),
        Err(GitError::PushRejected { .. })
    ));

    remote::fetch(n.a.path(), &no_cancel(), |_| {}).unwrap();
    let main = log::refs(n.a.path())
        .unwrap()
        .refs
        .into_iter()
        .find(|r| r.name == "main")
        .unwrap();
    assert_eq!((main.ahead, main.behind), (1, 1));

    remote::pull(n.a.path(), PullMode::Rebase, &no_cancel(), |_| {}).unwrap();
    remote::push(n.a.path(), false, &no_cancel(), |_| {}).unwrap();
    assert_eq!(
        n.a.git(&["rev-list", "--count", "--merges", "HEAD"]).trim(),
        "0",
        "rebased, no merge commit"
    );
}

#[test]
fn pull_merge_and_divergent_detection() {
    let n = net();
    let b = clone_of(&n.bare);
    b.commit_file("g.txt", "b\n", "b work");
    b.git(&["push", "-q"]);
    n.a.commit_file("h.txt", "a\n", "a work");

    // Only meaningful when the user's global config doesn't pick a pull strategy.
    let configured = std::process::Command::new("git")
        .args(["config", "--get", "pull.rebase"])
        .current_dir(n.a.path())
        .output()
        .unwrap()
        .status
        .success();
    if !configured {
        assert!(matches!(
            remote::pull(n.a.path(), PullMode::Config, &no_cancel(), |_| {}),
            Err(GitError::Divergent { .. })
        ));
    }
    remote::pull(n.a.path(), PullMode::Merge, &no_cancel(), |_| {}).unwrap();
    assert_eq!(
        n.a.git(&["rev-list", "--count", "--merges", "HEAD"]).trim(),
        "1"
    );
}

#[test]
fn checkout_remote_branch_creates_tracking_branch() {
    let n = net();
    n.a.git(&["checkout", "-q", "-b", "shared"]);
    n.a.commit_file("s", "1", "shared");
    n.a.git(&["push", "-q", "-u", "origin", "shared"]);
    let b = clone_of(&n.bare);
    branch::checkout_remote(b.path(), "origin", "shared").unwrap();
    let refs = log::refs(b.path()).unwrap();
    assert_eq!(refs.head_branch.as_deref(), Some("shared"));
    let shared = refs.refs.iter().find(|r| r.name == "shared").unwrap();
    assert_eq!(shared.upstream.as_deref(), Some("origin/shared"));
    // Second time: switches to the existing local branch.
    branch::checkout(b.path(), "main").unwrap();
    branch::checkout_remote(b.path(), "origin", "shared").unwrap();

    // A tag with the same name must not make the branch name ambiguous.
    n.a.git(&["tag", "shared"]);
    n.a.git(&["push", "-q", "origin", "refs/tags/shared"]);
    remote::delete_branch(n.a.path(), "origin", "shared", &no_cancel(), |_| {}).unwrap();
    remote::fetch(b.path(), &no_cancel(), |_| {}).unwrap();
    let gone = log::refs(b.path())
        .unwrap()
        .refs
        .into_iter()
        .find(|r| r.name == "shared")
        .unwrap();
    assert!(gone.gone);
}

#[test]
fn cancelled_operation_reports_cancelled() {
    let n = net();
    let cancel = AtomicBool::new(true);
    assert!(matches!(
        remote::fetch(n.a.path(), &cancel, |_| {}),
        Err(GitError::Cancelled)
    ));
}

#[test]
fn push_without_remote() {
    let r = Repo::new();
    r.commit_file("a", "1", "init");
    assert!(matches!(
        remote::push(r.path(), false, &no_cancel(), |_| {}),
        Err(GitError::NoRemote)
    ));
}

#[test]
fn push_and_update_a_branch_that_is_not_checked_out() {
    let n = net();
    branch::create(n.a.path(), "side", None, true).unwrap();
    n.a.commit_file("s", "1", "side work");
    branch::checkout(n.a.path(), "main").unwrap();
    // Push "side" while main is checked out.
    remote::push_branch(n.a.path(), "side", false, &no_cancel(), |_| {}).unwrap();
    assert!(n
        .a
        .git(&["ls-remote", "--heads", "origin", "side"])
        .contains("refs/heads/side"));

    // Someone else advances side; update it locally without checking it out.
    let b = clone_of(&n.bare);
    b.git(&["switch", "-q", "side"]);
    b.commit_file("s", "2", "more side");
    b.git(&["push", "-q"]);
    remote::fetch_remote(n.a.path(), "origin", &no_cancel(), |_| {}).unwrap();
    remote::update_branch(n.a.path(), "side", &no_cancel(), |_| {}).unwrap();
    assert_eq!(
        n.a.git(&["log", "-1", "--format=%s", "side"]).trim(),
        "more side"
    );
    assert_eq!(n.a.git(&["branch", "--show-current"]).trim(), "main");

    // Diverged: update refuses instead of losing local commits.
    n.a.git(&["switch", "-q", "side"]);
    n.a.commit_file("s", "local", "local side");
    n.a.git(&["switch", "-q", "main"]);
    b.commit_file("s", "3", "remote side");
    b.git(&["push", "-q"]);
    assert!(matches!(
        remote::update_branch(n.a.path(), "side", &no_cancel(), |_| {}),
        Err(GitError::Divergent { .. })
    ));
    assert!(remote::fetch_remote(n.a.path(), "-x", &no_cancel(), |_| {}).is_err());
}

#[test]
fn update_a_branch_without_tracking_config() {
    let n = net();
    n.a.git(&["branch", "untracked"]);
    n.a.git(&["push", "-q", "origin", "untracked"]); // no -u: no branch.untracked.* config
    let b = clone_of(&n.bare);
    b.git(&["switch", "-q", "untracked"]);
    b.commit_file("u", "1", "remote untracked work");
    b.git(&["push", "-q"]);
    remote::update_branch(n.a.path(), "untracked", &no_cancel(), |_| {}).unwrap();
    assert_eq!(
        n.a.git(&["log", "-1", "--format=%s", "untracked"]).trim(),
        "remote untracked work"
    );
}

/// Like `git push`: a branch's pushRemote wins over the remote it pulls from.
#[test]
fn push_honors_push_remote() {
    let n = net();
    let fork = n.bare.with_file_name("fork.git");
    n.a.git(&["init", "-q", "--bare", "-b", "main", fork.to_str().unwrap()]);
    n.a.git(&["remote", "add", "fork", fork.to_str().unwrap()]);
    n.a.git(&["config", "remote.pushDefault", "fork"]);
    n.a.commit_file("g.txt", "2\n", "two");
    remote::push(n.a.path(), false, &AtomicBool::new(false), |_| {}).unwrap();
    let head = n.a.git(&["rev-parse", "HEAD"]);
    let pushed = n.a.git(&[
        "--git-dir",
        fork.to_str().unwrap(),
        "rev-parse",
        "refs/heads/main",
    ]);
    assert_eq!(pushed, head);
}
