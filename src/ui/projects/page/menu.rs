// SPDX-License-Identifier: MIT

//! A small menu below one of the page's buttons.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use gtk::prelude::*;

use super::Page;
use crate::ui::{
    accessibility,
    controls::menu_action,
    paged::{PagedList, ROWS},
};

pub(super) struct Menu {
    popover: gtk::Popover,
    content: gtk::Box,
    options: RefCell<Vec<gtk::Widget>>,
    page: Weak<Page>,
}

impl Menu {
    pub(super) fn new(page: &Rc<Page>) -> Self {
        let content = accessibility::menu_box();
        content.add_css_class("folder-context-menu");
        let popover = gtk::Popover::builder()
            .child(&content)
            .has_arrow(false)
            .build();
        popover.add_css_class("folder-context-popover");
        Self {
            popover,
            content,
            options: RefCell::default(),
            page: Rc::downgrade(page),
        }
    }

    pub(super) fn append(&self, text: &gtk::Label) {
        self.options.borrow_mut().push(text.clone().upcast());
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
        self.options.borrow_mut().push(option.upcast());
    }

    pub(super) fn show(self, button: &gtk::Button) {
        let options = self.options.take();
        if options.len() > ROWS {
            let list = PagedList::new(ROWS, 0);
            list.show(&options);
            list.append_to(&self.content);
            list.keep_with(&self.content);
        } else {
            for option in &options {
                self.content.append(option);
            }
        }
        self.popover.set_parent(button);
        self.popover.connect_closed(|popover| popover.unparent());
        self.popover.popup();
    }
}
