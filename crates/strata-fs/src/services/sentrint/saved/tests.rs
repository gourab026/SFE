// SPDX-License-Identifier: MIT

use super::*;

const SCAN: &str = "22222222-2222-4222-8222-222222222222";
const WORKSPACE: &str = "11111111-1111-4111-8111-111111111111";

fn id(text: &str) -> Id {
    Id::parse(text).expect("identifier")
}

fn commit(remote: &str) -> ScannedCommit {
    let pushed = Pushed {
        top: PathBuf::from("/srv/shop api"),
        repository: GitHubRepository::from_remote(remote).expect("on GitHub"),
        remote: "origin".to_owned(),
        branch: "main".to_owned(),
        commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
    };
    ScannedCommit::new(pushed, id(WORKSPACE), id(SCAN)).expect("local folder")
}

fn state() -> Saved {
    let running = commit("https://user:TOKEN@github.com/example/shop-api.git");
    let last = FinishedScan {
        of: running.clone(),
        finished: 1_798_110_000,
        problems: Problems {
            critical: 1,
            low: 3,
            ..Problems::default()
        },
    };
    let scans = ProjectScans {
        running: Some(running),
        last: Some(last),
    };
    Saved {
        account: Some(SavedAccount { scans_left: 12 }),
        projects: [("a1b2".to_owned(), scans)].into(),
        ..Saved::default()
    }
}

#[test]
fn the_state_survives_a_round_trip_without_the_remotes_token() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("security-scans.json");
    assert_eq!(read(&path).expect("no file yet"), Saved::default());

    let contents = serde_json::to_string(&state()).expect("state");
    assert!(!contents.contains("TOKEN"), "{contents}");
    std::fs::write(&path, contents).expect("write");
    let kept = read(&path).expect("read");
    assert_eq!(kept, state());
    let running = kept.projects["a1b2"].running.as_ref().expect("running");
    assert_eq!(running.top(), Some(PathBuf::from("/srv/shop api")));
}

#[test]
fn a_damaged_or_newer_state_is_an_error() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("security-scans.json");
    let elsewhere = serde_json::to_string(&state())
        .expect("state")
        .replace("github.com", "example.org");
    for contents in ["{ not json", r#"{"version": 99}"#, &elsewhere] {
        std::fs::write(&path, contents).expect("write");
        assert!(read(&path).is_err(), "{contents}");
    }
}

#[test]
fn a_repository_is_the_same_whatever_the_case_of_its_name() {
    let lower = commit("git@github.com:example/shop-api.git").repository;
    let upper = commit("https://github.com/Example/Shop-API").repository;
    assert_eq!(lower, upper);
    assert_ne!(lower, commit("https://github.com/example/shop").repository);
}
