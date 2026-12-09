// SPDX-License-Identifier: MIT

//! Hosts the Overview start page in place of a listing while the view shows
//! `overview:///`. The window supplies the page; the view only shows it.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use super::{BrowserView, ViewState};
const OVERVIEW_PAGE: &str = "overview";

type PageBuilder = Rc<dyn Fn() -> gtk::Widget>;

#[derive(Default)]
pub(super) struct OverviewHost {
    builder: RefCell<Option<PageBuilder>>,
    page: RefCell<Option<gtk::Widget>>,
}

impl ViewState {
    /// Shows the Overview page while the root folder is the Overview, and the
    /// current mode's listing otherwise.
    pub(super) fn sync_overview_page(&self) {
        let showing = self
            .browser
            .location_at(0)
            .is_some_and(|location| location.is_overview());
        let shown = self.overview.page.borrow().is_some();
        if showing && !shown {
            self.build_overview_page(true);
        } else if !showing && shown {
            self.drop_overview_page();
            self.mode_views.borrow().show_mode(self.mode.get());
        }
    }

    /// Whether the Overview page stands in for the listing.
    pub(super) fn overview_shown(&self) -> bool {
        self.overview.page.borrow().is_some()
    }

    fn build_overview_page(&self, focus: bool) {
        let Some(builder) = self.overview.builder.borrow().clone() else {
            return;
        };
        self.drop_overview_page();
        let page = builder();
        let stack = self.mode_views.borrow().widget();
        stack.add_named(&page, Some(OVERVIEW_PAGE));
        // Recorded first: showing the page tells the preview, which asks whether it is shown.
        self.overview.page.replace(Some(page.clone()));
        stack.set_visible_child(&page);
        if focus {
            page.child_focus(gtk::DirectionType::TabForward);
        }
    }

    fn drop_overview_page(&self) {
        if let Some(page) = self.overview.page.take() {
            self.mode_views.borrow().widget().remove(&page);
        }
    }
}

impl BrowserView {
    /// Lets the window build the Overview page each time it is shown.
    pub(crate) fn set_overview_builder(&self, builder: impl Fn() -> gtk::Widget + 'static) {
        self.state.overview.builder.replace(Some(Rc::new(builder)));
        self.state.sync_overview_page();
    }

    /// Whether the Overview page stands in for the listing.
    pub(crate) fn overview_shown(&self) -> bool {
        self.state.overview_shown()
    }

    /// Rebuilds a shown Overview page, after drives or places change.
    pub(crate) fn refresh_overview(&self) {
        if self.state.overview_shown() {
            let focused = self
                .state
                .overview
                .page
                .borrow()
                .as_ref()
                .is_some_and(|page| page.focus_child().is_some());
            self.state.build_overview_page(focused);
        }
    }
}

/// A mode switch leaves the Overview page in place; leaving the Overview shows the mode.
pub(in crate::ui) fn keeps_overview(stack: &gtk::Stack) -> bool {
    stack.visible_child_name().as_deref() == Some(OVERVIEW_PAGE)
}
