// SPDX-License-Identifier: MIT

use std::{io, path::PathBuf, rc::Rc};

use gtk::{gio, glib};

use crate::services::NavigationHistory;

type Folders = io::Result<Vec<(PathBuf, f64)>>;

/// Loads zoxide's folders into `history` off the interface thread when `enabled`, or
/// drops them; `done` runs once the list is in place.
pub(super) fn refresh(
    history: &Rc<NavigationHistory>,
    enabled: bool,
    load: impl FnOnce() -> Folders + Send + 'static,
    done: impl FnOnce() + 'static,
) {
    if !enabled {
        history.set_external_folders(Vec::new());
        done();
        return;
    }
    let history = Rc::downgrade(history);
    glib::spawn_future_local(async move {
        let loaded = gio::spawn_blocking(load)
            .await
            .unwrap_or_else(|_| Err(io::Error::other("zoxide reader stopped")));
        let Some(history) = history.upgrade() else {
            return;
        };
        match loaded {
            Ok(folders) => history.set_external_folders(folders),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                history.set_external_folders(Vec::new());
            }
            Err(error) => tracing::warn!(%error, "zoxide's folders could not be read"),
        }
        done();
    });
}

#[cfg(test)]
mod tests;
