// SPDX-License-Identifier: MIT

//! The connected account and its key, which only the system keyring keeps.

use std::{collections::HashMap, time::Duration};

use gtk::gio;

use super::{change_saved, era, hub, notify_changed, start_era, trouble::Trouble, watch};
use crate::services::{
    keyring::{Keyring, KeyringError},
    sentrint::{ApiKey, Client, Saved, SavedAccount},
};

/// For each answer of the keyring, but not for a user it asks.
const PATIENCE: Duration = Duration::from_secs(5);

fn attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([
        ("application", strata_core::product::APPLICATION_ID),
        ("service", "sentrint"),
    ])
}

#[cfg(not(test))]
async fn keyring() -> zbus::Result<Keyring> {
    Keyring::connect(PATIENCE).await
}

#[cfg(not(test))]
fn client_for(key: &ApiKey) -> Client {
    Client::new(key)
}

#[cfg(test)]
pub(super) use fake::{client_for, keyring, use_fakes};

/// The client for the connected account. The key is read once and then stays in memory
/// until the account or the setting changes.
pub(super) async fn client(may_ask: bool) -> Result<Client, Trouble> {
    if let Some(client) = hub(|hub| hub.client.borrow().clone()) {
        return Ok(client);
    }
    let asked = era().ok_or(Trouble::Outdated)?;
    let key = read_key(may_ask).await;
    if era() != Some(asked) {
        return Err(Trouble::Outdated);
    }
    match key {
        Ok(key) => {
            let client = client_for(&key);
            hub(|hub| {
                hub.client.replace(Some(client.clone()));
                hub.key_trouble.take();
            });
            Ok(client)
        }
        Err(trouble) => {
            report(trouble);
            Err(trouble)
        }
    }
}

async fn read_key(may_ask: bool) -> Result<ApiKey, Trouble> {
    let keyring = keyring().await.map_err(KeyringError::from)?;
    let key = keyring.read(&attributes(), may_ask).await?;
    key.as_deref()
        .and_then(ApiKey::parse)
        .ok_or(Trouble::KeyStopped)
}

/// Shows on every project and in Settings that the key cannot be used.
pub(super) fn report(trouble: Trouble) {
    hub(|hub| {
        hub.client.take();
        hub.key_trouble.set(Some(trouble));
    });
    notify_changed();
}

/// Tries a pasted key and keeps it once the service has accepted it.
pub(super) async fn connect(text: &str) -> Result<(), Trouble> {
    let asked = era().ok_or(Trouble::Outdated)?;
    let key = ApiKey::parse(text).ok_or(Trouble::NotAKey)?;
    let client = client_for(&key);
    let asking = client.clone();
    let account = gio::spawn_blocking(move || asking.account())
        .await
        .map_err(|_| Trouble::Unreadable)??;
    if era() != Some(asked) {
        return Err(Trouble::Outdated);
    }
    let keyring = keyring().await.map_err(KeyringError::from)?;
    let label = crate::i18n::tr("Sentrint key for SFE");
    keyring.store(&label, &attributes(), key.secret()).await?;
    if era() != Some(asked) {
        return Err(Trouble::Outdated);
    }
    start_era();
    hub(|hub| hub.client.replace(Some(client)));
    change_saved(|saved| {
        saved.account = Some(SavedAccount {
            scans_left: account.scans_left(),
        });
    });
    watch::resume();
    Ok(())
}

/// Deletes the key, and with it all that SFE knows of the account's scans.
pub(super) async fn disconnect() -> Result<(), Trouble> {
    let keyring = keyring().await.map_err(KeyringError::from)?;
    keyring.remove(&attributes()).await?;
    if era().is_some() {
        start_era();
        change_saved(|saved| *saved = Saved::default());
    }
    Ok(())
}

/// Stands in for the desktop's keyring and the service. Without it a test fails here.
#[cfg(test)]
mod fake {
    use super::*;

    thread_local! {
        static ADDRESSES: std::cell::RefCell<Option<(String, String)>> =
            const { std::cell::RefCell::new(None) };
    }

    pub(in crate::ui::security_scan) fn use_fakes(bus: &str, server: &str) {
        ADDRESSES.with(|addresses| {
            addresses.replace(Some((bus.to_owned(), server.to_owned())));
        });
    }

    fn addresses() -> (String, String) {
        ADDRESSES
            .with(|addresses| addresses.borrow().clone())
            .expect("a test must not reach the real keyring or service")
    }

    pub(in crate::ui::security_scan) async fn keyring() -> zbus::Result<Keyring> {
        let (bus, _) = addresses();
        Keyring::on(
            zbus::connection::Builder::address(bus.as_str()),
            super::PATIENCE,
        )
        .await
    }

    pub(in crate::ui::security_scan) fn client_for(key: &ApiKey) -> Client {
        Client::for_test(key, &addresses().1)
    }
}
