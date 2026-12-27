// SPDX-License-Identifier: MIT

//! The page's three parts, one shown at a time.

use std::rc::Weak;

use gtk::prelude::*;

use super::Page;
use crate::{
    i18n::tr,
    ui::{projects::panel::column, settings::WrapRow},
};

pub(super) struct Tabs {
    pub(super) home: gtk::Box,
    pub(super) files: gtk::Box,
    pub(super) automations: gtk::Box,
    files_tab: gtk::ToggleButton,
}

impl Tabs {
    pub(super) fn new(body: &gtk::Box, page: &Weak<Page>) -> Self {
        let row = WrapRow::new(4);
        row.add_css_class("overview-tabs");
        let stack = gtk::Stack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .build();
        let [home, files, automations] = [column(), column(), column()];
        let [first, files_tab, last] = ["Home", "Files", "Automations"].map(|name| {
            let tab = gtk::ToggleButton::builder()
                .label(tr(name))
                .has_frame(false)
                .build();
            tab.add_css_class("overview-tab");
            row.append(&tab);
            tab
        });
        for tab in [&files_tab, &last] {
            tab.set_group(Some(&first));
        }
        for (tab, content) in [(&first, &home), (&files_tab, &files), (&last, &automations)] {
            stack.add_child(content);
            let (stack, content) = (stack.downgrade(), content.downgrade());
            tab.connect_toggled(move |tab| {
                if let (true, Some(stack), Some(content)) =
                    (tab.is_active(), stack.upgrade(), content.upgrade())
                {
                    stack.set_visible_child(&content);
                }
            });
        }
        first.set_active(true);
        let page = page.clone();
        files_tab.connect_toggled(move |tab| {
            // The scan panel looks its repositories up only while it can be seen.
            if let Some(page) = page.upgrade().filter(|_| tab.is_active()) {
                page.security.refresh();
            }
        });
        body.append(&row);
        body.append(&stack);
        Self {
            home,
            files,
            automations,
            files_tab,
        }
    }

    pub(super) fn show_files(&self) {
        self.files_tab.set_active(true);
    }
}
