// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::secret_service::{Answer, SecretService, Vault};

#[test]
fn luks_password_lookups_cover_gvfs_and_disks() {
    let lookups = luks_password_lookups("6E5D75A7-E4E2-4C7D-9C1C-8E5A5E5D75A7");
    assert_eq!(
        lookups,
        [
            (
                "gvfs-luks-uuid",
                "6e5d75a7-e4e2-4c7d-9c1c-8e5a5e5d75a7".into()
            ),
            ("gvfs-luks-uuid", "6e5d75a7e4e24c7d9c1c8e5a5e5d75a7".into()),
            (
                "gvfs.crypto.luks.uuid",
                "6e5d75a7-e4e2-4c7d-9c1c-8e5a5e5d75a7".into()
            ),
            (
                "gvfs.crypto.luks.uuid",
                "6e5d75a7e4e24c7d9c1c8e5a5e5d75a7".into()
            ),
        ]
    );
    assert!(luks_password_lookups("").is_empty());
    assert!(luks_password_lookups("not-a-uuid").is_empty());
    assert!(luks_password_lookups("/dev/mapper/luks").is_empty());
}

const UUID: &str = "6e5d75a7-e4e2-4c7d-9c1c-8e5a5e5d75a7";
const COMPACT: &str = "6e5d75a7e4e24c7d9c1c8e5a5e5d75a7";

/// Both spellings of the drive's password, and one of another drive.
fn saved_passwords(locked: bool) -> Vault {
    let mut vault = Vault::default();
    vault.add(&[("gvfs-luks-uuid", UUID)], "one", false);
    vault.add(&[("gvfs.crypto.luks.uuid", COMPACT)], "two", locked);
    vault.add(&[("gvfs-luks-uuid", "another")], "three", false);
    vault
}

async fn keyring(service: &SecretService) -> Keyring {
    let bus = zbus::connection::Builder::address(service.address());
    let keyring = Keyring::on(bus, SECRET_METHOD_TIMEOUT).await;
    keyring.expect("private bus")
}

fn cached(service: &SecretService, uuid: &str) -> usize {
    let found = async_io::block_on(async {
        search_cached_luks_items_on(&keyring(service).await, uuid).await
    });
    found.expect("search").len()
}

fn forget(service: &SecretService, uuid: &str) -> Result<(), ForgetCachedPasswordError> {
    async_io::block_on(async { delete_cached_luks_items_on(&keyring(service).await, uuid).await })
}

#[test]
fn every_saved_password_of_the_drive_is_found_and_forgotten() {
    let service = SecretService::start(saved_passwords(false));
    assert_eq!(cached(&service, UUID), 2);
    assert_eq!(cached(&service, "not-a-uuid"), 0);

    assert_eq!(forget(&service, "not-a-uuid"), Ok(()));
    assert_eq!(service.vault().items.len(), 3);
    assert_eq!(forget(&service, UUID), Ok(()));

    let left: Vec<_> = service.vault().items.values().cloned().collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].secret, "three");
}

#[test]
fn a_locked_password_counts_as_saved_but_nothing_is_forgotten() {
    let service = SecretService::start(saved_passwords(true));
    assert_eq!(cached(&service, UUID), 2);
    assert_eq!(
        forget(&service, UUID),
        Err(ForgetCachedPasswordError::ItemLocked)
    );
    assert_eq!(service.vault().items.len(), 3);
}

#[test]
fn a_deletion_that_asks_is_left_to_the_password_manager() {
    let mut vault = saved_passwords(false);
    vault.prompts = Some(Answer::Agree);
    let service = SecretService::start(vault);
    assert_eq!(
        forget(&service, UUID),
        Err(ForgetCachedPasswordError::NeedsConfirmation)
    );
    let vault = service.vault();
    assert_eq!((vault.items.len(), vault.prompts_shown), (3, 0));
}

#[test]
fn a_password_manager_that_does_not_answer_is_given_up_on() {
    let mut vault = saved_passwords(false);
    vault.hangs = true;
    let service = SecretService::start(vault);
    let started = std::time::Instant::now();
    assert!(matches!(
        forget(&service, UUID),
        Err(ForgetCachedPasswordError::Failed(_))
    ));
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}
