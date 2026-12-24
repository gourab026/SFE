// SPDX-License-Identifier: MIT

//! The rows that choose how many panes the window shows. They belong to no
//! particular menu: whoever holds them adds [`LayoutRows::widgets`], connects
//! them once and calls [`LayoutRows::sync`] each time the menu opens.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{TabWindow, panes::PaneLayout};
use crate::{
    assets::{self, icons},
    ui::{
        accessibility,
        browser::context_menu::{context_menu_popover, show_context_popover},
    },
};

struct LayoutRow {
    layout: PaneLayout,
    button: gtk::Button,
    check: gtk::Image,
}

pub(in crate::ui::window::composition) struct LayoutRows {
    rows: [LayoutRow; 4],
    /// Why "Four" is not offered, under its row.
    reason: gtk::Label,
}

impl LayoutRows {
    pub(in crate::ui::window::composition) fn new() -> Self {
        let reason = gtk::Label::new(None);
        reason.add_css_class("layout-choice-reason");
        reason.set_xalign(0.0);
        reason.set_wrap(true);
        reason.set_max_width_chars(28);
        reason.set_visible(false);
        Self {
            rows: PaneLayout::ALL.map(layout_row),
            reason,
        }
    }

    pub(in crate::ui::window::composition) fn widgets(&self) -> Vec<gtk::Widget> {
        self.rows
            .iter()
            .map(|row| row.button.clone().upcast())
            .chain([self.reason.clone().upcast()])
            .collect()
    }

    /// `close` puts the menu away; the panes change after it has gone.
    pub(in crate::ui::window::composition) fn connect(
        &self,
        tabs: &Rc<TabWindow>,
        close: impl Fn() + 'static,
    ) {
        let close = Rc::new(close);
        for row in &self.rows {
            let (weak, layout, close) = (Rc::downgrade(tabs), row.layout, close.clone());
            row.button.connect_clicked(move |_| {
                close();
                let weak = weak.clone();
                glib::idle_add_local_once(move || {
                    if let Some(tabs) = weak.upgrade() {
                        tabs.set_layout(layout);
                    }
                });
            });
        }
    }

    pub(in crate::ui::window::composition) fn sync(&self, tabs: &TabWindow) {
        let (current, refusal) = (tabs.layout(), tabs.four_refusal());
        for row in &self.rows {
            row.check.set_visible(row.layout == current);
            if row.layout == PaneLayout::Four {
                row.button.set_sensitive(refusal.is_none());
                accessibility::set_description(&row.button, refusal.as_deref());
            }
        }
        self.reason.set_text(refusal.as_deref().unwrap_or_default());
        self.reason.set_visible(refusal.is_some());
    }

    #[cfg(test)]
    pub(super) fn row(&self, layout: PaneLayout) -> &gtk::Button {
        &self
            .rows
            .iter()
            .find(|row| row.layout == layout)
            .expect("every layout has a row")
            .button
    }
}

fn layout_row(layout: PaneLayout) -> LayoutRow {
    let name = crate::i18n::tr(layout.label());
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&assets::primary_icon(layout.icon(), 17));
    let label = gtk::Label::new(Some(&name));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    content.append(&label);
    let check = assets::primary_icon(icons::CHECK, 16);
    check.set_visible(false);
    content.append(&check);
    let button = gtk::Button::builder()
        .child(&content)
        .accessible_role(gtk::AccessibleRole::MenuItemRadio)
        .build();
    button.set_has_frame(false);
    button.add_css_class("appearance-option");
    accessibility::set_label(&button, &name);
    accessibility::sync_checked_with_icon(&button, &check);
    LayoutRow {
        layout,
        button,
        check,
    }
}

impl TabWindow {
    /// Opens the layout choice under `button`.
    pub(super) fn open_layout_menu(self: &Rc<Self>, button: &gtk::Button) {
        if self.blocked() {
            return;
        }
        let rows = LayoutRows::new();
        rows.sync(self);
        let content = accessibility::menu_box();
        content.add_css_class("appearance-menu");
        for widget in rows.widgets() {
            content.append(&widget);
        }
        let (popover, scroll) = context_menu_popover(&content);
        popover.add_css_class("folder-context-popover");
        popover.connect_closed(|popover| popover.unparent());
        let menu = popover.downgrade();
        rows.connect(self, move || {
            if let Some(menu) = menu.upgrade() {
                menu.popdown();
            }
        });
        show_context_popover(
            &popover,
            &scroll,
            button.upcast_ref(),
            f64::from(button.width()) / 2.0,
            f64::from(button.height()),
        );
    }
}
