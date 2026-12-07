// SPDX-License-Identifier: MIT

use super::*;

fn pinned(bytes: &[u8]) -> CatalogFile {
    use sha2::{Digest, Sha256};
    CatalogFile {
        file: "sample.ttf".to_owned(),
        url: "https://example.invalid/sample.ttf".to_owned(),
        size: bytes.len() as u64,
        sha256: hex::encode(Sha256::digest(bytes)),
    }
}

#[test]
fn bundled_catalog_is_valid_and_covers_every_group() {
    let fonts = parse(CATALOG).expect("bundled catalog");
    assert_eq!(catalog().len(), fonts.len());
    for group in [
        FontGroup::Interface,
        FontGroup::Monospace,
        FontGroup::Pixel,
        FontGroup::Noto,
    ] {
        assert!(fonts.iter().any(|font| font.group == group), "{group:?}");
    }
}

#[test]
fn catalog_entries_must_be_pinned_https_font_files() {
    let good = r#"
        [[fonts]]
        id = "sample"
        family = "Sample"
        group = "pixel"
        license = "OFL-1.1"
        [[fonts.files]]
        file = "sample.ttf"
        url = "https://example.invalid/sample.ttf"
        size = 10
        sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
    "#;
    assert!(parse(good).is_ok());
    for (from, to) in [
        ("https://example", "http://example"),
        ("file = \"sample.ttf\"", "file = \"../sample.ttf\""),
        ("file = \"sample.ttf\"", "file = \"sample.exe\""),
        ("size = 10", "size = 0"),
        ("size = 10", "size = 999999999999"),
        ("sha256 = \"0000", "sha256 = \"00"),
        ("id = \"sample\"", "id = \"Sample/\""),
    ] {
        let changed = good.replacen(from, to, 1);
        assert!(parse(&changed).is_err(), "{to} must be refused");
    }
}

#[test]
fn installed_needs_every_file_at_its_pinned_size() {
    let directory = tempfile::tempdir().expect("directory");
    let font = CatalogFont {
        id: "sample".to_owned(),
        family: "Sample".to_owned(),
        group: FontGroup::Pixel,
        license: "OFL-1.1".to_owned(),
        files: vec![pinned(b"0123456789")],
    };
    assert!(!is_installed(&font, directory.path()));
    fs::write(directory.path().join("sample.ttf"), b"012345").expect("short file");
    assert!(!is_installed(&font, directory.path()));
    fs::write(directory.path().join("sample.ttf"), b"0123456789").expect("whole file");
    assert!(is_installed(&font, directory.path()));
    remove(&font, directory.path()).expect("remove");
    remove(&font, directory.path()).expect("removing twice is fine");
    assert!(!is_installed(&font, directory.path()));
}
