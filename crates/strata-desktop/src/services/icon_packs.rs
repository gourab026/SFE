// SPDX-License-Identifier: MIT

//! Interface icon packs SFE downloads on request. Each icon is pinned in
//! `data/icons/packs.toml`; an icon a pack does not map, or one that fails its pin when
//! loaded, keeps SFE's bundled Lucide icon.

use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde::Deserialize;

use super::pinned_download::{self, Pin};
pub use super::pinned_download::{DownloadCancel, DownloadError};

const CATALOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/icons/packs.toml"
));
const ICON_SIZE_LIMIT: u64 = 64 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IconPack {
    pub id: String,
    pub name: String,
    pub license: String,
    pub source: String,
    pub revision: String,
    pub icons: BTreeMap<String, PinnedIcon>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedIcon {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

impl PinnedIcon {
    fn pin(&self) -> Pin<'_> {
        Pin {
            url: &self.url,
            size: self.size,
            sha256: &self.sha256,
        }
    }
}

impl IconPack {
    pub fn download_size(&self) -> u64 {
        self.icons.values().map(|icon| icon.size).sum()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    packs: Vec<IconPack>,
}

pub fn packs() -> &'static [IconPack] {
    static PACKS: OnceLock<Vec<IconPack>> = OnceLock::new();
    PACKS.get_or_init(|| match parse(CATALOG) {
        Ok(packs) => packs,
        Err(error) => {
            tracing::error!(%error, "the bundled icon pack catalog is invalid");
            Vec::new()
        }
    })
}

pub fn pack(id: &str) -> Option<&'static IconPack> {
    packs().iter().find(|pack| pack.id == id)
}

fn parse(text: &str) -> Result<Vec<IconPack>, String> {
    let catalog: Catalog = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut ids = Vec::new();
    for pack in &catalog.packs {
        validate(pack).map_err(|error| format!("{}: {error}", pack.id))?;
        if ids.contains(&pack.id) {
            return Err(format!("{}: duplicate id", pack.id));
        }
        ids.push(pack.id.clone());
    }
    Ok(catalog.packs)
}

fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

fn validate(pack: &IconPack) -> Result<(), &'static str> {
    if !is_slug(&pack.id) || pack.name.trim().is_empty() || pack.icons.is_empty() {
        return Err("id, name and icons are required");
    }
    for (name, icon) in &pack.icons {
        if !is_slug(name) {
            return Err("icon names must be plain Strata icon names");
        }
        if !icon.url.starts_with("https://") {
            return Err("icon URLs must use HTTPS");
        }
        if icon.size == 0 || icon.size > ICON_SIZE_LIMIT {
            return Err("icon size is outside the limit");
        }
        if !pinned_download::is_sha256(&icon.sha256) {
            return Err("sha256 must be 64 lowercase hex digits");
        }
    }
    Ok(())
}

/// Where downloaded packs live, one folder each.
pub fn directory() -> PathBuf {
    glib::user_data_dir()
        .join(strata_core::product::DIR_NAME)
        .join("icon-packs")
}

fn icon_path(directory: &Path, pack: &IconPack, name: &str) -> PathBuf {
    directory.join(&pack.id).join(format!("{name}.svg"))
}

/// Whether every icon of `pack` is present at its pinned size.
pub fn is_installed(pack: &IconPack, directory: &Path) -> bool {
    pack.icons.iter().all(|(name, icon)| {
        icon_path(directory, pack, name)
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == icon.size)
    })
}

/// Downloads every icon of `pack`. `progress` receives the icons done and the total.
/// On any failure the pack's files are removed again.
pub fn download(
    pack: &IconPack,
    directory: &Path,
    cancel: &DownloadCancel,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), DownloadError> {
    fs::create_dir_all(directory.join(&pack.id))?;
    let agent = pinned_download::agent(cancel);
    let total = pack.icons.len();
    let result = pack
        .icons
        .iter()
        .enumerate()
        .try_for_each(|(done, (name, icon))| {
            pinned_download::fetch(
                &agent,
                icon.pin(),
                &icon_path(directory, pack, name),
                cancel,
                &mut |_| {},
            )?;
            progress(done + 1, total);
            Ok(())
        });
    if result.is_err() {
        let _ = remove(pack, directory);
    }
    result
}

/// Deletes the icons of `pack` and then its folder if nothing else is in it.
pub fn remove(pack: &IconPack, directory: &Path) -> io::Result<()> {
    for name in pack.icons.keys() {
        match fs::remove_file(icon_path(directory, pack, name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    match fs::remove_dir(directory.join(&pack.id)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        result => result,
    }
}

/// Reads the installed icons of `pack` that still match their pins, by Strata name.
pub fn load(pack: &IconPack, directory: &Path) -> HashMap<String, String> {
    pack.icons
        .iter()
        .filter_map(|(name, icon)| {
            let bytes = strata_core::storage::read_untrusted(
                &icon_path(directory, pack, name),
                ICON_SIZE_LIMIT,
            )
            .ok()?;
            if !pinned_download::matches(&bytes, icon.pin()) {
                tracing::warn!(pack = %pack.id, icon = %name, "an icon no longer matches its pin");
                return None;
            }
            Some((name.clone(), String::from_utf8(bytes).ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests;
