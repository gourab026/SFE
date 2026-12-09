// SPDX-License-Identifier: MIT

use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, TcpStream},
    path::PathBuf,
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
fn folders_are_not_sent_and_a_share_of_nothing_does_not_start() {
    let directory = tempfile::tempdir().expect("fixture");
    let started = Share::start_on(
        &[directory.path().to_path_buf()],
        Ipv4Addr::LOCALHOST,
        super::LIFETIME,
        |_| true,
    );
    assert_eq!(started.err(), Some(ShareError::NothingToSend));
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
