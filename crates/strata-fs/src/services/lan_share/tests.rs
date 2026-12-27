// SPDX-License-Identifier: MIT

use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64},
        mpsc,
    },
    time::{Duration, Instant},
};

use super::{
    EndReason, Event, Share, ShareError,
    http::{self, Method, Request, Route},
    network::{self, Interface},
};

const TOKEN: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn only_get_and_head_with_a_proper_request_line_are_understood() {
    assert_eq!(
        http::parse(b"GET /x/ HTTP/1.1\r\nHost: a\r\n\r\n"),
        Request::Valid {
            method: Method::Get,
            target: "/x/".into()
        }
    );
    assert!(matches!(
        http::parse(b"HEAD /x/1 HTTP/1.0\r\n\r\n"),
        Request::Valid {
            method: Method::Head,
            ..
        }
    ));
    assert_eq!(
        http::parse(b"POST /x/ HTTP/1.1\r\n\r\n"),
        Request::Unsupported
    );
    assert_eq!(
        http::parse(b"GET /x/ HTTP/1.1 extra\r\n\r\n"),
        Request::Malformed
    );
    assert_eq!(http::parse(b"GET x HTTP/1.1\r\n\r\n"), Request::Malformed);
    assert_eq!(http::parse(b"GET /x/ SPDY\r\n\r\n"), Request::Malformed);
    assert_eq!(
        http::parse(b"\xff\xfe /x/ HTTP/1.1\r\n\r\n"),
        Request::Malformed
    );
}

#[test]
fn only_the_secret_page_and_its_numbered_files_are_found() {
    assert_eq!(http::route(&format!("/{TOKEN}/"), TOKEN, 2), Route::Index);
    assert_eq!(http::route(&format!("/{TOKEN}"), TOKEN, 2), Route::Index);
    assert_eq!(
        http::route(&format!("/{TOKEN}/1"), TOKEN, 2),
        Route::File(1)
    );
    for target in [
        format!("/{TOKEN}/2"),
        format!("/{TOKEN}/-1"),
        format!("/{TOKEN}/../etc/passwd"),
        format!("/{TOKEN}/1?x=1"),
        format!("/{TOKEN}/0/"),
        format!("/{TOKEN}/00000000000001"),
        format!("/{}/", &TOKEN[..31]),
        format!("/{TOKEN}0/"),
        "/".to_owned(),
        "/etc/passwd".to_owned(),
    ] {
        assert_eq!(http::route(&target, TOKEN, 2), Route::NotFound, "{target}");
    }
}

#[test]
fn a_file_name_cannot_add_headers_or_markup() {
    let header = http::disposition("a\"b\r\nSet-Cookie: x;%.txt");
    assert!(!header.contains('\r') && !header.contains('\n'));
    assert!(
        header
            .starts_with("Content-Disposition: attachment; filename=\"a_b__Set-Cookie: x__.txt\"")
    );
    assert!(header.ends_with("filename*=UTF-8''a%22b%0D%0ASet-Cookie%3A%20x%3B%25.txt"));
    let page = http::index_page(TOKEN, &[("<script>x</script>&\"'.html".into(), 5)]);
    assert!(page.contains("&lt;script&gt;x&lt;/script&gt;&amp;&quot;&#39;.html"));
    assert!(!page.contains("<script>"));
}

#[test]
fn the_secret_comparison_needs_every_byte() {
    assert!(http::same_secret(b"abcd", b"abcd"));
    assert!(!http::same_secret(b"abce", b"abcd"));
    assert!(!http::same_secret(b"abc", b"abcd"));
}

#[test]
fn only_private_networks_are_offered_and_wifi_comes_first() {
    for (address, private) in [
        ([192, 168, 1, 20], true),
        ([10, 0, 0, 5], true),
        ([172, 20, 1, 1], true),
        ([169, 254, 3, 3], true),
        ([172, 32, 0, 1], false),
        ([8, 8, 8, 8], false),
        ([100, 64, 0, 1], false),
    ] {
        assert_eq!(
            network::is_private(Ipv4Addr::from(address)),
            private,
            "{address:?}"
        );
    }
    assert!(!network::is_private_peer(IpAddr::from([127, 0, 0, 1])));
    let interface = |name: &str, address: [u8; 4]| Interface {
        name: name.into(),
        address: Ipv4Addr::from(address),
        up: true,
        loopback: false,
    };
    let interfaces = [
        interface("docker0", [172, 17, 0, 1]),
        interface("wg0", [10, 8, 0, 2]),
        interface("enp3s0", [192, 168, 1, 4]),
        interface("wlan0", [192, 168, 1, 9]),
        interface("ppp0", [100, 70, 1, 1]),
    ];
    assert_eq!(
        network::choose(&interfaces),
        Some(Ipv4Addr::from([192, 168, 1, 9]))
    );
    assert_eq!(
        network::choose(&interfaces[..2]),
        None,
        "VPNs and containers are not offered"
    );
}

fn fixture(names: &[(&str, &[u8])]) -> (tempfile::TempDir, Vec<PathBuf>) {
    let directory = tempfile::tempdir().expect("fixture");
    let paths = names
        .iter()
        .map(|(name, bytes)| {
            let path = directory.path().join(name);
            std::fs::write(&path, bytes).expect("file");
            path
        })
        .collect();
    (directory, paths)
}

fn on_loopback(paths: &[PathBuf], lifetime: Duration) -> Share {
    Share::start_on(paths, Ipv4Addr::LOCALHOST, lifetime, |_| true).expect("share")
}

fn request(share: &Share, raw: &str) -> Vec<u8> {
    let address = share.url().trim_start_matches("http://");
    let host = &address[..address.find('/').expect("path")];
    let mut stream = TcpStream::connect(host).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    stream.write_all(raw.as_bytes()).expect("send");
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    answer
}

fn path_of(share: &Share) -> String {
    let address = share.url().trim_start_matches("http://");
    address[address.find('/').expect("path")..].to_owned()
}

fn wait_for(share: &Share) -> Event {
    let started = Instant::now();
    loop {
        if let Some(event) = share.next_event() {
            return event;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "no share event");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_phone_with_the_address_gets_the_page_and_the_files_and_nothing_else() {
    let (_directory, paths) = fixture(&[("notes.txt", b"hello phone"), ("photo.jpg", b"jpeg")]);
    let share = on_loopback(&paths, super::LIFETIME);
    let secret = path_of(&share);

    let page = String::from_utf8(request(&share, &format!("GET {secret} HTTP/1.1\r\n\r\n")))
        .expect("page");
    assert!(page.starts_with("HTTP/1.1 200 OK"));
    assert!(page.contains("Content-Security-Policy: default-src 'none'"));
    assert!(page.contains("notes.txt") && page.contains("photo.jpg"));

    let file = request(&share, &format!("GET {secret}0 HTTP/1.1\r\n\r\n"));
    assert!(file.ends_with(b"\r\n\r\nhello phone"));
    assert_eq!(wait_for(&share), Event::Sent("notes.txt".into()));

    let head = request(&share, &format!("HEAD {secret}1 HTTP/1.1\r\n\r\n"));
    assert!(head.ends_with(b"\r\n\r\n"), "HEAD sends no body");
    for (raw, status) in [
        (
            "GET /0123456789abcdef0123456789abcdef/0 HTTP/1.1\r\n\r\n".to_owned(),
            "404",
        ),
        (format!("GET {secret}2 HTTP/1.1\r\n\r\n"), "404"),
        (format!("POST {secret} HTTP/1.1\r\n\r\n"), "405"),
        ("garbage\r\n\r\n".to_owned(), "400"),
    ] {
        let answer = String::from_utf8(request(&share, &raw)).expect("answer");
        assert!(
            answer.starts_with(&format!("HTTP/1.1 {status}")),
            "{raw}: {answer}"
        );
    }
    let huge = format!("GET {secret} HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(9000));
    assert!(
        request(&share, &huge).is_empty(),
        "an oversized request is dropped"
    );
}

#[test]
fn the_file_shared_is_the_one_chosen_even_if_its_name_is_swapped_later() {
    let (directory, paths) = fixture(&[("report.txt", b"chosen")]);
    let secret_file = directory.path().join("secret.txt");
    std::fs::write(&secret_file, b"not shared").expect("secret");
    let share = on_loopback(&paths, super::LIFETIME);
    std::fs::remove_file(&paths[0]).expect("remove");
    std::os::unix::fs::symlink(&secret_file, &paths[0]).expect("swap");
    let file = request(
        &share,
        &format!("GET {}0 HTTP/1.1\r\n\r\n", path_of(&share)),
    );
    assert!(file.ends_with(b"\r\n\r\nchosen"));
}

#[test]
fn a_share_of_nothing_readable_does_not_start_and_a_pipe_does_not_hang_it() {
    let directory = tempfile::tempdir().expect("fixture");
    let pipe = directory.path().join("pipe");
    rustix::fs::mkfifoat(
        rustix::fs::CWD,
        &pipe,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .expect("fifo");
    let started = Share::start_on(
        &[pipe, directory.path().join("missing")],
        Ipv4Addr::LOCALHOST,
        super::LIFETIME,
        |_| true,
    );
    assert_eq!(started.err(), Some(ShareError::NothingToSend));
}

#[test]
fn a_chosen_folder_is_offered_and_downloaded_as_one_zip() {
    let directory = tempfile::tempdir().expect("fixture");
    let photos = directory.path().join("Photos");
    std::fs::create_dir_all(photos.join("2026")).expect("folder");
    std::fs::write(photos.join("2026/beach.jpg"), b"sand").expect("file");
    let scratch = tempfile::tempdir().expect("scratch");
    let share = Share::start_with(
        std::slice::from_ref(&photos),
        super::Setup {
            address: Ipv4Addr::LOCALHOST,
            lifetime: super::LIFETIME,
            peer_allowed: |_| true,
            scratch: scratch.path().to_path_buf(),
            cancel: &AtomicBool::new(false),
        },
    )
    .expect("share");
    assert_eq!(share.file_names(), ["Photos.zip"]);
    assert_eq!(
        std::fs::read_dir(scratch.path()).expect("scratch").count(),
        0,
        "the zip has no name anyone could open"
    );
    let response = request(
        &share,
        &format!("GET {}0 HTTP/1.1\r\n\r\n", path_of(&share)),
    );
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("head")
        + 4;
    let head = String::from_utf8_lossy(&response[..split]);
    assert!(head.contains("filename=\"Photos.zip\""), "{head}");
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(response[split..].to_vec())).expect("zip");
    let mut beach = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("Photos/2026/beach.jpg").expect("entry"),
        &mut beach,
    )
    .expect("read");
    assert_eq!(beach, "sand");
}

#[test]
fn stopping_while_a_folder_is_packed_starts_nothing() {
    let directory = tempfile::tempdir().expect("fixture");
    std::fs::write(directory.path().join("a.txt"), b"a").expect("file");
    let scratch = tempfile::tempdir().expect("scratch");
    let started = Share::start_with(
        &[directory.path().to_path_buf()],
        super::Setup {
            address: Ipv4Addr::LOCALHOST,
            lifetime: super::LIFETIME,
            peer_allowed: |_| true,
            scratch: scratch.path().to_path_buf(),
            cancel: &AtomicBool::new(true),
        },
    );
    assert_eq!(started.err(), Some(ShareError::Cancelled));
}

#[test]
fn stopping_or_expiring_closes_the_address() {
    let (_directory, paths) = fixture(&[("a.txt", b"a")]);
    let mut share = on_loopback(&paths, super::LIFETIME);
    let address = share
        .url()
        .trim_start_matches("http://")
        .split('/')
        .next()
        .expect("host")
        .to_owned();
    share.stop();
    assert!(!share.is_running());
    assert_eq!(share.next_event(), Some(Event::Ended(EndReason::Stopped)));
    assert!(
        TcpStream::connect(&address).is_err(),
        "nothing listens after Stop"
    );

    let expiring = on_loopback(&paths, Duration::from_millis(200));
    assert_eq!(wait_for(&expiring), Event::Ended(EndReason::Expired));
    // The event is sent just before the worker ends.
    let expired = Instant::now();
    while expiring.is_running() && expired.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!expiring.is_running());
}

#[test]
fn peers_outside_the_private_network_are_turned_away() {
    let (_directory, paths) = fixture(&[("a.txt", b"a")]);
    let share = Share::start_on(
        &paths,
        Ipv4Addr::LOCALHOST,
        super::LIFETIME,
        network::is_private_peer,
    )
    .expect("share");
    assert!(request(&share, &format!("GET {} HTTP/1.1\r\n\r\n", path_of(&share))).is_empty());
}

#[test]
fn a_request_sent_one_byte_at_a_time_is_dropped_at_the_deadline() {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listener");
    let mut slow = TcpStream::connect(listener.local_addr().expect("address")).expect("connect");
    let (mut stream, _) = listener.accept().expect("accept");
    let sender = std::thread::spawn(move || {
        while slow.write_all(b"G").is_ok() {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let started = Instant::now();
    let head = http::read_head(&mut stream, started + Duration::from_millis(300));
    assert_eq!(head, None);
    assert!(started.elapsed() < Duration::from_secs(3));
    drop(stream);
    sender.join().expect("sender");
}

#[test]
fn a_phone_that_connects_while_the_share_stops_does_not_hold_it_open() {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listener");
    let phone = TcpStream::connect(listener.local_addr().expect("address")).expect("connect");
    let (stream, _) = listener.accept().expect("accept");
    let (events, _received) = mpsc::channel();
    let served = super::Served {
        token: TOKEN.into(),
        files: Vec::new(),
        stop: Arc::new(AtomicBool::new(true)),
        events,
        open: Mutex::new(Vec::new()),
        next_connection: AtomicU64::new(0),
    };

    let started = Instant::now();
    super::serve(stream, &served);

    assert!(started.elapsed() < super::HEAD_TIMEOUT / 2);
    drop(phone);
}

#[test]
fn one_device_cannot_take_every_connection() {
    let device = |last| IpAddr::from([192, 168, 1, last]);
    let full = [device(5); super::MAX_CONNECTIONS_PER_PEER];
    assert!(!super::has_room(full.iter().copied(), device(5)));
    assert!(super::has_room(full.iter().copied(), device(6)));
    let busy = (0..super::MAX_CONNECTIONS).map(|index| device(10 + index as u8));
    assert!(!super::has_room(busy, device(6)));
}
