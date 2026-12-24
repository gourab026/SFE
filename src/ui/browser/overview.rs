// SPDX-License-Identifier: MIT

//! Hosts a page SFE draws itself, the Overview or a project, in place of a
//! listing. The window supplies the page; the view only shows it.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use super::{BrowserView, ViewState};
use crate::model::Location;

const OVERVIEW_PAGE: &str = "overview";

type PageBuilder = Rc<dyn Fn(&Location) -> gtk::Widget>;

#[derive(Default)]
pub(super) struct OverviewHost {
    builder: RefCell<Option<PageBuilder>>,
    page: RefCell<Option<(Location, gtk::Widget)>>,
}

impl ViewState {
    /// Shows the page while the root folder is one, and the current mode's
    /// listing otherwise.
    pub(super) fn sync_overview_page(&self) {
        let wanted = self.browser.location_at(0).filter(Location::is_page);
        let shown = self.shown_page();
        if wanted == shown {
            return;
        }
        if let Some(location) = wanted {
            self.build_overview_page(&location, true);
        } else {
            self.drop_overview_page();
            self.mode_views.borrow().show_mode(self.mode.get());
        }
    }

    fn shown_page(&self) -> Option<Location> {
        let page = self.overview.page.borrow();
        page.as_ref().map(|(location, _)| location.clone())
    }

    /// Whether a page stands in for the listing.
    pub(super) fn overview_shown(&self) -> bool {
        self.overview.page.borrow().is_some()
    }

    fn build_overview_page(&self, location: &Location, focus: bool) {
        let Some(builder) = self.overview.builder.borrow().clone() else {
            return;
        };
        self.drop_overview_page();
        let page = builder(location);
        let stack = self.mode_views.borrow().widget();
        stack.add_named(&page, Some(OVERVIEW_PAGE));
        // Recorded first: showing the page tells the preview, which asks whether it is shown.
        self.overview
            .page
            .replace(Some((location.clone(), page.clone())));
        stack.set_visible_child(&page);
        if focus {
            page.child_focus(gtk::DirectionType::TabForward);
        }
    }

    fn drop_overview_page(&self) {
        if let Some((_, page)) = self.overview.page.take() {
            self.mode_views.borrow().widget().remove(&page);
        }
    }
}

impl BrowserView {
    /// Lets the window build a page each time it is shown.
    pub(crate) fn set_overview_builder(
        &self,
        builder: impl Fn(&Location) -> gtk::Widget + 'static,
    ) {
        self.state.overview.builder.replace(Some(Rc::new(builder)));
        self.state.sync_overview_page();
    }

    /// Whether a page stands in for the listing.
    pub(crate) fn overview_shown(&self) -> bool {
        self.state.overview_shown()
    }

    /// Rebuilds a shown Overview page, after drives or places change.
    pub(crate) fn refresh_overview(&self) {
        if let Some(location) = self.state.shown_page().filter(Location::is_overview) {
            let focused = self
                .state
                .overview
                .page
                .borrow()
                .as_ref()
                .is_some_and(|(_, page)| page.focus_child().is_some());
            self.state.build_overview_page(&location, focused);
        }
    }

    /// Shows a project's current name above its page.
    pub(crate) fn refresh_page_name(&self) {
        let shown = self.state.shown_page();
        if let Some(location) = shown.filter(|location| location.project_shown().is_some()) {
            self.state.set_location(&location);
        }
    }
}

/// A mode switch leaves a page in place; leaving the page shows the mode.
pub(in crate::ui) fn keeps_overview(stack: &gtk::Stack) -> bool {
    stack.visible_child_name().as_deref() == Some(OVERVIEW_PAGE)
}
