// SPDX-License-Identifier: MIT

//! A stand-in for the scan service on this computer, so that no test can reach the real one.

use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use serde_json::{Value, json};

pub(crate) const WORKSPACE: &str = "11111111-1111-4111-8111-111111111111";
pub(crate) const REPOSITORY: &str = "https://github.com/example/shop-api";

#[derive(Clone, Debug)]
pub(crate) enum Reply {
    Body(Value),
    /// A status and the service's code for it.
    Refuse(u16, &'static str),
    /// Ends the connection without an answer.
    HangUp,
}

#[derive(Default)]
struct Service {
    /// By method and path, such as `GET /account`. The last reply is repeated.
    replies: HashMap<String, VecDeque<Reply>>,
    requests: Vec<Request>,
}

#[derive(Clone, Debug)]
pub(crate) struct Request {
    /// Method and path, without the query.
    pub(crate) route: String,
    pub(crate) query: String,
    pub(crate) authorization: String,
    pub(crate) body: String,
}

pub(crate) struct ScanServer {
    address: String,
    service: Arc<Mutex<Service>>,
}

impl ScanServer {
    /// Knows an account with `scans_left` scans and one workspace without scans.
    pub(crate) fn start(scans_left: u32) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener");
        let address = format!("http://{}", listener.local_addr().expect("address"));
        let service = Arc::new(Mutex::new(Service::default()));
        let served = service.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &served);
            }
        });
        let server = Self { address, service };
        server.reply("GET /account", account(scans_left));
        let workspace = json!({ "id": WORKSPACE, "name": "Example" });
        server.reply("GET /workspaces", page(&[workspace]));
        server.reply(&scans_route("GET"), page(&[]));
        server
    }

    pub(crate) fn address(&self) -> &str {
        &self.address
    }

    pub(crate) fn reply(&self, route: &str, body: Value) {
        self.replies(route, vec![Reply::Body(body)]);
    }

    pub(crate) fn replies(&self, route: &str, replies: Vec<Reply>) {
        let mut service = lock(&self.service);
        service.replies.insert(route.to_owned(), replies.into());
    }

    pub(crate) fn requests(&self) -> Vec<Request> {
        lock(&self.service).requests.clone()
    }

    pub(crate) fn count(&self, route: &str) -> usize {
        let requests = self.requests();
        requests.iter().filter(|seen| seen.route == route).count()
    }
}

fn lock(service: &Mutex<Service>) -> MutexGuard<'_, Service> {
    service.lock().unwrap_or_else(PoisonError::into_inner)
}

fn answer(mut stream: TcpStream, service: &Mutex<Service>) {
    let Some(request) = read(&mut stream) else {
        return;
    };
    let reply = {
        let mut service = lock(service);
        let reply = match service.replies.get_mut(&request.route) {
            Some(replies) if replies.len() > 1 => replies.pop_front(),
            Some(replies) => replies.front().cloned(),
            None => None,
        };
        service.requests.push(request);
        reply
    };
    let (status, body) = match reply {
        Some(Reply::Body(body)) => (200, body),
        Some(Reply::Refuse(status, code)) => (status, json!({ "status": status, "code": code })),
        None => (404, json!({ "status": 404, "code": "not_found" })),
        Some(Reply::HangUp) => return,
    };
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all((head + &body).as_bytes());
}

fn read(stream: &mut TcpStream) -> Option<Request> {
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).ok()?;
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).ok()?;
    let header = |wanted: &str| {
        head.lines().find_map(|line| {
            let (name, value) = line.split_once(": ")?;
            name.eq_ignore_ascii_case(wanted).then(|| value.to_owned())
        })
    };
    let length = header("content-length").and_then(|length| length.parse().ok());
    let mut body = vec![0; length.unwrap_or_default()];
    stream.read_exact(&mut body).ok()?;
    let (method, address) = head.lines().next()?.split_once(' ')?;
    let address = address.trim_end_matches(" HTTP/1.1");
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    Some(Request {
        route: format!("{method} {path}"),
        query: query.to_owned(),
        authorization: header("authorization").unwrap_or_default(),
        body: String::from_utf8(body).ok()?,
    })
}

pub(crate) fn scans_route(method: &str) -> String {
    format!("{method} /workspaces/{WORKSPACE}/scans")
}

/// The identifier of a scan or a finding.
pub(crate) fn id(number: u32) -> String {
    format!("22222222-2222-4222-8222-{number:012}")
}

/// A commit's name in Git.
pub(crate) fn commit(number: u32) -> String {
    format!("{number:040x}")
}

pub(crate) fn account(scans_left: u32) -> Value {
    json!({ "included_scans_remaining": scans_left, "scan_credits": 0 })
}

pub(crate) fn page(data: &[Value]) -> Value {
    json!({ "data": data, "next_cursor": null })
}

/// Scan `number`, of the commit with the same number.
pub(crate) fn scan(number: u32, status: &str) -> Value {
    json!({
        "id": id(number), "status": status, "repo_url": REPOSITORY,
        "commit_sha": commit(number), "score": null,
        "created_at": "2026-12-24T10:00:00Z", "updated_at": "2026-12-24T10:05:00Z",
    })
}

pub(crate) fn submitted(number: u32) -> Value {
    json!({ "scan_id": id(number), "status": "pending", "reused": false })
}

pub(crate) fn report(critical: u32, low: u32) -> Value {
    json!({
        "score": 62, "grade": "C", "critical": critical, "high": 0, "medium": 0, "low": low,
        "guidance_locked": false,
    })
}

pub(crate) fn finding(number: u32, file: &str, severity: &str, message: &str) -> Value {
    json!({
        "id": id(number), "rule_id": message, "file_path": file, "line": number,
        "severity": severity, "category": "code", "message": message, "status": "open",
    })
}
