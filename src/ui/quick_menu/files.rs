// SPDX-License-Identifier: MIT

//! File names for the quick menu, from the search that Ctrl+K uses.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc::{Receiver, TryRecvError},
    time::Duration,
};

use gtk::glib;

use super::model::RESULTS_PER_KIND;
use crate::{
    services::{SearchEvent, SearchFilters, SearchHandle, SearchItem, index_trees_with_exclusions},
    ui::preferences::PreferenceManager,
};

#[derive(Default)]
pub(super) struct FileNames {
    search: RefCell<Option<SearchHandle>>,
    session: Cell<u64>,
    query: RefCell<String>,
    /// The newest answer and the text it is for.
    found: RefCell<Option<(String, Vec<SearchItem>)>>,
}

impl FileNames {
    /// Asks for names that match `query`; `changed` runs when an answer arrives.
    /// The first question starts the index, so opening the menu reads nothing.
    pub(super) fn ask(self: &Rc<Self>, query: &str, changed: &Rc<dyn Fn()>) {
        if self.query.borrow().as_str() == query {
            return;
        }
        self.query.replace(query.to_owned());
        if query.is_empty() {
            return;
        }
        if self.search.borrow().is_none() {
            self.start(changed);
        }
        if let Some(search) = self.search.borrow().as_ref() {
            search.query_filtered(query, &SearchFilters::default(), RESULTS_PER_KIND);
        }
    }

    /// The names found for `query`, or `None` while that is still being searched.
    pub(super) fn found(&self, query: &str) -> Option<Vec<SearchItem>> {
        self.found
            .borrow()
            .as_ref()
            .filter(|(asked, _)| asked == query)
            .map(|(_, items)| items.iter().take(RESULTS_PER_KIND).cloned().collect())
    }

    /// Ends the search with the panel.
    pub(super) fn stop(&self) {
        self.session.set(self.session.get() + 1);
        self.search.take();
        self.found.take();
        self.query.take();
    }

    fn start(self: &Rc<Self>, changed: &Rc<dyn Fn()>) {
        let preferences = PreferenceManager::shared();
        let (handle, receiver) = index_trees_with_exclusions(
            crate::ui::window::global_search_roots(),
            preferences.sort_preferences().show_hidden,
            preferences.search_exclusions(),
            preferences.search_limits(),
        );
        self.search.replace(Some(handle));
        let session = self.session.get();
        let weak = Rc::downgrade(self);
        let changed = changed.clone();
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let Some(names) = weak
                .upgrade()
                .filter(|names| names.session.get() == session)
            else {
                return glib::ControlFlow::Break;
            };
            match newest(&receiver) {
                Ok(Some(event)) => {
                    if names.accept(event) {
                        changed();
                    }
                }
                Ok(None) => {}
                Err(()) => return glib::ControlFlow::Break,
            }
            glib::ControlFlow::Continue
        });
    }

    /// Whether `event` changes what is shown.
    fn accept(&self, event: SearchEvent) -> bool {
        let SearchEvent::Results {
            query,
            items,
            indexing,
            ..
        } = event;
        // An empty list says nothing yet while names are still being collected.
        if query != *self.query.borrow() || (indexing && items.is_empty()) {
            return false;
        }
        let answer = Some((query, items));
        if *self.found.borrow() == answer {
            return false;
        }
        self.found.replace(answer);
        true
    }
}

fn newest(receiver: &Receiver<SearchEvent>) -> Result<Option<SearchEvent>, ()> {
    let mut newest = None;
    loop {
        match receiver.try_recv() {
            Ok(event) => newest = Some(event),
            Err(TryRecvError::Empty) => return Ok(newest),
            Err(TryRecvError::Disconnected) => {
                return if newest.is_some() {
                    Ok(newest)
                } else {
                    Err(())
                };
            }
        }
    }
}
