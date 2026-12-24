// SPDX-License-Identifier: MIT

//! The preview header's More menu: the tools for the shown file, then the
//! applications that can open it.

use gtk::prelude::*;

use crate::ui::{
    accessibility,
    controls::menu_shortcut_label,
    keys::{
        Keys,
        bindings::{FIND_IN_PREVIEW, PREVIEW},
    },
};

pub(super) struct MoreMenu {
    pub(super) button: gtk::MenuButton,
    pub(super) find: gtk::Button,
    pub(super) document_view: gtk::Button,
    pub(super) document_view_label: gtk::Label,
    pub(super) wrap: gtk::ToggleButton,
    pub(super) close: gtk::Button,
    /// Filled when the menu opens.
    pub(super) applications: gtk::Box,
}

impl MoreMenu {
    /// `open` decides whether the file may be handed to other applications.
    pub(super) fn new(open: &gtk::Button) -> Self {
        let (find, _) = row("Find in preview", Some(Keys::One(FIND_IN_PREVIEW.shown())));
        let (document_view, document_view_label) = row("View source", None);
        let wrap = wrap_row();
        let (close, _) = row("Close preview", Some(Keys::One(PREVIEW.shown())));
        let applications = accessibility::menu_box();
        for hidden in [
            find.upcast_ref::<gtk::Widget>(),
            document_view.upcast_ref(),
            wrap.upcast_ref(),
        ] {
            hidden.set_visible(false);
        }
        let content = accessibility::menu_box();
        content.add_css_class("folder-context-menu");
        content.append(&find);
        content.append(&document_view);
        content.append(&wrap);
        content.append(&close);
        content.append(&applications_section(open, &applications));
        let button = more_button(&content);
        close_after_click(&button, [&find, &document_view, &close]);
        Self {
            button,
            find,
            document_view,
            document_view_label,
            wrap,
            close,
            applications,
        }
    }
}

fn more_button(content: &gtk::Box) -> gtk::MenuButton {
    let (popover, _) = crate::ui::browser::context_menu::context_menu_popover(content);
    popover.add_css_class("folder-context-popover");
    let button = gtk::MenuButton::builder()
        .valign(gtk::Align::Center)
        .popover(&popover)
        .build();
    accessibility::set_tooltip_and_label(&button, &crate::i18n::tr("More"));
    button.set_child(Some(&crate::assets::chrome_icon(
        crate::assets::icons::ELLIPSIS,
    )));
    button.add_css_class("preview-header-action");
    button
}

fn row(name: &str, keys: Option<Keys>) -> (gtk::Button, gtk::Label) {
    let name = crate::i18n::tr(name);
    let button = accessibility::menu_item_button();
    button.add_css_class("folder-context-option");
    let (content, label) = row_content(&name);
    button.set_child(Some(&content));
    accessibility::set_label(&button, &name);
    if let Some(keys) = keys {
        content.append(&menu_shortcut_label(&button, name, keys));
    }
    (button, label)
}

fn row_content(name: &str) -> (gtk::Box, gtk::Label) {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    let label = gtk::Label::new(Some(name));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    content.append(&label);
    (content, label)
}

fn wrap_row() -> gtk::ToggleButton {
    let name = crate::i18n::tr("Wrap lines");
    let wrap = gtk::ToggleButton::builder()
        .accessible_role(gtk::AccessibleRole::MenuItemCheckbox)
        .has_frame(false)
        .build();
    wrap.add_css_class("folder-context-option");
    let (content, _) = row_content(&name);
    let check = crate::assets::primary_icon(crate::assets::icons::CHECK, 16);
    wrap.bind_property("active", &check, "visible")
        .sync_create()
        .build();
    content.append(&check);
    wrap.set_child(Some(&content));
    accessibility::set_label(&wrap, &name);
    accessibility::sync_checked_with_icon(&wrap, &check);
    wrap
}

fn applications_section(open: &gtk::Button, applications: &gtk::Box) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 0);
    section.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let heading = gtk::Label::new(Some(&crate::i18n::tr("Open With…")));
    heading.add_css_class("menu-heading");
    heading.set_xalign(0.0);
    section.append(&heading);
    section.append(applications);
    open.bind_property("visible", &section, "visible")
        .sync_create()
        .build();
    open.bind_property("sensitive", &section, "sensitive")
        .sync_create()
        .build();
    section
}

/// Runs before the row's own handler, so focus that handler moves stays there.
fn close_after_click(button: &gtk::MenuButton, rows: [&gtk::Button; 3]) {
    for row in rows {
        let button = button.downgrade();
        row.connect_clicked(move |_| {
            if let Some(button) = button.upgrade() {
                button.popdown();
            }
        });
    }
}
