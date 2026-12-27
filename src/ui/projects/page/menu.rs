// SPDX-License-Identifier: MIT

//! A small menu below one of the page's buttons.

use std::rc::{Rc, Weak};

use gtk::prelude::*;

use super::Page;
use crate::ui::{accessibility, controls::menu_action};

pub(super) struct Menu {
    popover: gtk::Popover,
    options: gtk::Box,
    page: Weak<Page>,
}

impl Menu {
    pub(super) fn new(page: &Rc<Page>) -> Self {
        let options = accessibility::menu_box();
        options.add_css_class("folder-context-menu");
        let popover = gtk::Popover::builder()
            .child(&options)
            .has_arrow(false)
            .build();
        popover.add_css_class("folder-context-popover");
        Self {
            popover,
            options,
            page: Rc::downgrade(page),
        }
    }

    pub(super) fn append(&self, text: &gtk::Label) {
        self.options.append(text);
    }

    /// An option that closes the menu and then does `run`.
    pub(super) fn add(&self, label: &str, run: impl Fn(&Rc<Page>) + 'static) {
        let option = menu_action(label);
        let (page, popover) = (self.page.clone(), self.popover.downgrade());
        option.connect_clicked(move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            if let Some(page) = page.upgrade() {
                run(&page);
            }
        });
        self.options.append(&option);
    }

    pub(super) fn show(self, button: &gtk::Button) {
        self.popover.set_parent(button);
        self.popover.connect_closed(|popover| popover.unparent());
        self.popover.popup();
    }
}
