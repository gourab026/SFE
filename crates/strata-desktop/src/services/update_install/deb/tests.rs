// SPDX-License-Identifier: MIT

use ring::{
    digest,
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};

use super::*;

const TAG: &str = "v0.4.0";
const CONTENTS: &[u8] = b"package contents";
const FIXTURE_KEY: &str =
    include_str!("../../../../../../tests/fixtures/signed-update/public-key.hex");

struct Signer(Ed25519KeyPair);

impl Signer {
    fn new() -> Self {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).expect("key");
        Self(Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("key pair"))
    }

    fn keys(&self) -> Vec<String> {
        vec![hex::encode(self.0.public_key())]
    }

    fn sign(&self, domain: &[u8], manifest: &str) -> String {
        let key_id = hex::encode(digest::digest(
            &digest::SHA256,
            self.0.public_key().as_ref(),
        ));
        let signature = hex::encode(self.0.sign(&[domain, manifest.as_bytes()].concat()));
        format!(
            r#"{{"schema":1,"signatures":[{{"key_id":"{key_id}","signature":"{signature}"}}]}}"#
        )
    }
}

fn manifest_for(repository: &str, tag: &str, name: &str, contents: &[u8]) -> String {
    let sha256 = hex::encode(digest::digest(&digest::SHA256, contents));
    format!(
        r#"{{"schema":1,"repository":"{repository}","tag":"{tag}","packages":[{{"name":"{name}","size":{},"sha256":"{sha256}"}}]}}"#,
        contents.len()
    )
}

fn version(value: &str) -> Version {
    Version::parse(value).expect("version")
}

/// A download directory as the unprivileged half leaves it.
fn downloaded(signer: &Signer, domain: &[u8], manifest: &str) -> tempfile::TempDir {
    let directory = tempfile::tempdir().expect("download");
    for (name, contents) in [
        (MANIFEST_NAME, manifest.as_bytes()),
        (SIGNATURES_NAME, signer.sign(domain, manifest).as_bytes()),
        (PACKAGE_FILE, CONTENTS),
    ] {
        fs::write(directory.path().join(name), contents).expect("file");
    }
    directory
}

fn stage(signer: &Signer, source: &Path, installed: &str) -> Result<PathBuf, String> {
    let staging = tempfile::tempdir().expect("staging").keep();
    stage_verified(TAG, source, &staging, &signer.keys(), &version(installed))
}

#[test]
fn a_signed_newer_package_is_staged_as_a_private_copy() {
    let signer = Signer::new();
    let manifest = manifest_for(REPOSITORY, TAG, &package_name("0.4.0"), CONTENTS);
    let source = downloaded(&signer, DOMAIN, &manifest);
    let staged = stage(&signer, source.path(), "0.3.0").expect("staged");
    fs::write(source.path().join(PACKAGE_FILE), b"swapped afterwards").expect("swap");
    assert_eq!(fs::read(staged).expect("copy"), CONTENTS);
}

#[test]
fn unsigned_foreign_and_altered_packages_are_refused() {
    let signer = Signer::new();
    let name = package_name("0.4.0");
    let good = manifest_for(REPOSITORY, TAG, &name, CONTENTS);
    for (what, domain, manifest) in [
        (
            "another protocol's signature",
            &b"strata-update-manifest-v1\0"[..],
            good.clone(),
        ),
        (
            "another repository",
            DOMAIN,
            manifest_for("lgse/strata", TAG, &name, CONTENTS),
        ),
        (
            "another release",
            DOMAIN,
            manifest_for(REPOSITORY, "v0.3.9", &name, CONTENTS),
        ),
        (
            "another package",
            DOMAIN,
            manifest_for(REPOSITORY, TAG, "other.deb", CONTENTS),
        ),
        (
            "other contents",
            DOMAIN,
            manifest_for(REPOSITORY, TAG, &name, b"package content!"),
        ),
        (
            "a longer file",
            DOMAIN,
            manifest_for(REPOSITORY, TAG, &name, b"package"),
        ),
        (
            "an empty file",
            DOMAIN,
            manifest_for(REPOSITORY, TAG, &name, b""),
        ),
    ] {
        let source = downloaded(&signer, domain, &manifest);
        assert!(stage(&signer, source.path(), "0.3.0").is_err(), "{what}");
    }
    let source = downloaded(&Signer::new(), DOMAIN, &good);
    assert!(
        stage(&signer, source.path(), "0.3.0").is_err(),
        "unknown key"
    );
}

#[test]
fn downgrades_and_reinstalls_are_refused() {
    let signer = Signer::new();
    let manifest = manifest_for(REPOSITORY, TAG, &package_name("0.4.0"), CONTENTS);
    let source = downloaded(&signer, DOMAIN, &manifest);
    for installed in ["0.4.0", "0.5.0"] {
        assert!(
            stage(&signer, source.path(), installed).is_err(),
            "{installed}"
        );
    }
}

#[test]
fn links_and_pipes_are_never_opened_as_root() {
    let signer = Signer::new();
    let manifest = manifest_for(REPOSITORY, TAG, &package_name("0.4.0"), CONTENTS);
    for name in [MANIFEST_NAME, SIGNATURES_NAME, PACKAGE_FILE] {
        let source = downloaded(&signer, DOMAIN, &manifest);
        let path = source.path().join(name);
        let moved = source.path().join("moved");
        fs::rename(&path, &moved).expect("move");
        std::os::unix::fs::symlink(&moved, &path).expect("link");
        assert!(
            stage(&signer, source.path(), "0.3.0").is_err(),
            "link {name}"
        );
        fs::remove_file(&path).expect("unlink");
        rustix::fs::mkfifoat(rustix::fs::CWD, &path, rustix::fs::Mode::RUSR).expect("pipe");
        assert!(
            stage(&signer, source.path(), "0.3.0").is_err(),
            "pipe {name}"
        );
    }
}

#[test]
fn downloads_come_only_from_the_releases_own_address() {
    let name = package_name("0.4.0");
    let url = format!("https://github.com/gourab026/SFE/releases/download/{TAG}/{name}");
    let request = |tag: &str, asset_name: &str, advertised_url: &str| InstallRequest {
        tag: tag.into(),
        asset_name: asset_name.into(),
        advertised_url: advertised_url.into(),
    };
    assert_eq!(package_url(&request(TAG, &name, &url)), Ok(url.clone()));
    for wrong in [
        request("v0.4.0/../v0.1.0", &name, &url),
        request("0.4.0", &name, &url),
        request(TAG, "strata.deb", &url),
        request(TAG, &name, "https://example.org/sfe.deb"),
    ] {
        assert!(package_url(&wrong).is_err(), "{wrong:?}");
    }
}

#[test]
fn only_the_packaged_copy_may_update_itself() {
    for (output, owned) in [
        ("sfe: /usr/bin/sfe\n", true),
        ("other, sfe:amd64: /usr/bin/sfe\n", true),
        ("sfe-tools: /usr/bin/sfe\n", false),
        ("sfe: /usr/bin/sfe-helper\n", false),
        ("", false),
    ] {
        assert_eq!(owned_by_package(output.as_bytes()), owned, "{output:?}");
    }
}

#[test]
fn a_dismissed_password_prompt_cancels_instead_of_failing() {
    assert!(privileged_result(Some(0), b"").is_ok());
    assert!(matches!(
        privileged_result(Some(DISMISSED), b"Request dismissed"),
        Err(InstallStop::Cancelled)
    ));
    for (code, stderr, expected) in [
        (Some(DENIED), "Not authorized", "administrator"),
        (
            Some(1),
            "W: note\nE: broken package\nN: Download is performed unsandboxed\n",
            "E: broken package",
        ),
        (None, "", "package manager"),
    ] {
        let Err(InstallStop::Failed(message)) = privileged_result(code, stderr.as_bytes()) else {
            panic!("{code:?} fails");
        };
        assert!(message.contains(expected), "{message:?}");
    }
}

#[test]
fn a_manifest_signed_by_the_release_script_is_verified() {
    const FIXTURE: &[u8] =
        include_bytes!("../../../../../../tests/fixtures/signed-update/sfe-update-manifest.json");
    const SIGNATURES: &[u8] = include_bytes!(
        "../../../../../../tests/fixtures/signed-update/sfe-update-manifest.signatures.json"
    );
    let keys = [FIXTURE_KEY.trim().to_owned()];
    let release = authenticate(FIXTURE, SIGNATURES, TAG, &keys).expect("OpenSSL interoperability");
    assert_eq!(release.archive_size(), CONTENTS.len() as u64);
    assert!(authenticate(FIXTURE, SIGNATURES, TAG, &trusted_keys().expect("keys")).is_err());
}

#[test]
fn signed_manifests_with_repeated_or_unknown_fields_are_refused() {
    let signer = Signer::new();
    let good = manifest_for(REPOSITORY, TAG, &package_name("0.4.0"), CONTENTS);
    let check = |manifest: &str| {
        let signatures = signer.sign(DOMAIN, manifest);
        authenticate(
            manifest.as_bytes(),
            signatures.as_bytes(),
            TAG,
            &signer.keys(),
        )
    };
    assert!(check(&good).is_ok());
    for replacement in [
        r#""schema":1,"schema":1"#,
        r#""schema":1,"unknown":true"#,
        r#""schema":2"#,
    ] {
        let manifest = good.replacen(r#""schema":1"#, replacement, 1);
        assert!(check(&manifest).is_err(), "{replacement}");
    }
}

#[test]
fn the_built_in_key_is_usable_and_is_not_the_test_key() {
    let keys = trusted_keys().expect("keys");
    assert!(!keys.is_empty());
    assert!(!keys.iter().any(|key| key == FIXTURE_KEY.trim()));
    for key in keys {
        assert_eq!(hex::decode(key).expect("hex").len(), 32);
    }
}
