// SPDX-License-Identifier: MIT

//! What a browser knows of the other panes in its window.

use super::{BrowserView, ViewState};
use crate::model::FileEntry;

/// Another pane files can be sent to.
pub(in crate::ui) struct PaneTarget {
    pub(in crate::ui) id: u64,
    pub(in crate::ui) folder: String,
    /// English message key, such as "top right".
    pub(in crate::ui) place: &'static str,
}

impl PaneTarget {
    pub(in crate::ui) fn label(&self) -> String {
        rust_i18n::t!(
            "%{folder} (%{place})",
            folder = self.folder,
            place = crate::i18n::tr(self.place)
        )
        .into_owned()
    }

    /// The English message key of the menu that lists the panes.
    pub(in crate::ui) fn action(moving: bool) -> &'static str {
        if moving {
            "Move to pane"
        } else {
            "Copy to pane"
        }
    }
}

pub(in crate::ui) struct PaneLinks {
    pub(in crate::ui) targets: Box<dyn Fn() -> Vec<PaneTarget>>,
    /// Copies the items into the pane's folder, or moves them when the flag is set.
    pub(in crate::ui) send: Box<dyn Fn(Vec<FileEntry>, u64, bool)>,
}

impl BrowserView {
    pub(in crate::ui) fn set_pane_links(&self, links: PaneLinks) {
        self.state.pane_links.replace(Some(std::rc::Rc::new(links)));
    }
}

impl ViewState {
    pub(super) fn other_panes(&self) -> Vec<PaneTarget> {
        let links = self.pane_links.borrow().clone();
        links.map(|links| (links.targets)()).unwrap_or_default()
    }

    pub(super) fn send_to_pane(&self, entries: Vec<FileEntry>, target: u64, moving: bool) {
        let links = self.pane_links.borrow().clone();
        if let Some(links) = links {
            (links.send)(entries, target, moving);
        }
    }
}
