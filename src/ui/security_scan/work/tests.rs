// SPDX-License-Identifier: MIT

use serde_json::json;

use super::{
    super::tests::{id, pushed, repository},
    *,
};
use crate::{
    services::sentrint::ApiKey,
    test_support::scan_server::{self as fake, Reply, ScanServer},
};

fn client(server: &ScanServer) -> Client {
    let key = format!("snt_{}_{}", "P".repeat(16), "K".repeat(43));
    Client::for_test(&ApiKey::parse(&key).expect("key"), server.address())
}

#[test]
fn a_scan_goes_to_the_workspace_that_has_the_repository() {
    let server = ScanServer::start(12);
    let holding = "33333333-3333-4333-8333-333333333333";
    let workspaces = [fake::WORKSPACE, holding].map(|id| json!({ "id": id, "name": "Example" }));
    server.reply("GET /workspaces", fake::page(&workspaces));
    let repositories = |addresses: &[&str]| {
        let held: Vec<_> = addresses
            .iter()
            .map(|address| json!({ "repo_url": address }))
            .collect();
        json!({ "repositories": held, "repositories_truncated": false })
    };
    server.reply(
        &format!("GET /workspaces/{}", fake::WORKSPACE),
        repositories(&["https://github.com/example/other"]),
    );
    server.reply(
        &format!("GET /workspaces/{holding}"),
        repositories(&["https://github.com/Example/Shop-API.git"]),
    );
    server.reply(
        &format!("POST /workspaces/{holding}/scans"),
        fake::submitted(1),
    );
    let sent = submit(&client(&server), &pushed(1), false).expect("sent");
    assert_eq!((sent.workspace.as_str(), sent.scan), (holding, id(1)));
    assert_eq!(sent.scans_left, Some(12));
}

#[test]
fn a_repeated_scan_that_got_no_answer_is_looked_for_instead_of_sent_again() {
    let earlier = fake::page(&[fake::scan(1, "done")]);
    let mut started = fake::scan(2, "pending");
    started["commit_sha"] = fake::commit(1).into();
    let started = fake::page(&[started, fake::scan(1, "done")]);
    for (after, expected) in [(started, Ok(id(2))), (earlier.clone(), Err(()))] {
        let server = ScanServer::start(12);
        server.replies(&fake::scans_route("POST"), vec![Reply::HangUp]);
        let lists = vec![Reply::Body(earlier.clone()), Reply::Body(after)];
        server.replies(&fake::scans_route("GET"), lists);
        let answer = submit(&client(&server), &pushed(1), true);
        match (&answer, expected) {
            (Ok(sent), Ok(scan)) => assert_eq!(sent.scan, scan),
            (Err(Error::Unreachable(_)), Err(())) => {}
            (answer, _) => panic!("{:?}", answer.as_ref().err()),
        }
        assert_eq!(server.count(&fake::scans_route("POST")), 1);
    }
}

#[test]
fn only_finished_scans_of_the_repository_are_known() {
    let server = ScanServer::start(3);
    let mut other = fake::scan(3, "done");
    other["repo_url"] = "https://github.com/example/other".into();
    let scans = [
        fake::scan(1, "running"),
        fake::scan(2, "completed"),
        other,
        fake::scan(4, "failed"),
    ];
    server.reply(&fake::scans_route("GET"), fake::page(&scans));
    let known = known(&client(&server), &repository()).expect("answer");
    assert_eq!(known.scans_left, 3);
    let scans: Vec<_> = known.scans.into_iter().map(|scan| scan.id).collect();
    assert_eq!(scans, [id(2)]);
}

#[test]
fn a_long_list_of_problems_is_read_up_to_a_limit() {
    let server = ScanServer::start(12);
    let report = format!("GET /scans/{}/report", fake::id(1));
    server.reply(&report, fake::report(1, 0));
    let problem = |number| fake::finding(number, "a.py", "LOW", "A problem");
    let next = |number: u32| {
        let mut page = fake::page(&[problem(number)]);
        page["next_cursor"] = format!("after-{number}").into();
        Reply::Body(page)
    };
    let last = Reply::Body(fake::page(&[problem(3)]));
    server.replies("GET /findings", vec![next(1), next(2), last]);
    let found = found(&client(&server), &id(1)).expect("answer");
    assert_eq!((found.findings.len(), found.cut), (3, false));
    let queries: Vec<_> = server
        .requests()
        .into_iter()
        .filter(|request| request.route == "GET /findings")
        .map(|request| request.query)
        .collect();
    assert!(!queries[0].contains("cursor"), "{queries:?}");
    assert!(queries[1].contains("cursor=after-1"), "{queries:?}");
    assert!(queries[2].contains("cursor=after-2"), "{queries:?}");

    server.replies("GET /findings", vec![next(1)]);
    let found = super::found(&client(&server), &id(1)).expect("answer");
    assert_eq!((found.findings.len(), found.cut), (FINDING_PAGES, true));
}

#[test]
fn the_history_has_one_point_for_each_earlier_commit_of_the_branch() {
    let server = ScanServer::start(12);
    let mut repeated = fake::scan(6, "done");
    repeated["commit_sha"] = fake::commit(4).into();
    // The newest first, as the service lists them.
    let scans = [
        fake::scan(9, "done"),
        fake::scan(8, "done"),
        fake::scan(7, "failed"),
        repeated,
        fake::scan(5, "done"),
        fake::scan(4, "done"),
        fake::scan(3, "done"),
    ];
    server.reply(&fake::scans_route("GET"), fake::page(&scans));
    for (number, problems) in [(3, 7), (4, 1), (5, 5), (6, 4)] {
        let report = format!("GET /scans/{}/report", fake::id(number));
        server.reply(&report, fake::report(0, problems));
    }
    let workspace = Id::parse(fake::WORKSPACE).expect("identifier");
    let elsewhere = fake::commit(5);
    let points = history(
        &client(&server),
        (&workspace, &repository()),
        &id(8),
        |commit| commit != elsewhere,
    )
    .expect("answer");
    let problems: Vec<_> = points.iter().map(|point| point.problems).collect();
    assert_eq!(problems, [7, 4], "the oldest first");
}
