// SPDX-License-Identifier: MIT

//! A Secret Service on a bus of its own, so that no test can reach a real keyring.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use zbus::{
    ObjectServer, OwnedObjectPath, OwnedVariant, Variant, message::Header,
    object_server::SignalEmitter,
};

const NAME: &str = "org.freedesktop.secrets";
const SERVICE: &str = "/org/freedesktop/secrets";
const COLLECTION: &str = "/org/freedesktop/secrets/collection/kept";
const NONE: &str = "/";
/// Items, sessions and prompts share one numbering; items need an object at their path.
const NUMBERS: std::ops::RangeInclusive<u32> = 1..=50;

// Without service directories the bus cannot start the desktop's own keyring.
const BUS_CONFIG: &str = r#"<!DOCTYPE busconfig PUBLIC
 "-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:path={socket}</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#;

/// A program that ends with the test.
pub(crate) struct Stopped(pub(crate) Child);

impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(crate) struct PrivateBus {
    address: String,
    _daemon: Stopped,
    _directory: tempfile::TempDir,
}

impl PrivateBus {
    pub(crate) fn start() -> Self {
        let directory = tempfile::tempdir().expect("bus directory");
        let socket = directory.path().join("bus");
        let config = directory.path().join("bus.conf");
        let text = BUS_CONFIG.replace("{socket}", socket.to_str().expect("socket path"));
        std::fs::write(&config, text).expect("bus configuration");
        let mut daemon = Command::new("dbus-daemon")
            .arg("--config-file")
            .arg(&config)
            .args(["--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("these tests need dbus-daemon for a private bus");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().expect("bus output"))
            .read_line(&mut address)
            .expect("bus address");
        let own = socket.to_str().expect("socket path");
        assert!(address.contains(own), "the private bus did not start");
        Self {
            address: address.trim().to_owned(),
            _daemon: Stopped(daemon),
            _directory: directory,
        }
    }

    pub(crate) fn address(&self) -> &str {
        &self.address
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Answer {
    Agree,
    Dismiss,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct StoredItem {
    pub(crate) label: String,
    pub(crate) attributes: HashMap<String, String>,
    pub(crate) secret: String,
    pub(crate) locked: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Vault {
    pub(crate) items: HashMap<u32, StoredItem>,
    pub(crate) has_default_collection: bool,
    pub(crate) collection_locked: bool,
    /// Whether unlocking, creating and deleting ask first, and what the user answers.
    pub(crate) prompts: Option<Answer>,
    pub(crate) prompts_shown: usize,
    /// Never answers a search.
    pub(crate) hangs: bool,
    pub(crate) sessions: HashMap<String, String>,
    pub(crate) next: u32,
}

impl Vault {
    fn number(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    pub(crate) fn add(&mut self, attributes: &[(&str, &str)], secret: &str, locked: bool) -> u32 {
        let attributes = attributes
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()));
        let item = StoredItem {
            attributes: attributes.collect(),
            secret: secret.to_owned(),
            locked,
            ..StoredItem::default()
        };
        self.put(item)
    }

    fn put(&mut self, item: StoredItem) -> u32 {
        let number = self.number();
        self.items.insert(number, item);
        number
    }

    fn apply(&mut self, change: Change) -> Variant<'static> {
        match change {
            Change::Unlock(paths) => {
                for path in &paths {
                    if path.as_str() == COLLECTION {
                        self.collection_locked = false;
                    } else if let Some(item) =
                        item_number(path).and_then(|n| self.items.get_mut(&n))
                    {
                        item.locked = false;
                    }
                }
                Variant::from(paths)
            }
            Change::CreateCollection => {
                self.has_default_collection = true;
                Variant::from(path(COLLECTION))
            }
            Change::CreateItem { item, replace } => {
                if replace {
                    self.items
                        .retain(|_, kept| kept.attributes != item.attributes);
                }
                let number = self.put(item);
                Variant::from(item_path(number))
            }
            Change::Delete(number) => {
                self.items.remove(&number);
                Variant::from("")
            }
        }
    }
}

enum Change {
    Unlock(Vec<OwnedObjectPath>),
    CreateCollection,
    CreateItem { item: StoredItem, replace: bool },
    Delete(u32),
}

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).expect("object path")
}

fn item_path(number: u32) -> OwnedObjectPath {
    path(&format!("{COLLECTION}/{number}"))
}

fn item_number(path: &OwnedObjectPath) -> Option<u32> {
    path.strip_prefix(COLLECTION)?
        .strip_prefix('/')?
        .parse()
        .ok()
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.Secret.Error")]
enum SecretError {
    #[zbus(error)]
    ZBus(zbus::Error),
    IsLocked(String),
    NoSession(String),
    NoSuchObject(String),
}

type Result<T> = std::result::Result<T, SecretError>;
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

#[derive(Clone)]
struct Shared(Arc<Mutex<Vault>>);

impl Shared {
    fn vault(&self) -> MutexGuard<'_, Vault> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes the change now and returns `/`, or leaves it to a prompt and returns that.
    async fn change(&self, server: &ObjectServer, change: Change) -> Result<OwnedObjectPath> {
        let (answer, number) = {
            let mut vault = self.vault();
            let Some(answer) = vault.prompts else {
                vault.apply(change);
                return Ok(path(NONE));
            };
            (answer, vault.number())
        };
        let prompt = path(&format!("{SERVICE}/prompt/{number}"));
        let waiting = Prompt {
            shared: self.clone(),
            answer,
            change: Some(change),
        };
        server.at(&prompt, waiting).await?;
        Ok(prompt)
    }

    /// Sessions belong to the connection that opened them.
    fn check_session(&self, session: &OwnedObjectPath, header: &Header<'_>) -> Result<()> {
        let sender = header.sender().map(|name| name.to_string());
        if self.vault().sessions.get(session.as_str()) == sender.as_ref() && sender.is_some() {
            Ok(())
        } else {
            Err(SecretError::NoSession(session.to_string()))
        }
    }
}

struct Service(Shared);

#[zbus::interface(name = "org.freedesktop.Secret.Service")]
impl Service {
    async fn open_session(
        &self,
        algorithm: &str,
        _input: Variant<'_>,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(OwnedVariant, OwnedObjectPath)> {
        assert_eq!(algorithm, "plain");
        let sender = header.sender().expect("sender").to_string();
        let mut vault = self.0.vault();
        let session = format!("{SERVICE}/session/{}", vault.number());
        vault.sessions.insert(session.clone(), sender);
        let output = Variant::from("").try_to_owned().expect("empty output");
        Ok((output, path(&session)))
    }

    async fn search_items(
        &self,
        attributes: HashMap<String, String>,
    ) -> Result<(Vec<OwnedObjectPath>, Vec<OwnedObjectPath>)> {
        if self.0.vault().hangs {
            std::future::pending::<()>().await;
        }
        let vault = self.0.vault();
        let mut found: Vec<_> = vault
            .items
            .iter()
            .filter(|(_, item)| {
                attributes
                    .iter()
                    .all(|(key, value)| item.attributes.get(key) == Some(value))
            })
            .collect();
        found.sort_by_key(|(number, _)| **number);
        let (locked, unlocked): (Vec<_>, Vec<_>) =
            found.into_iter().partition(|(_, item)| item.locked);
        let paths = |items: Vec<(&u32, &StoredItem)>| {
            items
                .into_iter()
                .map(|(number, _)| item_path(*number))
                .collect()
        };
        Ok((paths(unlocked), paths(locked)))
    }

    async fn unlock(
        &self,
        objects: Vec<OwnedObjectPath>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(Vec<OwnedObjectPath>, OwnedObjectPath)> {
        let (locked, unlocked): (Vec<_>, Vec<_>) = {
            let vault = self.0.vault();
            objects.into_iter().partition(|path| {
                item_number(path).map_or(vault.collection_locked, |number| {
                    vault.items.get(&number).is_some_and(|item| item.locked)
                })
            })
        };
        if locked.is_empty() {
            return Ok((unlocked, path(NONE)));
        }
        let prompt = self.0.change(server, Change::Unlock(locked)).await?;
        Ok((unlocked, prompt))
    }

    async fn read_alias(&self, name: &str) -> OwnedObjectPath {
        let known = name == "default" && self.0.vault().has_default_collection;
        path(if known { COLLECTION } else { NONE })
    }

    async fn create_collection(
        &self,
        _properties: HashMap<String, OwnedVariant>,
        alias: &str,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(OwnedObjectPath, OwnedObjectPath)> {
        assert_eq!(alias, "default");
        let prompt = self.0.change(server, Change::CreateCollection).await?;
        let created = if prompt.as_str() == NONE {
            COLLECTION
        } else {
            NONE
        };
        Ok((path(created), prompt))
    }
}

struct Collection(Shared);

#[zbus::interface(name = "org.freedesktop.Secret.Collection")]
impl Collection {
    async fn create_item(
        &self,
        properties: HashMap<String, OwnedVariant>,
        secret: Secret,
        replace: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(OwnedObjectPath, OwnedObjectPath)> {
        self.0.check_session(&secret.0, &header)?;
        if self.0.vault().collection_locked {
            return Err(SecretError::IsLocked(COLLECTION.to_owned()));
        }
        let (_, _, value, _) = secret;
        let mut properties = properties;
        let mut property = |name: &str| {
            properties
                .remove(&format!("org.freedesktop.Secret.Item.{name}"))
                .expect("item property")
        };
        let item = StoredItem {
            label: property("Label").try_into().expect("label"),
            attributes: property("Attributes").try_into().expect("attributes"),
            secret: String::from_utf8(value).expect("text"),
            locked: false,
        };
        let change = Change::CreateItem { item, replace };
        let prompt = self.0.change(server, change).await?;
        Ok((path(NONE), prompt))
    }
}

/// Every item, at paths below the collection's.
struct Item(Shared);

#[zbus::interface(name = "org.freedesktop.Secret.Item")]
impl Item {
    async fn get_secret(
        &self,
        session: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(Secret,)> {
        self.0.check_session(&session, &header)?;
        let (_, item) = self.find(&header)?;
        let value = item.secret.into_bytes();
        Ok(((session, Vec::new(), value, "text/plain".to_owned()),))
    }

    async fn delete(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<OwnedObjectPath> {
        let (number, _) = self.find(&header)?;
        self.0.change(server, Change::Delete(number)).await
    }
}

impl Item {
    fn find(&self, header: &Header<'_>) -> Result<(u32, StoredItem)> {
        let path = OwnedObjectPath::from(header.path().expect("path").to_owned());
        let number = item_number(&path).expect("item path");
        let item = self.0.vault().items.get(&number).cloned();
        let item = item.ok_or_else(|| SecretError::NoSuchObject(path.to_string()))?;
        if item.locked {
            return Err(SecretError::IsLocked(path.to_string()));
        }
        Ok((number, item))
    }
}

struct Prompt {
    shared: Shared,
    answer: Answer,
    change: Option<Change>,
}

#[zbus::interface(name = "org.freedesktop.Secret.Prompt")]
impl Prompt {
    /// Answers before it returns, as a quick user or a stored password can.
    async fn prompt(
        &mut self,
        _window: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        self.shared.vault().prompts_shown += 1;
        let dismissed = self.answer == Answer::Dismiss;
        let result = match self.change.take() {
            Some(change) if !dismissed => self.shared.vault().apply(change),
            _ => Variant::from(""),
        };
        Self::completed(&emitter, dismissed, result).await?;
        Ok(())
    }

    #[zbus(signal)]
    async fn completed(
        emitter: &SignalEmitter<'_>,
        dismissed: bool,
        result: Variant<'_>,
    ) -> zbus::Result<()>;
}

pub(crate) struct SecretService {
    shared: Shared,
    _connection: zbus::Connection,
    bus: PrivateBus,
}

impl SecretService {
    pub(crate) fn start(vault: Vault) -> Self {
        let bus = PrivateBus::start();
        let shared = Shared(Arc::new(Mutex::new(vault)));
        let connection = async_io::block_on(async {
            let mut builder = zbus::connection::Builder::address(bus.address())
                .serve_at(SERVICE, Service(shared.clone()))
                .serve_at(COLLECTION, Collection(shared.clone()));
            for number in NUMBERS {
                builder = builder.serve_at(item_path(number), Item(shared.clone()));
            }
            builder.name(NAME).build().await
        })
        .expect("fake Secret Service");
        Self {
            shared,
            _connection: connection,
            bus,
        }
    }

    pub(crate) fn address(&self) -> &str {
        self.bus.address()
    }

    pub(crate) fn vault(&self) -> MutexGuard<'_, Vault> {
        self.shared.vault()
    }
}
