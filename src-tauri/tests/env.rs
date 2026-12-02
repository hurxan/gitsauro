//! A GIT_DIR inherited from the parent process must not redirect commands to another repo.

mod common;

use common::Repo;
use gitsauro_lib::git::status;

#[test]
fn inherited_git_dir_is_ignored() {
    let open = Repo::new();
    open.write("mine.txt", "x\n");
    let other = Repo::new();
    // Only test in this binary, so changing the process environment is safe.
    std::env::set_var("GIT_DIR", other.path().join(".git"));
    let st = status::status(open.path()).unwrap();
    std::env::remove_var("GIT_DIR");
    assert!(st.files.iter().any(|f| f.path == "mine.txt"), "{st:?}");
}
