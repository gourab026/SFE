// SPDX-License-Identifier: MIT

//! Fonts SFE downloads only when the user asks. Every file is pinned by URL, exact size
//! and SHA-256, fetched over HTTPS only, and kept only after all three and its family
//! name check out. Files land in their own folder beside the user's font files.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde::Deserialize;

pub use super::pinned_download::{DownloadCancel, DownloadError};
use super::{
    pinned_download::{self, Pin},
    user_fonts::{self, FONT_FILE_LIMIT},
};

const CATALOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/fonts/catalog.toml"
));

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum FontGroup {
    Interface,
    Monospace,
    Pixel,
    Noto,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogFont {
    pub id: String,
    pub family: String,
    pub group: FontGroup,
    pub license: String,
    pub files: Vec<CatalogFile>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogFile {
    pub file: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    fonts: Vec<CatalogFont>,
}

impl CatalogFont {
    pub fn download_size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }
}

pub fn catalog() -> &'static [CatalogFont] {
    static FONTS: OnceLock<Vec<CatalogFont>> = OnceLock::new();
    FONTS.get_or_init(|| match parse(CATALOG) {
        Ok(fonts) => fonts,
        Err(error) => {
            tracing::error!(%error, "the bundled font catalog is invalid");
            Vec::new()
        }
    })
}

fn parse(text: &str) -> Result<Vec<CatalogFont>, String> {
    let catalog: Catalog = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut ids = Vec::new();
    for font in &catalog.fonts {
        validate(font).map_err(|error| format!("{}: {error}", font.id))?;
        if ids.contains(&font.id) {
            return Err(format!("{}: duplicate id", font.id));
        }
        ids.push(font.id.clone());
    }
    Ok(catalog.fonts)
}

fn validate(font: &CatalogFont) -> Result<(), &'static str> {
    let slug = |text: &str| {
        !text.is_empty()
            && text.chars().all(|character| {
                character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
            })
    };
    if !slug(&font.id) || font.family.trim().is_empty() || font.files.is_empty() {
        return Err("id, family and files are required");
    }
    for file in &font.files {
        let (stem, extension) = file.file.rsplit_once('.').unwrap_or_default();
        if !slug(stem) || !["ttf", "otf", "ttc"].contains(&extension) {
            return Err("file must be a plain font file name");
        }
        if !file.url.starts_with("https://") {
            return Err("url must use HTTPS");
        }
        if file.size == 0 || file.size > FONT_FILE_LIMIT {
            return Err("size is outside the font file limit");
        }
        if !pinned_download::is_sha256(&file.sha256) {
            return Err("sha256 must be 64 lowercase hex digits");
        }
    }
    Ok(())
}

pub fn directory(root: &Path) -> PathBuf {
    root.join("catalog")
}

/// Whether every file of `font` is present at its pinned size.
pub fn is_installed(font: &CatalogFont, directory: &Path) -> bool {
    font.files.iter().all(|file| {
        directory
            .join(&file.file)
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == file.size)
    })
}

/// Downloads every file of `font` into `directory`. `progress` receives the bytes done
/// and the total. On any failure the files of this font are removed again.
pub fn download(
    font: &CatalogFont,
    directory: &Path,
    cancel: &DownloadCancel,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), DownloadError> {
    fs::create_dir_all(directory)?;
    let agent = pinned_download::agent(cancel);
    let total = font.download_size();
    let mut done = 0;
    let result = font.files.iter().try_for_each(|file| {
        let pin = Pin {
            url: &file.url,
            size: file.size,
            sha256: &file.sha256,
        };
        pinned_download::fetch(
            &agent,
            pin,
            &directory.join(&file.file),
            cancel,
            &mut |bytes| {
                progress(done + bytes, total);
            },
        )?;
        done += file.size;
        has_family(&directory.join(&file.file), &font.family)
    });
    if result.is_err() {
        let _ = remove(font, directory);
    }
    result
}

fn has_family(path: &Path, family: &str) -> Result<(), DownloadError> {
    let bytes = strata_core::storage::read_untrusted(path, FONT_FILE_LIMIT)?;
    let found = user_fonts::families(&bytes)
        .is_some_and(|families| families.iter().any(|name| name == family));
    if found {
        Ok(())
    } else {
        Err(DownloadError::Mismatch)
    }
}

/// Deletes the files of `font`; files already gone are fine.
pub fn remove(font: &CatalogFont, directory: &Path) -> io::Result<()> {
    for file in &font.files {
        match fs::remove_file(directory.join(&file.file)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
