// SPDX-License-Identifier: MIT

use std::{
    io::Write,
    process::{Command, Stdio},
    time::Instant,
};

use super::*;
use crate::test_support::secret_service::{
    Answer, PrivateBus, SecretService, Stopped, StoredItem, Vault,
};

const ATTRIBUTES: [(&str, &str); 2] = [("application", "sfe"), ("service", "example")];

fn with_collection() -> Vault {
    Vault {
        has_default_collection: true,
        ..Vault::default()
    }
}

/// Runs one step on a connection of its own, as the application does.
fn on<T>(address: &str, step: impl AsyncFnOnce(Keyring) -> T) -> T {
    async_io::block_on(async {
        let bus = zbus::connection::Builder::address(address);
        let keyring = Keyring::on(bus, Duration::from_secs(2)).await;
        step(keyring.expect("private bus")).await
    })
}

fn store(address: &str, secret: &str) -> Result<(), KeyringError> {
    on(address, async |keyring| {
        let attributes = HashMap::from(ATTRIBUTES);
        keyring.store("SFE example", &attributes, secret).await
    })
}

fn read(address: &str, may_ask: bool) -> Result<Option<String>, KeyringError> {
    on(address, async |keyring| {
        keyring.read(&HashMap::from(ATTRIBUTES), may_ask).await
    })
}

fn remove(address: &str) -> Result<(), KeyringError> {
    on(address, async |keyring| {
        keyring.remove(&HashMap::from(ATTRIBUTES)).await
    })
}

fn keeps_replaces_and_removes(address: &str) {
    let kept = || read(address, false).expect("read");
    assert_eq!(kept(), None);
    store(address, "first").expect("stored");
    assert_eq!(kept().as_deref(), Some("first"));
    store(address, "second").expect("replaced");
    assert_eq!(kept().as_deref(), Some("second"));
    remove(address).expect("removed");
    assert_eq!(kept(), None);
}

#[test]
fn a_secret_is_kept_replaced_and_removed() {
    let service = SecretService::start(with_collection());
    keeps_replaces_and_removes(service.address());
    store(service.address(), "kept").expect("stored");
    store(service.address(), "kept").expect("replaced");

    let vault = service.vault();
    let items: Vec<StoredItem> = vault.items.values().cloned().collect();
    let kept = StoredItem {
        label: "SFE example".to_owned(),
        attributes: ATTRIBUTES
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .into(),
        secret: "kept".to_owned(),
        locked: false,
    };
    assert_eq!(items, [kept]);
    assert_eq!(vault.prompts_shown, 0);
}

#[test]
fn storing_asks_to_unlock_or_create_the_keyring() {
    let locked = Vault {
        collection_locked: true,
        ..with_collection()
    };
    for vault in [locked, Vault::default()] {
        let service = SecretService::start(Vault {
            prompts: Some(Answer::Agree),
            ..vault
        });
        store(service.address(), "kept").expect("stored");
        let kept = read(service.address(), false).expect("read");
        assert_eq!(kept.as_deref(), Some("kept"));
        assert_eq!(service.vault().prompts_shown, 2, "for the keyring and item");
    }
}

#[test]
fn a_refused_prompt_stores_nothing() {
    let locked = Vault {
        collection_locked: true,
        ..with_collection()
    };
    for vault in [locked, with_collection(), Vault::default()] {
        let service = SecretService::start(Vault {
            prompts: Some(Answer::Dismiss),
            ..vault
        });
        let refused = store(service.address(), "kept");
        assert!(matches!(refused, Err(KeyringError::Dismissed)));
        let vault = service.vault();
        assert_eq!((vault.items.len(), vault.prompts_shown), (0, 1));
    }
}

#[test]
fn a_locked_secret_is_only_unlocked_when_asking_is_allowed() {
    let mut vault = with_collection();
    vault.add(&ATTRIBUTES, "kept", true);
    vault.prompts = Some(Answer::Dismiss);
    let service = SecretService::start(vault);
    let address = service.address();

    assert!(matches!(read(address, false), Err(KeyringError::Locked)));
    assert_eq!(service.vault().prompts_shown, 0);
    assert!(matches!(read(address, true), Err(KeyringError::Dismissed)));
    assert!(matches!(remove(address), Err(KeyringError::Dismissed)));
    assert_eq!(service.vault().items.len(), 1);

    service.vault().prompts = Some(Answer::Agree);
    let kept = read(address, true).expect("read");
    assert_eq!(kept.as_deref(), Some("kept"));
    remove(address).expect("removed");
    assert_eq!(service.vault().items.len(), 0);
}

#[test]
fn a_keyring_that_is_silent_or_missing_is_an_error() {
    let service = SecretService::start(Vault {
        hangs: true,
        ..Vault::default()
    });
    let silent = read(service.address(), true);
    assert!(matches!(silent, Err(KeyringError::Failed(_))));
    let bus = PrivateBus::start();
    let missing = store(bus.address(), "kept");
    assert!(matches!(missing, Err(KeyringError::Failed(_))));
}

/// Checks that the fake above behaves like a real keyring.
#[test]
#[ignore = "requires gnome-keyring-daemon; runs it on a private bus with a home of its own"]
fn gnome_keyring_keeps_a_secret() {
    let bus = PrivateBus::start();
    let home = tempfile::tempdir().expect("home");
    let mut daemon = Command::new("/usr/bin/gnome-keyring-daemon")
        .args(["--foreground", "--unlock", "--components=secrets"])
        .arg("--control-directory")
        .arg(home.path().join("control"))
        .env_clear()
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path().join("data"))
        .env("XDG_RUNTIME_DIR", home.path())
        .env("DBUS_SESSION_BUS_ADDRESS", bus.address())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("gnome-keyring-daemon");
    let mut password = daemon.stdin.take().expect("password input");
    let _daemon = Stopped(daemon);
    password.write_all(b"test").expect("password");
    drop(password);
    let started = Instant::now();
    while read(bus.address(), false).is_err() {
        assert!(started.elapsed() < Duration::from_secs(10), "no keyring");
        std::thread::sleep(Duration::from_millis(50));
    }

    keeps_replaces_and_removes(bus.address());
}
