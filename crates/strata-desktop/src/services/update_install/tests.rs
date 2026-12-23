// SPDX-License-Identifier: MIT

use std::{
    fs,
    io::{Read as _, Write as _},
    net::TcpListener,
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

use super::{
    InstallCancel, InstallStop, UpdateInstall, download::DownloadTimeouts,
    download_to_file_bounded, download_to_file_with, manifest, read_metadata_body,
};

struct StubServer {
    url: String,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl StubServer {
    fn serving(headers: String, body: Vec<u8>) -> Self {
        let listener =
            std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback stub server");
        let url = format!(
            "http://{}/update.deb",
            listener.local_addr().expect("stub server address")
        );
        let handle = std::thread::spawn(move || {
            let Ok((mut stream, _peer)) = listener.accept() else {
                return;
            };
            use std::io::{Read, Write};
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .expect("request timeout");
            let mut request = Vec::new();
            let mut buffer = [0_u8; 1024];
            while !request.windows(4).any(|bytes| bytes == b"\r\n\r\n") {
                let count = stream.read(&mut buffer).expect("read request");
                assert!(
                    count > 0 && request.len() + count <= 8192,
                    "complete bounded HTTP request"
                );
                request.extend_from_slice(&buffer[..count]);
            }
            let _written = stream.write_all(headers.as_bytes());
            let _written = stream.write_all(&body);
            let _flushed = stream.flush();
        });
        Self {
            url,
            handle: Some(handle),
        }
    }

    fn with_body(body: Vec<u8>) -> Self {
        let headers = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        Self::serving(headers, body)
    }

    fn claiming(length: u64) -> Self {
        let headers =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
        Self::serving(headers, Vec::new())
    }
}

impl Drop for StubServer {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _joined = handle.join();
        }
    }
}

fn download(
    server: &StubServer,
    destination: &Path,
    limit: u64,
    cancel: &InstallCancel,
) -> Result<(), String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let outcome = download_to_file_bounded(&server.url, destination, limit, cancel, &sender);
    drop(sender);
    let _drained: Vec<_> = receiver.into_iter().collect();
    match outcome {
        Ok(()) => Ok(()),
        Err(InstallStop::Cancelled) => Err("cancelled".to_owned()),
        Err(InstallStop::Failed(message)) => Err(message),
    }
}

#[test]
fn missing_signed_metadata_offers_manual_installation() {
    let server = StubServer::serving(
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
        Vec::new(),
    );
    let result = super::fetch_update_metadata(&server.url, 8192, &InstallCancel::new());
    assert!(
        matches!(result, Err(InstallStop::Failed(message)) if message.contains("no signed update manifest") && message.contains("manually"))
    );
}

#[test]
fn signed_metadata_download_keeps_the_exact_published_bytes() {
    let body = b"{ \"schema\": 1 }\n";
    let server = StubServer::with_body(body.to_vec());
    assert_eq!(
        super::fetch_update_metadata(&server.url, body.len() as u64, &InstallCancel::new())
            .expect("metadata download"),
        body
    );
}

#[test]
fn a_download_within_the_ceiling_is_written_to_disk() {
    let dir = tempfile::tempdir().expect("download directory");
    let destination = dir.path().join("update.deb");
    let server = StubServer::with_body(vec![b'x'; 2048]);

    download(&server, &destination, 4096, &InstallCancel::new()).expect("download should succeed");

    assert_eq!(
        fs::metadata(&destination).expect("downloaded file").len(),
        2048
    );
}

#[test]
fn a_download_advertising_more_than_the_ceiling_is_refused() {
    let dir = tempfile::tempdir().expect("download directory");
    let destination = dir.path().join("update.deb");
    let server = StubServer::claiming(64 * 1024);

    let error = download(&server, &destination, 4096, &InstallCancel::new())
        .expect_err("an oversized content-length must be refused");

    assert!(
        error.contains("larger than expected"),
        "unexpected: {error}"
    );
    assert!(!destination.exists());
}

#[test]
fn a_download_that_streams_past_the_ceiling_is_stopped() {
    let dir = tempfile::tempdir().expect("download directory");
    let destination = dir.path().join("update.deb");
    let server = StubServer::serving(
        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_owned(),
        vec![b'x'; 64 * 1024],
    );

    let error = download(&server, &destination, 4096, &InstallCancel::new())
        .expect_err("an oversized stream must be stopped");

    assert!(
        error.contains("larger than expected"),
        "unexpected: {error}"
    );
    assert!(
        fs::metadata(&destination).expect("partial file").len() <= 4096 + 64 * 1024,
        "the partial download should not have been allowed to run away"
    );
}

#[test]
fn a_cancelled_download_stops_without_reporting_a_failure() {
    let dir = tempfile::tempdir().expect("download directory");
    let destination = dir.path().join("update.deb");
    let server = StubServer::with_body(vec![b'x'; 2048]);
    let cancel = InstallCancel::new();
    cancel.cancel();

    let error = download(&server, &destination, 4096, &cancel).expect_err("cancel must stop");

    assert_eq!(error, "cancelled");
}

struct TrickleServer {
    url: String,
    _release: mpsc::Sender<()>,
}

/// Keep the connection open after sending to distinguish a stall from early EOF.
fn serve_trickle(
    content_length: Option<usize>,
    chunks: Vec<Vec<u8>>,
    gap: Duration,
) -> TrickleServer {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("loopback listener");
    let port = listener.local_addr().expect("listener address").port();
    let (release, released) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut head = Vec::new();
        let mut buffer = [0_u8; 1024];
        while !head.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => head.extend_from_slice(&buffer[..count]),
            }
        }
        if let Some(length) = content_length {
            let head =
                format!("HTTP/1.1 200 OK\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n");
            if stream.write_all(head.as_bytes()).is_err() {
                return;
            }
            for chunk in chunks {
                std::thread::sleep(gap);
                if stream.write_all(&chunk).is_err() {
                    return;
                }
            }
        }
        let _released = released.recv_timeout(Duration::from_secs(10));
    });
    TrickleServer {
        url: format!("http://127.0.0.1:{port}/update.deb"),
        _release: release,
    }
}

fn chunks(count: usize, size: usize) -> Vec<Vec<u8>> {
    (0..count).map(|index| vec![index as u8; size]).collect()
}

fn short_timeouts(idle: Duration) -> DownloadTimeouts {
    DownloadTimeouts {
        connect: Duration::from_secs(2),
        response: Duration::from_secs(2),
        idle,
    }
}

struct TimedDownload {
    result: Result<(), String>,
    elapsed: Duration,
    finished: Instant,
    bytes: Vec<u8>,
}

fn timed_download(
    server: &TrickleServer,
    timeouts: DownloadTimeouts,
    cancel: &InstallCancel,
    on_progress: impl FnMut(UpdateInstall) + Send + 'static,
) -> TimedDownload {
    let dir = tempfile::tempdir().expect("download directory");
    let destination = dir.path().join("update.deb");
    let (progress, events) = mpsc::channel();
    let observer = std::thread::spawn(move || events.into_iter().for_each(on_progress));
    let started = Instant::now();
    let result = download_to_file_with(
        &server.url,
        &destination,
        64 * 1024 * 1024,
        cancel,
        &progress,
        timeouts,
    );
    let finished = Instant::now();
    drop(progress);
    observer.join().expect("progress observer");
    TimedDownload {
        result: result.map_err(|stop| match stop {
            InstallStop::Cancelled => "cancelled".to_owned(),
            InstallStop::Failed(message) => message,
        }),
        elapsed: finished - started,
        finished,
        bytes: fs::read(&destination).unwrap_or_default(),
    }
}

#[test]
fn download_keeps_waiting_through_gaps_shorter_than_the_idle_limit() {
    // Each gap outlasts one cancel poll, so a wait spans several polls, and
    // the whole transfer takes twice the idle limit: there is no total cap.
    let body = chunks(4, 4096);
    let server = serve_trickle(Some(4 * 4096), body.clone(), Duration::from_millis(1500));
    let idle = Duration::from_secs(3);

    let download = timed_download(&server, short_timeouts(idle), &InstallCancel::new(), drop);

    assert_eq!(download.result, Ok(()));
    assert!(download.elapsed > idle * 2, "{:?}", download.elapsed);
    assert_eq!(download.bytes, body.concat());
}

#[test]
fn download_fails_when_the_body_stalls() {
    let server = serve_trickle(Some(4 * 4096), chunks(1, 4096), Duration::ZERO);
    let idle = Duration::from_millis(1500);

    let download = timed_download(&server, short_timeouts(idle), &InstallCancel::new(), drop);

    let error = download.result.expect_err("a stalled body must fail");
    assert_eq!(
        error,
        "The download stalled — check your connection and try again"
    );
    assert!(download.elapsed >= idle, "{:?}", download.elapsed);
    assert!(
        download.elapsed < Duration::from_secs(5),
        "{:?}",
        download.elapsed
    );
}

#[test]
fn download_fails_when_headers_never_arrive() {
    let server = serve_trickle(None, Vec::new(), Duration::ZERO);
    // Longer than the test's bound, so only the idle limit can end the wait.
    let timeouts = DownloadTimeouts {
        response: Duration::from_secs(10),
        ..short_timeouts(Duration::from_millis(1500))
    };

    let download = timed_download(&server, timeouts, &InstallCancel::new(), drop);

    let error = download.result.expect_err("a silent server must fail");
    assert_eq!(
        error,
        "The download stalled — check your connection and try again"
    );
    assert!(
        download.elapsed < Duration::from_secs(5),
        "{:?}",
        download.elapsed
    );
}

#[test]
fn cancel_stops_a_stalled_download_without_waiting_for_the_idle_limit() {
    let server = serve_trickle(Some(4 * 4096), chunks(1, 4096), Duration::ZERO);
    let cancel = InstallCancel::new();
    let (cancelled_at, cancelled) = mpsc::channel();
    let canceller = cancel.clone();
    let mut requested = false;

    let download = timed_download(
        &server,
        short_timeouts(Duration::from_secs(20)),
        &cancel,
        move |event| {
            if !requested
                && matches!(event, UpdateInstall::Downloading { downloaded, .. } if downloaded > 0)
            {
                requested = true;
                std::thread::sleep(Duration::from_millis(300));
                let _sent = cancelled_at.send(Instant::now());
                canceller.cancel();
            }
        },
    );

    let cancelled_at = cancelled.recv().expect("the download made progress first");
    assert_eq!(download.result, Err("cancelled".to_owned()));
    let stopped = download.finished.saturating_duration_since(cancelled_at);
    assert!(stopped < Duration::from_secs(3), "{stopped:?}");
}

#[test]
fn cancel_stops_a_silent_metadata_fetch_without_waiting_for_a_timeout() {
    let server = serve_trickle(None, Vec::new(), Duration::ZERO);
    let cancel = InstallCancel::new();
    let canceller = cancel.clone();
    let cancelled_at = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        canceller.cancel();
        Instant::now()
    });

    let result = super::fetch_update_metadata(&server.url, 8192, &cancel);

    let stopped = Instant::now().saturating_duration_since(cancelled_at.join().expect("canceller"));
    assert!(matches!(result, Err(InstallStop::Cancelled)), "{result:?}");
    assert!(stopped < Duration::from_secs(3), "{stopped:?}");
}

#[test]
fn metadata_rejects_both_advertised_and_streamed_overflow() {
    for limit in [manifest::MAX_MANIFEST_BYTES, manifest::MAX_SIGNATURES_BYTES] {
        for advertised in [false, true] {
            let mut builder = ureq::http::Response::builder();
            if advertised {
                builder = builder.header("content-length", limit + 1);
            }
            let data = if advertised {
                Vec::new()
            } else {
                vec![b'a'; limit as usize + 1]
            };
            let mut response = builder
                .body(ureq::Body::builder().data(data))
                .expect("metadata response");
            assert!(read_metadata_body(&mut response, limit, &InstallCancel::new()).is_err());
        }
    }
}

#[test]
fn metadata_cancellation_does_not_report_a_signature_error() {
    let mut response = ureq::http::Response::new(ureq::Body::builder().data(b"metadata".to_vec()));
    let cancel = InstallCancel::new();
    cancel.cancel();
    assert!(matches!(
        read_metadata_body(&mut response, 32, &cancel),
        Err(InstallStop::Cancelled)
    ));
}

#[test]
fn cancel_and_commit_exclude_each_other_in_either_order() {
    let cancelled = InstallCancel::new();
    assert!(cancelled.cancel());
    assert!(
        cancelled.cancel(),
        "a repeated cancel still stops the install"
    );
    assert!(
        !cancelled.try_commit(),
        "a cancelled install must not commit"
    );
    assert!(cancelled.is_cancelled());

    let committed = InstallCancel::new();
    assert!(committed.try_commit());
    assert!(
        !committed.cancel(),
        "a committed install cannot be cancelled"
    );
    assert!(!committed.is_cancelled());
    assert!(committed.try_commit());
}
