//! Hook tests need an executable shell script, so they run on Unix only.
#![cfg(unix)]

mod common;
use common::Repo;

#[test]
fn failing_pre_commit_hook_is_reported_as_hook_failure() {
    use std::os::unix::fs::PermissionsExt;
    let r = Repo::new();
    r.commit_file("a", "1", "one");
    let hook = r.path().join(".git/hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\necho 'lint failed' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(r.path().join("a"), "2").unwrap();
    r.git(&["add", "a"]);
    let err = gitsauro_lib::git::commit::commit(r.path(), "two", false).unwrap_err();
    assert!(
        matches!(&err, gitsauro_lib::git::error::GitError::HookFailed { hook, stderr } if hook == "pre-commit" && stderr.contains("lint failed")),
        "{err:?}"
    );
}
