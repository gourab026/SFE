// SPDX-License-Identifier: MIT

use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};

const DOMAIN: &[u8] = b"test-manifest\0";
const MANIFEST: &[u8] = b"{\"schema\":1}\n";
const CONTENTS: &[u8] = b"package contents";

fn key(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).expect("test key")
}

fn public(seed: u8) -> String {
    hex::encode(key(seed).public_key())
}

fn envelope(seeds: &[u8]) -> Value {
    let signatures: Vec<_> = seeds
        .iter()
        .map(|seed| {
            let key = key(*seed);
            json!({
                "key_id": hex::encode(digest::digest(&digest::SHA256, key.public_key().as_ref())),
                "signature": hex::encode(key.sign(&[DOMAIN, MANIFEST].concat())),
            })
        })
        .collect();
    json!({"schema": 1, "signatures": signatures})
}

fn verified(bytes: &[u8], signatures: &[u8], keys: &[String]) -> bool {
    verify_signatures(DOMAIN, bytes, signatures, keys).is_ok()
}

fn file(size: u64, sha256: String) -> SignedFile {
    SignedFile {
        name: "sfe.deb".to_owned(),
        size,
        sha256,
    }
}

fn signed_contents() -> VerifiedRelease {
    let sha256 = hex::encode(digest::digest(&digest::SHA256, CONTENTS));
    VerifiedRelease::of_file(file(CONTENTS.len() as u64, sha256)).expect("signed file")
}

#[test]
fn rotation_accepts_either_trusted_key_but_never_an_unknown_one() {
    let both = envelope(&[7, 8]).to_string();
    assert!(verified(MANIFEST, both.as_bytes(), &[public(7)]));
    assert!(verified(MANIFEST, both.as_bytes(), &[public(8)]));
    assert!(verified(MANIFEST, both.as_bytes(), &[public(9), public(8)]));
    assert!(!verified(MANIFEST, both.as_bytes(), &[public(9)]));
    assert!(!verified(MANIFEST, both.as_bytes(), &[]));
}

#[test]
fn altered_malformed_and_oversized_metadata_is_refused() {
    let keys = [public(7)];
    let good = envelope(&[7]);
    assert!(verified(MANIFEST, good.to_string().as_bytes(), &keys));

    let changed = [MANIFEST, b" "].concat();
    assert!(!verified(&changed, good.to_string().as_bytes(), &keys));
    let too_large = vec![b' '; MAX_MANIFEST_BYTES as usize + 1];
    assert!(!verified(&too_large, good.to_string().as_bytes(), &keys));

    let altered = |change: &dyn Fn(&mut Value)| {
        let mut envelope = good.clone();
        change(&mut envelope);
        envelope.to_string()
    };
    for signatures in [
        altered(&|envelope| envelope["signatures"][0]["signature"] = json!("00".repeat(64))),
        altered(&|envelope| envelope["signatures"] = json!([])),
        altered(&|envelope| envelope["schema"] = json!(2)),
        altered(&|envelope| envelope["public_key"] = json!(public(7))),
        good.to_string()
            .replacen("\"schema\":1", "\"schema\":1,\"schema\":1", 1),
        "not JSON".to_owned(),
        " ".repeat(MAX_SIGNATURES_BYTES as usize + 1),
    ] {
        assert!(!verified(MANIFEST, signatures.as_bytes(), &keys));
    }
}

#[test]
fn signed_files_need_a_bounded_size_and_a_full_checksum() {
    for (size, sha256) in [
        (0, "a".repeat(64)),
        (MAX_UPDATE_ARCHIVE_BYTES + 1, "a".repeat(64)),
        (1, "abcdef".to_owned()),
        (1, "A".repeat(64)),
    ] {
        assert!(VerifiedRelease::of_file(file(size, sha256.clone())).is_err());
    }
}

#[test]
fn only_the_signed_contents_pass_and_checking_can_be_cancelled() {
    let release = signed_contents();
    let directory = tempfile::tempdir().expect("directory");
    let package = directory.path().join("update.deb");
    for (contents, accepted) in [
        (CONTENTS, true),
        (&b"package content!"[..], false),
        (&CONTENTS[..3], false),
        (&b"package contents and more"[..], false),
    ] {
        std::fs::write(&package, contents).expect("package");
        let checked = release.verify_archive(&package, &InstallCancel::new());
        assert_eq!(checked.is_ok(), accepted, "{contents:?}");
    }
    let cancel = InstallCancel::new();
    cancel.cancel();
    assert!(matches!(
        release.verify_archive(&package, &cancel),
        Err(InstallStop::Cancelled)
    ));
}
