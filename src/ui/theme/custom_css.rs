// SPDX-License-Identifier: MIT

//! The user's own stylesheet, `style.css` in the configuration folder, which loads
//! after the theme. Replacing or removing it keeps the previous file as `style.css.bak`.

use std::{
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::glib;

use super::{ThemeManager, transfer::read_untrusted_text, watch::user_stylesheet_path};

const CSS_IMPORT_LIMIT: u64 = 256 * 1024;

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("css.bak")
}

impl ThemeManager {
    /// The stylesheet, created empty when missing, for the user to edit.
    pub fn user_stylesheet(&self, done: impl FnOnce(io::Result<PathBuf>) + 'static) {
        run(
            || {
                let path = user_stylesheet_path();
                if fs::symlink_metadata(&path).is_err() {
                    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
                    crate::storage::atomic_write_config(&path, b"")?;
                }
                Ok(path)
            },
            done,
        );
    }

    /// Reads a stylesheet the user chose to import, for them to confirm.
    pub fn read_stylesheet_import(
        &self,
        path: PathBuf,
        done: impl FnOnce(io::Result<String>) + 'static,
    ) {
        run(
            move || {
                read_untrusted_text(
                    &path,
                    CSS_IMPORT_LIMIT,
                    "This file is not a text file.",
                    "The CSS file is too large.",
                )
            },
            done,
        );
    }

    /// Replaces the stylesheet with `css`, keeping the previous one as a backup.
    pub fn replace_user_stylesheet(
        self: &Rc<Self>,
        css: String,
        done: impl FnOnce(io::Result<()>) + 'static,
    ) {
        let manager = Rc::downgrade(self);
        run(
            move || {
                let path = user_stylesheet_path();
                match fs::read(&path) {
                    Ok(previous) => crate::storage::atomic_write(&backup_path(&path), &previous)?,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
                    }
                    Err(error) => return Err(error),
                }
                crate::storage::atomic_write_config(&path, css.as_bytes())
            },
            move |result| {
                if let Some(manager) = manager.upgrade() {
                    manager.refresh_user_stylesheet();
                }
                done(result);
            },
        );
    }

    /// Moves the stylesheet aside as the backup, restoring the theme's own look.
    pub fn remove_user_stylesheet(self: &Rc<Self>, done: impl FnOnce(io::Result<()>) + 'static) {
        let manager = Rc::downgrade(self);
        run(
            || {
                let path = user_stylesheet_path();
                match fs::rename(&path, backup_path(&path)) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                    result => result,
                }
            },
            move |result| {
                if let Some(manager) = manager.upgrade() {
                    manager.refresh_user_stylesheet();
                }
                done(result);
            },
        );
    }
}

/// Runs `work` on the writer thread and hands its result to `done` on the main loop.
pub(crate) fn run<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
    done: impl FnOnce(io::Result<T>) + 'static,
) {
    let pending = crate::storage::writer::run(work);
    glib::MainContext::default().spawn_local(async move {
        done(
            pending
                .await
                .unwrap_or_else(|_| Err(io::Error::from_raw_os_error(libc::ECANCELED))),
        );
    });
}

#[cfg(test)]
mod tests;
