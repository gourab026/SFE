// SPDX-License-Identifier: MIT

//! Theme files moved in and out of SFE. An imported file is untrusted: it is read
//! with a size cap, parsed, and saved through the same validation as the editor.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::glib;

use super::{ThemeManager, ThemeTokens};

const IMPORT_LIMIT: u64 = 64 * 1024;

impl ThemeManager {
    /// Adds the theme in `path` as a new custom theme and selects it. An existing
    /// custom theme is never replaced; the import takes a free name instead.
    pub fn import_theme(
        self: &Rc<Self>,
        path: PathBuf,
        done: impl FnOnce(io::Result<String>) + 'static,
    ) {
        let read = crate::storage::writer::run(move || read_theme_file(&path));
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let read = read
                .await
                .unwrap_or_else(|_| Err(io::Error::from_raw_os_error(libc::ECANCELED)));
            match (read, weak.upgrade()) {
                (Ok(tokens), Some(manager)) => manager.save_custom_theme(tokens, done),
                (Err(error), _) => done(Err(error)),
                (Ok(_), None) => {}
            }
        });
    }

    /// Writes the current theme's colors to `path`.
    pub fn export_theme(&self, path: PathBuf, done: impl FnOnce(io::Result<()>) + 'static) {
        let tokens = self.appearance_tokens();
        let written = crate::storage::writer::run(move || {
            let text = toml::to_string_pretty(&tokens).map_err(io::Error::other)?;
            crate::storage::atomic_write(&path, text.as_bytes())
        });
        glib::MainContext::default().spawn_local(async move {
            done(
                written
                    .await
                    .unwrap_or_else(|_| Err(io::Error::from_raw_os_error(libc::ECANCELED))),
            );
        });
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Reads a regular, UTF-8 file of at most `limit` bytes; anything else fails with
/// `unreadable` or `too_large`, which are catalog keys.
pub(super) fn read_untrusted_text(
    path: &Path,
    limit: u64,
    unreadable: &'static str,
    too_large: &'static str,
) -> io::Result<String> {
    // Non-blocking, so a named pipe cannot stall the open.
    let file: File = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid(unreadable));
    }
    let mut text = String::new();
    file.take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|_| invalid(unreadable))?;
    if text.len() as u64 > limit {
        return Err(invalid(too_large));
    }
    Ok(text)
}

fn read_theme_file(path: &Path) -> io::Result<ThemeTokens> {
    let text = read_untrusted_text(
        path,
        IMPORT_LIMIT,
        "This file is not an SFE theme.",
        "The theme file is too large.",
    )?;
    let mut tokens: ThemeTokens =
        toml::from_str(&text).map_err(|_| invalid("This file is not an SFE theme."))?;
    if tokens.name.trim().is_empty()
        && let Some(stem) = path.file_stem()
    {
        tokens.name = stem.to_string_lossy().into_owned();
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests;
