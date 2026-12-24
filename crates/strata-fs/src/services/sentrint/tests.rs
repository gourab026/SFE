// SPDX-License-Identifier: MIT

use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    process::Command,
    sync::{Arc, Mutex},
};

use serde_json::{Value, json};

use super::*;
use crate::services::git::GitHubRepository;

const WORKSPACE: &str = "11111111-1111-4111-8111-111111111111";
const SCAN: &str = "22222222-2222-4222-8222-222222222222";
const FINDING: &str = "33333333-3333-4333-8333-333333333333";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The parts repeat one letter each, so that any piece of the key is easy to find.
fn key_text() -> String {
    format!("snt_{}_{}", "P".repeat(16), "K".repeat(43))
}

fn key() -> ApiKey {
    ApiKey::parse(&key_text()).expect("key")
}

fn shows_key(text: &str) -> bool {
    text.contains("PPPPPPPP") || text.contains("KKKKKKKK")
}

fn id(text: &str) -> Id {
    Id::parse(text).expect("identifier")
}

/// Gives one prepared answer to each connection and keeps the requests.
struct Server {
    address: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start(answers: Vec<Vec<u8>>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener");
        let address = format!("http://{}", listener.local_addr().expect("address"));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for answer in answers {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let request = read_request(&mut stream);
                seen.lock().expect("requests").push(request);
                let _ = stream.write_all(&answer);
            }
        });
        Self { address, requests }
    }

    fn client(&self) -> Client {
        Client::for_test(&key(), &self.address)
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("requests").clone()
    }
}

fn read_request(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut byte = [0];
    while !request.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).is_ok() {
        request.push(byte[0]);
    }
    let head = String::from_utf8(request).expect("request head");
    let length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(": ")?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.parse::<usize>().expect("length"))
    });
    let mut body = vec![0; length.unwrap_or_default()];
    stream.read_exact(&mut body).expect("request body");
    head + &String::from_utf8(body).expect("text")
}

fn answer(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let length = body.len();
    let head =
        format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n{headers}");
    [head.as_bytes(), b"\r\n", body].concat()
}

fn ok(body: &Value) -> Vec<u8> {
    answer("200 OK", "", body.to_string().as_bytes())
}

/// The way the service words a refusal.
fn problem(status: u16, code: &str) -> Vec<u8> {
    let body = json!({
        "type": "about:blank", "title": "Refused", "status": status,
        "code": code, "detail": "Words for a person.", "request_id": "0123456789abcdef",
    });
    let headers = "Content-Type: application/problem+json\r\nRetry-After: 30\r\n";
    let status = format!("{status} Refused");
    answer(&status, headers, body.to_string().as_bytes())
}

/// Sends one request to a server that would answer more, and returns what it asked for.
fn asked<T>(body: &Value, call: impl FnOnce(&Client) -> Result<T, Error>) -> (T, String) {
    let server = Server::start(vec![ok(body), ok(body)]);
    let result = call(&server.client()).unwrap_or_else(|error| panic!("{error:?}"));
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let authorization = format!("\r\nauthorization: Bearer {}\r\n", key_text());
    assert!(requests[0].contains(&authorization), "{}", requests[0]);
    let line = requests[0].lines().next().expect("request line");
    (result, line.trim_end_matches(" HTTP/1.1").to_owned())
}

fn finding(changes: &Value) -> Value {
    let mut finding = json!({
        "id": FINDING, "scan_id": SCAN, "rule_id": "python.sql", "file_path": "src/db/orders.py",
        "line": 42, "severity": "CRITICAL", "category": "code",
        "message": "User input is placed directly in an SQL query. An attacker can read it.",
        "status": "in_progress", "verification_state": null,
    });
    let changes = changes.as_object().expect("object").clone();
    finding.as_object_mut().expect("object").extend(changes);
    finding
}

fn scan(status: &str, score: Option<u32>) -> Value {
    json!({
        "id": SCAN, "workspace_id": WORKSPACE, "status": status,
        "repo_url": "https://github.com/example/shop-api", "commit_sha": COMMIT, "score": score,
        "created_at": "2026-12-24T10:00:00.123456Z", "updated_at": "2026-12-24T10:05:00+00:00",
    })
}

#[test]
fn a_pasted_key_is_checked_and_stays_hidden() {
    let pasted = ApiKey::parse(&format!("  {}\n", key_text())).expect("key");
    assert_eq!(pasted.secret(), key_text());
    assert!(!shows_key(&format!("{pasted:?}")));

    let underscores = format!("snt_{}_{}", "_a-".repeat(5) + "_", "_".repeat(43));
    assert!(ApiKey::parse(&underscores).is_some());
    for wrong in [
        String::new(),
        key_text()[..63].to_owned(),
        key_text() + "K",
        key_text().replace("snt_", "mcp_"),
        key_text().replace("P_K", "PxK"),
        key_text().replacen('K', "\n", 1),
        key_text().replacen("KK", "é", 1),
    ] {
        assert!(ApiKey::parse(&wrong).is_none(), "{wrong:?}");
    }
}

#[test]
fn the_account_and_its_workspaces_are_read() {
    let body = json!({
        "id": WORKSPACE, "login": "example", "plan": "Free", "included_scans_remaining": 2,
        "scan_credits": 10, "scans_used_in_period": 1, "scan_limit_in_period": null,
        "period": "month",
    });
    let (account, line) = asked(&body, Client::account);
    assert_eq!(account.scans_left(), 12);
    assert_eq!(line, "GET /account");

    let workspace = json!({
        "id": WORKSPACE, "name": "Main", "created_at": "2026-12-24T10:00:00Z",
    });
    let body = json!({"data": [workspace], "next_cursor": "a+b&c"});
    let (page, line) = asked(&body, |client| client.workspaces(None));
    assert_eq!(page.data[0].id, id(WORKSPACE));
    assert_eq!(line, "GET /workspaces?limit=100");
    let (_, line) = asked(&body, |client| {
        client.workspaces(page.next_cursor.as_deref())
    });
    assert_eq!(line, "GET /workspaces?limit=100&cursor=a%2Bb%26c");

    let repository = json!({
        "full_name": "example/shop-api", "repo_url": "https://github.com/example/shop-api",
    });
    let body = json!({
        "id": WORKSPACE, "name": "Main", "created_at": "2026-12-24T10:00:00Z",
        "tracked_repository_count": 1, "repositories": [repository],
        "repositories_truncated": false,
    });
    let (held, line) = asked(&body, |client| {
        client.workspace_repositories(&id(WORKSPACE))
    });
    assert_eq!(
        held.repositories[0].repo_url,
        "https://github.com/example/shop-api"
    );
    assert_eq!(line, format!("GET /workspaces/{WORKSPACE}"));
}

#[test]
fn a_scan_is_submitted_with_only_the_clean_address() {
    let token = "https://someone:ghp_SECRET@github.com/example/shop-api.git";
    let repository = GitHubRepository::from_remote(token).expect("repository");
    let body = json!({
        "scan_id": SCAN, "status": "running", "status_url": "/api/v1/scans/x", "reused": true,
    });
    for (branch, commit, force) in [(Some("main"), Some(COMMIT), false), (None, None, true)] {
        let server = Server::start(vec![answer(
            "202 Accepted",
            "",
            body.to_string().as_bytes(),
        )]);
        let request = ScanRequest {
            repository: &repository,
            branch,
            commit,
            force,
        };

        let submitted = server.client().submit(&id(WORKSPACE), &request);

        let submitted = submitted.expect("submitted");
        assert_eq!(submitted.scan_id, id(SCAN));
        assert_eq!(submitted.status, ScanStatus::Running);
        assert!(submitted.reused);
        let requests = server.requests();
        let (head, sent) = requests[0].split_once("\r\n\r\n").expect("body");
        assert!(head.starts_with(&format!("POST /workspaces/{WORKSPACE}/scans HTTP/1.1")));
        assert_eq!(
            serde_json::from_str::<Value>(sent).expect("json"),
            json!({
                "repo_url": "https://github.com/example/shop-api",
                "branch": branch, "commit_sha": commit, "force": force,
            })
        );
    }
}

#[test]
fn scans_and_their_report_are_read() {
    let (running, line) = asked(&scan("running", None), |client| client.scan(&id(SCAN)));
    assert_eq!(running.status, ScanStatus::Running);
    assert_eq!(running.updated_at - running.created_at, 300);
    assert_eq!(line, format!("GET /scans/{SCAN}"));

    let body = json!({"data": [scan("done", Some(62))], "next_cursor": null});
    let (page, line) = asked(&body, |client| client.scans(&id(WORKSPACE), None));
    assert_eq!(page.data[0].score, Some(62));
    assert_eq!(page.data[0].commit_sha, COMMIT);
    assert_eq!(page.next_cursor, None);
    assert_eq!(line, format!("GET /workspaces/{WORKSPACE}/scans?limit=100"));

    let body = json!({
        "scan_id": SCAN, "score": 62, "grade": "C", "critical": 1, "high": 3, "medium": 5,
        "low": 3, "top_rules": ["python.sql"], "summary_text": "Words.", "guidance_locked": true,
    });
    let (report, line) = asked(&body, |client| client.report(&id(SCAN)));
    assert_eq!((report.score, report.grade), (62, Grade::C));
    let counts = (report.critical, report.high, report.medium, report.low);
    assert_eq!(counts, (1, 3, 5, 3));
    assert!(report.guidance_locked);
    assert_eq!(line, format!("GET /scans/{SCAN}/report"));
}

#[test]
fn findings_are_read_page_by_page_and_one_by_one() {
    let body = json!({
        "data": [finding(&json!({})), finding(&json!({"line": null, "category": "secret"}))],
        "next_cursor": "next",
    });
    let (page, line) = asked(&body, |client| client.findings(&id(SCAN), Some("this")));
    let first = &page.data[0];
    assert_eq!(first.severity, Severity::Critical);
    assert_eq!(first.status, FindingStatus::InProgress);
    assert_eq!((first.line, page.data[1].line), (Some(42), None));
    assert_eq!(page.data[1].category, Category::Secret);
    assert_eq!(page.next_cursor.as_deref(), Some("next"));
    assert_eq!(
        line,
        format!("GET /findings?scan_id={SCAN}&limit=100&cursor=this")
    );

    let detail = json!({
        "suggestion": "Pass the value as a parameter.", "snippet": null, "evidence": [],
        "guidance_locked": false,
    });
    let (detail, line) = asked(&finding(&detail), |client| client.finding(&id(FINDING)));
    assert_eq!(&detail.finding, first);
    assert_eq!(
        detail.suggestion.as_deref(),
        Some("Pass the value as a parameter.")
    );
    assert_eq!(line, format!("GET /findings/{FINDING}"));
}

#[test]
fn words_from_a_newer_service_do_not_spoil_an_answer() {
    let body = finding(&json!({
        "severity": "BLOCKER", "category": "licence", "status": "snoozed", "guidance_locked": true,
        "suggestion": null, "added_later": {"any": "thing"},
    }));
    let (detail, _) = asked(&body, |client| client.finding(&id(FINDING)));
    assert_eq!(detail.finding.severity, Severity::Unknown);
    assert_eq!(detail.finding.category, Category::Unknown);
    assert_eq!(detail.finding.status, FindingStatus::Unknown);
    let (paused, _) = asked(&scan("paused", None), |client| client.scan(&id(SCAN)));
    assert_eq!(paused.status, ScanStatus::Unknown);
}

#[test]
fn refusals_are_told_apart_and_only_passing_ones_name_a_wait() {
    let wait = Some(Duration::from_secs(30));
    for (status, name, code, retry_after) in [
        (401, "invalid_api_key", Code::InvalidApiKey, None),
        (403, "insufficient_scope", Code::InsufficientScope, None),
        (403, "terms_required", Code::TermsRequired, None),
        (403, "workspace_read_only", Code::WorkspaceReadOnly, None),
        (404, "workspace_not_found", Code::WorkspaceNotFound, None),
        (409, "workspace_conflict", Code::WorkspaceConflict, None),
        (400, "repository_too_large", Code::RepositoryTooLarge, None),
        (
            503,
            "repository_unavailable",
            Code::RepositoryUnavailable,
            wait,
        ),
        (409, "commit_not_on_branch", Code::CommitNotOnBranch, None),
        (409, "scan_requires_force", Code::ScanRequiresForce, None),
        (
            409,
            "rules_version_changed",
            Code::RulesVersionChanged,
            None,
        ),
        (429, "quota_exhausted", Code::QuotaExhausted, None),
        (503, "scan_setup_busy", Code::ScanSetupBusy, wait),
        (429, "rate_limit_exceeded", Code::RateLimitExceeded, wait),
        (
            503,
            "rate_limit_unavailable",
            Code::RateLimitUnavailable,
            wait,
        ),
        (404, "scan_not_found", Code::ScanNotFound, None),
        (404, "finding_not_found", Code::FindingNotFound, None),
        (409, "report_not_ready", Code::ReportNotReady, None),
        (418, "added_later", Code::Other, None),
    ] {
        let server = Server::start(vec![problem(status, name), problem(status, name)]);
        let error = server.client().account().expect_err(name);
        let refusal = Refusal {
            code,
            status,
            retry_after,
        };
        assert_eq!(error, Error::Refused(refusal), "{name}");
        assert_eq!(server.requests().len(), 1, "{name}");
    }
}

#[test]
fn a_refusal_without_the_services_words_keeps_its_status() {
    let page = answer("502 Bad Gateway", "Retry-After: 5\r\n", b"<html>");
    let error = Server::start(vec![page]).client().account();
    let refusal = Refusal {
        code: Code::Other,
        status: 502,
        retry_after: None,
    };
    assert_eq!(error, Err(Error::Refused(refusal)));
}

#[test]
fn a_redirect_is_not_followed() {
    let elsewhere = Server::start(vec![ok(&json!({}))]);
    let headers = format!("Location: {}/account\r\n", elsewhere.address);
    let repository =
        GitHubRepository::from_remote("git@github.com:example/shop-api").expect("repository");
    let request = ScanRequest {
        repository: &repository,
        branch: None,
        commit: None,
        force: false,
    };
    for status in ["302 Found", "307 Temporary Redirect"] {
        let server = Server::start(vec![answer(status, &headers, b""); 2]);
        let client = server.client();
        assert!(matches!(client.account(), Err(Error::Refused(_))));
        let submitted = client.submit(&id(WORKSPACE), &request);
        assert!(matches!(submitted, Err(Error::Refused(_))));
        assert_eq!(server.requests().len(), 2);
    }
    assert_eq!(elsewhere.requests(), Vec::<String>::new());
}

#[test]
fn the_real_client_sends_nothing_without_encryption() {
    let server = Server::start(vec![ok(&json!({}))]);
    let client = Client {
        address: server.address.clone(),
        ..Client::new(&key())
    };
    assert!(matches!(client.account(), Err(Error::Unreachable(_))));
    assert_eq!(server.requests(), Vec::<String>::new());
    assert!(Client::new(&key()).address.starts_with("https://"));
}

#[test]
fn broken_answers_are_errors() {
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    let spaces = vec![b' '; MAX_ANSWER as usize];
    packed.write_all(&spaces).expect("gzip");
    packed.write_all(b"{}").expect("gzip");
    let packed = packed.finish().expect("gzip");
    let bad_id = finding(&json!({"id": "../../account"}));
    let page = json!({"data": [bad_id], "next_cursor": null});
    for (name, answer) in [
        ("not JSON", answer("200 OK", "", b"<html>")),
        ("another shape", ok(&json!({"data": 1}))),
        (
            "too long once unpacked",
            answer("200 OK", "Content-Encoding: gzip\r\n", &packed),
        ),
        ("an identifier that is a path", ok(&page)),
    ] {
        let server = Server::start(vec![answer]);
        let error = server.client().findings(&id(SCAN), None).expect_err(name);
        assert_eq!(error, Error::Unreadable, "{name}");
    }

    let cut_short = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{".to_vec();
    let server = Server::start(vec![cut_short]);
    let client = server.client();
    assert!(matches!(client.account(), Err(Error::Unreachable(_))));
    assert!(matches!(client.account(), Err(Error::Unreachable(_))));
}

#[test]
fn a_service_that_repeats_the_key_does_not_make_it_show() {
    let repeated = problem(403, &key_text());
    let location = format!("Location: https://example.invalid/{}\r\n", key_text());
    for answer in [
        repeated,
        answer("302 Found", &location, b""),
        ok(&json!({"included_scans_remaining": key_text(), "scan_credits": 0})),
        format!("HTTP/1.1 {}\r\n\r\n", key_text()).into_bytes(),
    ] {
        let error = Server::start(vec![answer]).client().account();
        let error = error.expect_err("refused");
        assert!(!shows_key(&format!("{error:?}")), "{error:?}");
        if let Error::Unreachable(reason) = error {
            assert!(!shows_key(&reason.message()));
        }
    }
}

/// Runs in a process of its own, because the log is set up once for the whole program.
#[test]
fn the_key_is_not_logged_at_any_level() {
    const CHILD: &str = "SFE_TEST_LOGS_A_REQUEST";
    let body = json!({"included_scans_remaining": 1, "scan_credits": 0});
    if std::env::var_os(CHILD).is_some() {
        strata_core::logging::initialize();
        let server = Server::start(vec![ok(&body), ok(&body)]);
        let control = ureq::Agent::config_builder().proxy(None).build();
        let _ = ureq::Agent::from(control)
            .get(&server.address)
            .header("X-Control", "C".repeat(43))
            .call();
        assert!(server.client().account().is_ok());
        return;
    }
    let output = Command::new(std::env::current_exe().expect("test program"))
        .args(["--exact", "--nocapture"])
        .arg("services::sentrint::tests::the_key_is_not_logged_at_any_level")
        .env(CHILD, "1")
        .env("RUST_LOG", "trace")
        .output()
        .expect("child");
    let log = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    assert!(log.contains("CCCCCCCC"), "other requests are logged: {log}");
    assert!(!shows_key(&log), "{log}");
}
