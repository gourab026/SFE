// SPDX-License-Identifier: MIT

//! Keeping a secret of SFE's own.

use std::{collections::HashMap, time::Duration};

use futures_lite::{StreamExt, future};
use zbus::{OwnedObjectPath, OwnedVariant, Variant};

use super::{Found, ITEM_INTERFACE, Keyring, SERVICE_INTERFACE, SERVICE_PATH};

const COLLECTION_INTERFACE: &str = "org.freedesktop.Secret.Collection";
const PROMPT_INTERFACE: &str = "org.freedesktop.Secret.Prompt";
const NOTHING: &str = "/";
/// Long enough to look up a password. It only ends a prompt that nobody can answer.
const PROMPT_TIME_LIMIT: Duration = Duration::from_secs(300);

#[derive(Debug)]
pub(crate) enum KeyringError {
    /// The user would have to unlock it, and the caller did not want to ask.
    Locked,
    /// The user was asked and refused, or did not answer.
    Dismissed,
    Failed(zbus::Error),
}

impl From<zbus::Error> for KeyringError {
    fn from(error: zbus::Error) -> Self {
        Self::Failed(error)
    }
}

/// The session, its parameters, the value and its type.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

impl Keyring {
    /// Keeps `secret` in the default keyring and replaces the one kept under the same
    /// attributes. Attributes and label are not secret. May ask the user to unlock or
    /// create the keyring.
    pub(crate) async fn store(
        &self,
        label: &str,
        attributes: &HashMap<&str, &str>,
        secret: &str,
    ) -> Result<(), KeyringError> {
        let collection = self.default_collection().await?;
        self.unlock(&[&collection]).await?;
        let properties = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Variant::from(label)),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Variant::from(attributes.clone()),
            ),
        ]);
        let secret: Secret = (
            self.open_session().await?,
            Vec::new(),
            secret.into(),
            "text/plain".to_owned(),
        );
        let replace = true;
        let proxy = self.proxy(&collection, COLLECTION_INTERFACE).await?;
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = proxy
            .call("CreateItem", &(properties, secret, replace))
            .await?;
        self.answer(&prompt).await
    }

    /// The secret kept under `attributes`. A locked one is only unlocked when `may_ask`.
    pub(crate) async fn read(
        &self,
        attributes: &HashMap<&str, &str>,
        may_ask: bool,
    ) -> Result<Option<String>, KeyringError> {
        let Found { unlocked, locked } = self.search(attributes).await?;
        let item = match (unlocked.first(), locked.first()) {
            (Some(item), _) => item,
            (None, Some(_)) if !may_ask => return Err(KeyringError::Locked),
            (None, Some(item)) => {
                self.unlock(&[item]).await?;
                item
            }
            (None, None) => return Ok(None),
        };
        let session = self.open_session().await?;
        let item = self.proxy(item, ITEM_INTERFACE).await?;
        let (secret,): (Secret,) = item.call("GetSecret", &(session,)).await?;
        Ok(String::from_utf8(secret.2).ok())
    }

    /// Deletes everything kept under `attributes`. May ask the user.
    pub(crate) async fn remove(
        &self,
        attributes: &HashMap<&str, &str>,
    ) -> Result<(), KeyringError> {
        let Found { unlocked, locked } = self.search(attributes).await?;
        if !locked.is_empty() {
            self.unlock(&locked.iter().collect::<Vec<_>>()).await?;
        }
        for item in unlocked.iter().chain(&locked) {
            let prompt = self.delete(item).await?;
            self.answer(&prompt).await?;
        }
        Ok(())
    }

    /// A session belongs to this connection, and ends with it. The value crosses the
    /// user's own bus unencrypted, as with libsecret's fallback.
    async fn open_session(&self) -> zbus::Result<OwnedObjectPath> {
        let service = self.proxy(SERVICE_PATH, SERVICE_INTERFACE).await?;
        let (_, session): (OwnedVariant, OwnedObjectPath) = service
            .call("OpenSession", &("plain", Variant::from("")))
            .await?;
        Ok(session)
    }

    async fn default_collection(&self) -> Result<OwnedObjectPath, KeyringError> {
        let service = self.proxy(SERVICE_PATH, SERVICE_INTERFACE).await?;
        let existing: OwnedObjectPath = service.call("ReadAlias", &("default",)).await?;
        if existing.as_str() != NOTHING {
            return Ok(existing);
        }
        let label = Variant::from("Default");
        let properties = HashMap::from([("org.freedesktop.Secret.Collection.Label", label)]);
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = service
            .call("CreateCollection", &(properties, "default"))
            .await?;
        self.answer(&prompt).await?;
        let created: OwnedObjectPath = service.call("ReadAlias", &("default",)).await?;
        if created.as_str() == NOTHING {
            let missing = "the keyring has no default collection";
            return Err(zbus::Error::Failure(missing.to_owned()).into());
        }
        Ok(created)
    }

    async fn unlock(&self, objects: &[&OwnedObjectPath]) -> Result<(), KeyringError> {
        let service = self.proxy(SERVICE_PATH, SERVICE_INTERFACE).await?;
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
            service.call("Unlock", &(objects,)).await?;
        self.answer(&prompt).await
    }

    /// Shows a prompt, if there is one, and waits for the user.
    async fn answer(&self, prompt: &OwnedObjectPath) -> Result<(), KeyringError> {
        if prompt.as_str() == NOTHING {
            return Ok(());
        }
        let prompt = self.proxy(prompt, PROMPT_INTERFACE).await?;
        // Listens first: the answer can arrive before the call returns.
        let mut completed = prompt.receive_signal("Completed").await?;
        prompt.call::<_, _, ()>("Prompt", &("",)).await?;
        let gave_up = async {
            async_io::Timer::after(PROMPT_TIME_LIMIT).await;
            None
        };
        let Some(message) = future::or(completed.next(), gave_up).await else {
            let _ = prompt.call::<_, _, ()>("Dismiss", &()).await;
            return Err(KeyringError::Dismissed);
        };
        let (dismissed, _): (bool, OwnedVariant) = message.body().deserialize()?;
        if dismissed {
            return Err(KeyringError::Dismissed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
