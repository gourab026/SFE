// SPDX-License-Identifier: MIT

use sha2::{Digest, Sha256};

use super::*;

fn sample_pack(icons: &[(&str, &[u8])]) -> IconPack {
    IconPack {
        id: "sample".to_owned(),
        name: "Sample".to_owned(),
        license: "MIT".to_owned(),
        source: "https://example.invalid".to_owned(),
        revision: "0".to_owned(),
        icons: icons
            .iter()
            .map(|(name, bytes)| {
                (
                    (*name).to_owned(),
                    PinnedIcon {
                        url: format!("https://example.invalid/{name}.svg"),
                        size: bytes.len() as u64,
                        sha256: hex::encode(Sha256::digest(bytes)),
                    },
                )
            })
            .collect(),
    }
}

#[test]
fn bundled_catalog_is_valid() {
    let parsed = parse(CATALOG).expect("bundled catalog");
    assert!(!parsed.is_empty());
    assert_eq!(packs().len(), parsed.len());
    assert!(pack("tabler").is_some());
}

#[test]
fn catalog_icons_must_be_pinned_https_files() {
    let good = r#"
        [[packs]]
        id = "sample"
        name = "Sample"
        license = "MIT"
        source = "https://example.invalid"
        revision = "0"
        [packs.icons.folder]
        url = "https://example.invalid/folder.svg"
        size = 10
        sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
    "#;
    assert!(parse(good).is_ok());
    for (from, to) in [
        ("url = \"https", "url = \"http"),
        ("[packs.icons.folder]", "[packs.icons.\"../folder\"]"),
        ("size = 10", "size = 0"),
        ("size = 10", "size = 70000"),
        ("sha256 = \"0000", "sha256 = \"00"),
        ("id = \"sample\"", "id = \"Sample\""),
    ] {
        assert!(
            parse(&good.replacen(from, to, 1)).is_err(),
            "{to} must be refused"
        );
    }
}

#[test]
fn only_icons_matching_their_pins_are_loaded() {
    let directory = tempfile::tempdir().expect("directory");
    let folder = b"<svg>folder</svg>";
    let file = b"<svg>file</svg>";
    let pack = sample_pack(&[("folder", folder), ("file", file)]);
    assert!(!is_installed(&pack, directory.path()));
    fs::create_dir_all(directory.path().join("sample")).expect("pack folder");
    fs::write(icon_path(directory.path(), &pack, "folder"), folder).expect("folder icon");
    fs::write(
        icon_path(directory.path(), &pack, "file"),
        b"<svg>fil!</svg>",
    )
    .expect("changed");
    assert!(is_installed(&pack, directory.path()), "sizes match");

    let loaded = load(&pack, directory.path());
    assert_eq!(
        loaded.get("folder").map(String::as_str),
        Some("<svg>folder</svg>")
    );
    assert!(!loaded.contains_key("file"), "a changed icon keeps Lucide");

    remove(&pack, directory.path()).expect("remove");
    assert!(!directory.path().join("sample").exists());
    remove(&pack, directory.path()).expect("removing twice is fine");
}
