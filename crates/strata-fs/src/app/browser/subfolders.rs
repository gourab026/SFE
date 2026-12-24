// SPDX-License-Identifier: MIT

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use crate::{
    app::navigation::sort_entries,
    model::{FileEntry, Location, SortKey, ViewPreferences},
    services::{DirectoryEvent, DirectoryRequest, LoadHandle},
};

use super::Browser;

const MAX_ENTRIES: usize = 5_000;
const TIME_BUDGET: Duration = Duration::from_secs(3);

impl Browser {
    /// Lists the folders inside `location` by name, without opening it. Hidden ones follow
    /// the listing's setting. Dropping the handle ends the listing without an answer.
    pub fn list_subfolders(
        self: &Rc<Self>,
        location: Location,
        done: impl FnOnce(Vec<FileEntry>) + 'static,
    ) -> LoadHandle {
        let show_hidden = self.preferences().show_hidden;
        let folders = RefCell::new(Vec::new());
        let done = Cell::new(Some(done));
        let emit = Rc::new(move |event| match event {
            DirectoryEvent::Batch { entries, .. } => {
                folders.borrow_mut().extend(
                    entries
                        .into_iter()
                        .filter(|entry| entry.is_directory() && (show_hidden || !entry.is_hidden)),
                );
            }
            DirectoryEvent::Finished { .. } | DirectoryEvent::Failed { .. } => {
                if let Some(done) = done.take() {
                    done(sort_entries(folders.take(), by_name()));
                }
            }
            _ => {}
        });
        self.source.enumerate(
            DirectoryRequest {
                id: self.new_request_id(),
                location,
                batch_size: 128,
                include_metadata: false,
                max_entries: MAX_ENTRIES,
                time_budget: TIME_BUDGET,
                background: false,
            },
            emit,
        )
    }
}

fn by_name() -> ViewPreferences {
    ViewPreferences {
        sort_key: SortKey::Name,
        ..ViewPreferences::default()
    }
}
