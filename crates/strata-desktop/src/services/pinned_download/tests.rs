// SPDX-License-Identifier: MIT

use std::{fs, path::PathBuf};

use super::*;

const BYTES: &[u8] = b"pinned file bytes";

fn pin(sha256: &str) -> Pin<'_> {
    Pin {
        url: "https://example.invalid/sample",
        size: BYTES.len() as u64,
        sha256,
    }
}

fn leftover(directory: &Path) -> Vec<PathBuf> {
    fs::read_dir(directory)
        .expect("directory")
        .map(|entry| entry.expect("entry").path())
        .collect()
}

#[test]
fn only_a_file_matching_its_pin_is_kept() {
    let directory = tempfile::tempdir().expect("directory");
    let destination = directory.path().join("sample.ttf");
    let sha256 = hex::encode(Sha256::digest(BYTES));
    let cancel = DownloadCancel::default();

    let mut tampered = BYTES.to_vec();
    tampered[0] ^= 1;
    let mut longer = BYTES.to_vec();
    longer.push(0);
    for body in [tampered, longer, BYTES[..4].to_vec()] {
        let result = receive(
            body.as_slice(),
            pin(&sha256),
            &destination,
            &cancel,
            &mut |_| {},
        );
        assert!(matches!(result, Err(DownloadError::Mismatch)), "{result:?}");
        assert!(leftover(directory.path()).is_empty(), "nothing is kept");
    }

    let mut seen = 0;
    receive(BYTES, pin(&sha256), &destination, &cancel, &mut |done| {
        seen = done
    })
    .expect("matching file");
    assert_eq!(seen, BYTES.len() as u64);
    assert_eq!(fs::read(&destination).expect("kept"), BYTES);
    assert!(matches(BYTES, pin(&sha256)));
    assert!(!matches(&BYTES[1..], pin(&sha256)));
}

#[test]
fn a_cancelled_download_keeps_nothing() {
    let directory = tempfile::tempdir().expect("directory");
    let sha256 = hex::encode(Sha256::digest(BYTES));
    let cancel = DownloadCancel::default();
    cancel.cancel();
    let destination = directory.path().join("sample.ttf");
    let result = receive(BYTES, pin(&sha256), &destination, &cancel, &mut |_| {});
    assert!(
        matches!(result, Err(DownloadError::Cancelled)),
        "{result:?}"
    );
    assert!(leftover(directory.path()).is_empty());
}

#[test]
fn plain_http_is_refused_before_connecting() {
    let error = agent(&DownloadCancel::default())
        .get("http://127.0.0.1:9/font.ttf")
        .call()
        .expect_err("HTTP refused");
    assert!(
        matches!(error, ureq::Error::RequireHttpsOnly(_)),
        "{error:?}"
    );
}
