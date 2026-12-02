mod common;
use common::Repo;
use gitsauro_lib::git::gitflow::{self, Kind};
use gitsauro_lib::git::merge::MergeOutcome;

#[test]
fn feature_and_release_round_trip() {
    let r = Repo::new();
    r.commit_file("a", "1", "init");
    let f = gitflow::init(r.path()).unwrap();
    assert_eq!((f.main.as_str(), f.develop.as_str()), ("main", "develop"));
    assert!(gitflow::config(r.path()).unwrap().initialized);

    gitflow::start(r.path(), Kind::Feature, "login").unwrap();
    assert_eq!(r.git(&["branch", "--show-current"]).trim(), "feature/login");
    r.commit_file("b", "1", "login work");
    assert!(matches!(
        gitflow::finish(r.path(), Kind::Feature, "login").unwrap(),
        MergeOutcome::Done
    ));
    assert_eq!(r.git(&["branch", "--show-current"]).trim(), "develop");
    assert!(r
        .git(&["branch", "--list", "feature/login"])
        .trim()
        .is_empty());
    assert!(r
        .git(&["log", "--format=%s", "develop"])
        .contains("login work"));

    gitflow::start(r.path(), Kind::Release, "1.0").unwrap();
    r.commit_file("v", "1.0", "bump");
    assert!(matches!(
        gitflow::finish(r.path(), Kind::Release, "1.0").unwrap(),
        MergeOutcome::Done
    ));
    assert!(r.git(&["log", "--format=%s", "main"]).contains("bump"));
    assert!(r.git(&["log", "--format=%s", "develop"]).contains("bump"));
    assert_eq!(r.git(&["tag", "--list", "1.0"]).trim(), "1.0");
    // A hotfix starts from main, not develop.
    gitflow::start(r.path(), Kind::Hotfix, "1.0.1").unwrap();
    assert_eq!(r.git(&["rev-parse", "HEAD"]), r.git(&["rev-parse", "main"]));
    assert!(gitflow::start(r.path(), Kind::Feature, "-bad").is_err());
    r.git(&["branch", "release", "main"]);
    let e = gitflow::start(r.path(), Kind::Release, "2.0").unwrap_err();
    assert!(e.to_string().contains("rename that branch"), "{e}");
}
