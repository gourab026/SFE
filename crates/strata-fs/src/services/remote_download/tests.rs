// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn remote_file_url_recognizes_web_urls() {
    assert_eq!(
        remote_file_url("https://example.com/report.pdf"),
        Some("https://example.com/report.pdf".to_owned())
    );
    assert_eq!(
        remote_file_url("  http://files.example.com/a/b.bin?x=1  "),
        Some("http://files.example.com/a/b.bin?x=1".to_owned())
    );
    assert_eq!(
        remote_file_url("HTTPS://EXAMPLE.COM/f.iso"),
        Some("HTTPS://EXAMPLE.COM/f.iso".to_owned())
    );
}

#[test]
fn remote_file_url_rejects_non_web_and_malformed_inputs() {
    for input in [
        "https://",
        "http:///path",
        "ftp://example.com/file",
        "file:///tmp/x",
        "/home/user/file.txt",
        "smb://server/share/f",
        "https:example.com",
        "example.com/file.pdf",
        "javascript:alert(1)",
        "https://user:pass@example.com/f",
        "https://user@example.com/f",
    ] {
        assert_eq!(remote_file_url(input), None, "{input}");
    }
}

#[test]
fn remote_file_name_uses_last_path_segment() {
    assert_eq!(
        remote_file_name("https://example.com/a/b/report.pdf"),
        Some("report.pdf".to_owned())
    );
    assert_eq!(
        remote_file_name("https://example.com/a/b/report%20final.pdf?dl=1"),
        Some("report final.pdf".to_owned())
    );
    assert_eq!(remote_file_name("https://example.com/"), None);
    assert_eq!(remote_file_name("https://example.com"), None);
    // `%2F` can't smuggle traversal out of the temp folder.
    assert_eq!(
        remote_file_name("https://example.com/..%2Fetc"),
        Some("etc".to_owned())
    );
}

#[test]
fn filename_from_disposition_prefers_filename_star() {
    assert_eq!(
        filename_from_disposition(
            "attachment; filename=\"a.txt\"; filename*=UTF-8''%E2%82%AC%20rates.txt"
        ),
        Some("€ rates.txt".to_owned())
    );
}

#[test]
fn filename_from_disposition_handles_quoted_names() {
    assert_eq!(
        filename_from_disposition("attachment; filename=\"quarterly report.pdf\""),
        Some("quarterly report.pdf".to_owned())
    );
    assert_eq!(
        filename_from_disposition("attachment; filename=plain.csv"),
        Some("plain.csv".to_owned())
    );
    assert_eq!(
        filename_from_disposition("attachment; filename=\"with;semi.txt\""),
        Some("with;semi.txt".to_owned())
    );
    assert_eq!(filename_from_disposition("attachment"), None);
}

#[test]
fn sanitize_file_name_strips_directories_and_rejects_unsafe_names() {
    assert_eq!(sanitize_file_name("/etc/passwd"), Some("passwd".to_owned()));
    assert_eq!(
        sanitize_file_name("..\\..\\evil.dll"),
        Some("evil.dll".to_owned())
    );
    assert_eq!(sanitize_file_name("."), None);
    assert_eq!(sanitize_file_name(".."), None);
    assert_eq!(sanitize_file_name("  "), None);
    assert_eq!(sanitize_file_name("a\0b"), None);
    assert_eq!(sanitize_file_name("a\nb"), None);
}

#[test]
fn truncate_name_preserves_extension_on_long_names() {
    let long = format!("{}.txt", "a".repeat(300));
    let truncated = truncate_name(&long);
    assert!(truncated.len() <= MAX_NAME_BYTES);
    assert!(truncated.ends_with(".txt"));
    assert!(truncated.starts_with('a'));

    let unicode = truncate_name(&format!("{}.txt", "€".repeat(100)));
    assert!(unicode.len() <= MAX_NAME_BYTES);
    assert!(unicode.ends_with(".txt"));

    let no_ext = truncate_name(&"b".repeat(300));
    assert_eq!(no_ext.len(), MAX_NAME_BYTES);
}

fn finished_download(url: String) -> PathBuf {
    let receiver = download_remote(url, Arc::new(AtomicBool::new(false)));
    loop {
        match receiver.recv().expect("download event") {
            RemoteDownload::Finished(path) => break path,
            RemoteDownload::Progress { .. } | RemoteDownload::Named(_) => continue,
            RemoteDownload::Failed(message) => panic!("download failed: {message}"),
        }
    }
}

#[test]
fn download_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;

    let base = crate::test_support::serve_http_once(
        b"HTTP/1.1 200 OK\r\ncontent-length: 6\r\n\r\nbinary".to_vec(),
    );
    let path = finished_download(format!("{base}/file.bin"));
    let directory = path.parent().expect("temp directory");
    let mode = |path: &Path| fs::metadata(path).expect("metadata").permissions().mode() & 0o777;
    assert_eq!(mode(directory), 0o700, "the folder lists for other users");
    assert_eq!(mode(&path), 0o600, "the file reads for other users");
    let _cleanup = fs::remove_dir_all(directory);
}

#[test]
fn download_writes_body_and_names_file_from_disposition() {
    let base = crate::test_support::serve_http_once(
        b"HTTP/1.1 200 OK\r\ncontent-length: 6\r\ncontent-disposition: attachment; filename=\"report.pdf\"\r\n\r\nbinary".to_vec(),
    );
    let path = finished_download(format!("{base}/ignored"));
    let directory = path.parent().expect("temp directory");
    assert!(
        directory
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(DOWNLOAD_PREFIX))
    );
    assert_eq!(
        path.file_name().expect("file name").to_string_lossy(),
        "report.pdf"
    );
    assert_eq!(
        fs::read_to_string(&path).expect("downloaded body"),
        "binary"
    );
    let _cleanup = fs::remove_dir_all(directory);
}

#[test]
fn download_reports_http_errors() {
    let base = crate::test_support::serve_http_once(
        b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n".to_vec(),
    );
    let receiver = download_remote(format!("{base}/missing"), Arc::new(AtomicBool::new(false)));
    let event = loop {
        match receiver.recv().expect("download event") {
            RemoteDownload::Progress { .. } | RemoteDownload::Named(_) => continue,
            event => break event,
        }
    };
    match event {
        RemoteDownload::Failed(message) => assert!(message.contains("404"), "{message}"),
        RemoteDownload::Finished(path) => panic!("expected failure, got {path:?}"),
        _ => unreachable!(),
    }
}

#[test]
fn download_honors_precancelled_flag() {
    let cancelled = Arc::new(AtomicBool::new(true));
    let receiver = download_remote("https://example.com/never".to_owned(), cancelled);
    match receiver.recv().expect("download event") {
        RemoteDownload::Failed(message) => assert!(message.contains("cancel"), "{message}"),
        RemoteDownload::Named(_)
        | RemoteDownload::Progress { .. }
        | RemoteDownload::Finished(_) => {
            panic!("cancelled download should not produce progress or a file")
        }
    }
}

#[test]
fn prune_removes_only_stale_strata_download_dirs() {
    let tmp = tempfile::tempdir().expect("temp fixture");
    let fresh_ours = tmp.path().join(format!("{DOWNLOAD_PREFIX}fresh"));
    let stale_ours = tmp.path().join(format!("{DOWNLOAD_PREFIX}stale"));
    let unrelated_dir = tmp.path().join("other-app-dir");
    let stray_file = tmp.path().join(format!("{DOWNLOAD_PREFIX}file"));
    fs::create_dir(&fresh_ours).expect("fresh dir");
    fs::create_dir(&unrelated_dir).expect("unrelated dir");
    fs::create_dir(&stale_ours).expect("stale dir");
    fs::write(stale_ours.join("body"), b"old").expect("stale body");
    let stale_time = SystemTime::now() - STALE_DOWNLOAD_AGE - Duration::from_secs(60);
    let times = fs::FileTimes::new().set_modified(stale_time);
    fs::File::open(&stale_ours)
        .expect("stale dir")
        .set_times(times)
        .expect("age fixture");
    fs::File::open(&unrelated_dir)
        .expect("unrelated dir")
        .set_times(times)
        .expect("age unrelated fixture");
    fs::write(&stray_file, b"x").expect("stray file");

    prune_stale_downloads_in(tmp.path());

    assert!(!stale_ours.exists());
    assert!(fresh_ours.exists());
    assert!(unrelated_dir.exists());
    assert!(stray_file.exists());
}

#[test]
fn download_rejects_redirects_without_requesting_the_target() {
    let target = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("target listener");
    target.set_nonblocking(true).expect("nonblocking listener");
    let target_port = target.local_addr().expect("target address").port();
    let response = format!(
        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{target_port}/private\r\ncontent-length: 0\r\n\r\n"
    );
    let base = crate::test_support::serve_http_once(response.into_bytes());
    let receiver = download_remote(format!("{base}/redirect"), Arc::new(AtomicBool::new(false)));
    let event = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("redirect rejected promptly");
    assert!(
        matches!(event, RemoteDownload::Failed(message) if message.contains("direct file URL"))
    );
    assert!(
        matches!(target.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
}

fn failure(receiver: &Receiver<RemoteDownload>) -> String {
    loop {
        match receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("download event")
        {
            RemoteDownload::Named(_) | RemoteDownload::Progress { .. } => continue,
            RemoteDownload::Failed(message) => break message,
            RemoteDownload::Finished(path) => panic!("expected failure, got {path:?}"),
        }
    }
}

#[test]
fn download_stops_at_the_limit_whether_or_not_the_size_is_announced() {
    let beyond_cap = format!("content-length: {}\r\n", MAX_DOWNLOAD_BYTES + 1);
    let little_space: fn(&Path) -> io::Result<u64> = |_| Ok(1024);
    let cases = [
        ("content-length: 2048\r\n", little_space, "not enough space"),
        ("connection: close\r\n", little_space, "not enough space"),
        (&beyond_cap, |_| Ok(MAX_DOWNLOAD_BYTES), "too large"),
    ];
    for (head, limit, expected) in cases {
        let mut response = format!("HTTP/1.1 200 OK\r\n{head}\r\n").into_bytes();
        response.extend([b'x'; 2048]);
        let base = crate::test_support::serve_http_once(response);
        let receiver = spawn_download(
            format!("{base}/large.bin"),
            Arc::new(AtomicBool::new(false)),
            TIMEOUTS,
            limit,
        );
        let message = failure(&receiver);
        assert!(message.contains(expected), "{head}: {message}");
    }
}

#[test]
fn small_downloads_still_fit_when_little_space_is_free() {
    const MIB: u64 = 1024 * 1024;
    for (free, limit) in [
        (0, 0),
        (100 * MIB, 90 * MIB),
        (8 * 1024 * MIB, MAX_DOWNLOAD_BYTES),
    ] {
        assert_eq!(limit_for(free), limit, "{free} bytes free");
    }
}

#[test]
fn a_steady_download_may_take_longer_than_the_stall_timeout() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("listener");
    let port = listener.local_addr().expect("address").port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut request = [0; 4096];
        let _ = stream.read(&mut request).expect("request");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 10\r\n\r\n")
            .expect("head");
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(200));
            stream.write_all(b"x").expect("body");
        }
    });
    let timeouts = DownloadTimeouts {
        idle: Duration::from_secs(1),
        ..TIMEOUTS
    };
    let receiver = spawn_download(
        format!("http://127.0.0.1:{port}/slow.bin"),
        Arc::new(AtomicBool::new(false)),
        timeouts,
        download_limit,
    );
    let path = loop {
        match receiver.recv().expect("download event") {
            RemoteDownload::Finished(path) => break path,
            RemoteDownload::Failed(message) => panic!("download failed: {message}"),
            _ => continue,
        }
    };
    assert_eq!(fs::read(&path).expect("body"), b"xxxxxxxxxx");
    server.join().expect("server");
    let _cleanup = fs::remove_dir_all(path.parent().expect("folder"));
}
