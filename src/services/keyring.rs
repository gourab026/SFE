// SPDX-License-Identifier: MIT

//! The system keyring, reached through the Secret Service that GNOME Keyring, KWallet and
//! KeePassXC offer.

use std::{collections::HashMap, time::Duration};

use zbus::{connection::Builder, zvariant::OwnedObjectPath};

mod secrets;

pub(crate) use secrets::KeyringError;

const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE_INTERFACE: &str = "org.freedesktop.Secret.Service";
const ITEM_INTERFACE: &str = "org.freedesktop.Secret.Item";

pub(crate) struct Keyring {
    connection: zbus::Connection,
}

pub(crate) struct Found {
    pub(crate) unlocked: Vec<OwnedObjectPath>,
    pub(crate) locked: Vec<OwnedObjectPath>,
}

impl Keyring {
    /// `patience` limits each call to the keyring, but not the wait for a user it asks.
    pub(crate) async fn connect(patience: Duration) -> zbus::Result<Self> {
        Self::on(Builder::session(), patience).await
    }

    /// Tests pass a private bus.
    pub(crate) async fn on(
        bus: zbus::Result<Builder<'_>>,
        patience: Duration,
    ) -> zbus::Result<Self> {
        let connection = bus?.method_timeout(patience).build().await?;
        Ok(Self { connection })
    }

    pub(crate) async fn search(&self, attributes: &HashMap<&str, &str>) -> zbus::Result<Found> {
        let service = self.proxy(SERVICE_PATH, SERVICE_INTERFACE).await?;
        let (unlocked, locked) = service.call("SearchItems", &(attributes,)).await?;
        Ok(Found { unlocked, locked })
    }

    /// Returns the prompt that must be answered before the item is gone, or `/`.
    pub(crate) async fn delete(&self, item: &OwnedObjectPath) -> zbus::Result<OwnedObjectPath> {
        let item = self.proxy(item.as_str(), ITEM_INTERFACE).await?;
        item.call("Delete", &()).await
    }

    async fn proxy<'a>(&self, path: &'a str, interface: &'a str) -> zbus::Result<zbus::Proxy<'a>> {
        zbus::Proxy::new(&self.connection, SERVICE, path, interface).await
    }
}
