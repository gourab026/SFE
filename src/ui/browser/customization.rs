// SPDX-License-Identifier: MIT

mod color_bar;
mod color_page;
mod custom_color;
mod editor;
mod shape_page;
mod styles_page;
mod symbol_page;
mod tiles;

use crate::model::Location;
use crate::services::ItemIdentity;
use crate::ui::controls::{ModalLayout, focus_button, modal_layout, segmented_control};
use crate::ui::keys::{self, bindings::ESCAPE_ANY};
use crate::ui::modal::{ModalHost, dismiss_modal_layer, modal_layer, remember_modal_focus};
use crate::ui::preferences::PreferenceManager;
use editor::Editor;
pub(in crate::ui) use editor::Targets;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Pages taller than this scroll.
const PAGE_HEIGHT: i32 = 400;

/// Item customizations are keyed by native path; remote locations carry none.
pub(super) fn relocate_item_customizations(from: &Location, to: &Location, merged: bool) {
    if let Some(from) = from.native_path() {
        PreferenceManager::shared().relocate_item_customizations(from, to.native_path(), merged);
    }
}

pub(super) fn forget_item_customizations(
    location: &Location,
    trash_identity: Option<ItemIdentity>,
) {
    if let Some(path) = location.native_path() {
        PreferenceManager::shared().forget_item_customizations(path, trash_identity);
    }
}

pub(super) fn restore_item_customizations(location: &Location, identity: Option<ItemIdentity>) {
    if let (Some(path), Some(identity)) = (location.native_path(), identity) {
        PreferenceManager::shared().restore_item_customizations(path, identity);
    }
}

fn popdown_ancestor_popover(parent: &impl IsA<gtk::Widget>) {
    if let Some(popover) = parent
        .ancestor(gtk::Popover::static_type())
        .and_downcast::<gtk::Popover>()
    {
        popover.popdown();
    }
}

pub(in crate::ui) fn show_customize_modal(parent: &impl IsA<gtk::Widget>, targets: Targets) {
    let Some(host) = ModalHost::blurred_for(parent) else {
        return;
    };
    popdown_ancestor_popover(parent);

    let name = targets_name(&targets);
    let layout = build_customize_layout(&targets, &name);
    let editor = Editor::new(targets);
    append_preview(&layout.body, &editor, &name);
    let emoji_chooser = append_pages(&layout.body, &editor);
    append_edit_buttons(&layout, &editor);
    editor.refresh();

    let layer = present_customize_layer(layout, host, &emoji_chooser);
    let owned = RefCell::new(Some(editor));
    layer.connect_destroy(move |_| {
        owned.take();
    });
}

fn targets_name(targets: &Targets) -> String {
    match targets.paths.as_slice() {
        [path] => path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned()),
        paths => rust_i18n::t!(
            "%{items} selected",
            items = crate::i18n::count("items", paths.len())
        )
        .into_owned(),
    }
}

fn build_customize_layout(targets: &Targets, name: &str) -> ModalLayout {
    let title = match (targets.folders, targets.paths.len()) {
        (true, 1) => "Customize Folder",
        (true, _) => "Customize Folders",
        (false, 1) => "Customize File",
        (false, _) => "Customize Items",
    };
    let layout = modal_layout(
        crate::assets::icons::PALETTE,
        &crate::i18n::tr(title),
        name,
        &crate::i18n::tr("Done"),
    );
    layout.content.add_css_class("customize-dialog");
    layout
        .subtitle
        .set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    layout.subtitle.set_max_width_chars(36);
    layout.cancel.set_visible(false);
    layout
}

fn append_preview(body: &gtk::Box, editor: &Editor, name: &str) {
    let preview = gtk::Box::new(gtk::Orientation::Vertical, 7);
    preview.add_css_class("customize-preview");
    preview.set_halign(gtk::Align::Center);
    editor.preview.add_css_class("customize-preview-icon");
    let label = gtk::Label::new(Some(name));
    label.add_css_class("customize-preview-name");
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.set_max_width_chars(30);
    preview.append(&editor.preview);
    preview.append(&label);
    body.append(&preview);
}

fn append_pages(body: &gtk::Box, editor: &Rc<Editor>) -> gtk::EmojiChooser {
    let symbols = symbol_page::build(editor);
    let mut pages = vec![
        ("Color", color_page::build(editor)),
        ("Symbol", symbols.widget),
    ];
    if editor.targets.folders {
        pages.push(("Shape", shape_page::build(editor)));
        pages.push(("Styles", styles_page::build(editor)));
    }
    let labels: Vec<_> = pages.iter().map(|(label, _)| *label).collect();
    let (tabs, buttons) = segmented_control(&labels, 0);
    let stack = gtk::Stack::new();
    for ((label, page), button) in pages.into_iter().zip(buttons) {
        page.add_css_class("customize-page");
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(PAGE_HEIGHT)
            .child(&page)
            .build();
        stack.add_named(&scroll, Some(label));
        let stack = stack.downgrade();
        button.connect_toggled(move |button| {
            if let Some(stack) = stack.upgrade().filter(|_| button.is_active()) {
                stack.set_visible_child_name(label);
            }
        });
    }
    body.append(&tabs);
    body.append(&stack);
    symbols.emoji_chooser
}

/// Undo and Clear, beside Done.
fn append_edit_buttons(layout: &ModalLayout, editor: &Rc<Editor>) {
    let build = |label: &str, run: fn(&Editor)| {
        let button = gtk::Button::with_label(&crate::i18n::tr(label));
        button.add_css_class("action-dialog-cancel");
        let weak = Rc::downgrade(editor);
        button.connect_clicked(move |_| {
            if let Some(editor) = weak.upgrade() {
                run(&editor);
            }
        });
        layout
            .actions
            .insert_child_after(&button, Some(&layout.cancel));
        button
    };
    let clear = build("Clear", Editor::clear);
    let undo = build("Undo", Editor::undo);
    let weak = Rc::downgrade(editor);
    editor.observe(move |_, _| {
        if let Some(editor) = weak.upgrade() {
            undo.set_sensitive(editor.can_undo());
            clear.set_sensitive(editor.any_styled());
        }
    });
}

fn build_section(label: &str) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    section.add_css_class("customize-section");
    let label = gtk::Label::new(Some(&crate::i18n::tr(label)));
    label.add_css_class("customize-section-label");
    label.set_xalign(0.0);
    section.append(&label);
    section
}

fn present_customize_layer(
    layout: ModalLayout,
    host: ModalHost,
    emoji_chooser: &gtk::EmojiChooser,
) -> gtk::Box {
    let ModalHost {
        overlay: window_overlay,
        blurred_root,
    } = host;
    let content = layout.content;
    let confirm = layout.confirm;
    let layer = modal_layer(&content, &window_overlay, blurred_root.clone(), None);
    remember_modal_focus(&layer, &window_overlay);
    window_overlay.add_overlay(&layer);

    let dismiss = {
        // The layer owns these buttons; holding it strongly would keep both alive.
        let layer = layer.downgrade();
        let overlay = window_overlay.clone();
        let root = blurred_root.clone();
        move || {
            if let Some(layer) = layer.upgrade() {
                dismiss_modal_layer(&layer, &overlay, root.as_ref());
            }
        }
    };
    let done_dismiss = dismiss.clone();
    confirm.connect_clicked(move |_| done_dismiss());
    let escape_dismiss = dismiss.clone();
    layout.close.connect_clicked(move |_| dismiss());

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let escape_emoji = emoji_chooser.downgrade();
    keys::on_press(&keys, move |_, press| {
        if !press.is(ESCAPE_ANY) {
            return glib::Propagation::Proceed;
        }
        // The capture phase sees the emoji popover's Escape before the popover does.
        if let Some(emoji) = escape_emoji.upgrade().filter(|emoji| emoji.is_visible()) {
            emoji.popdown();
        } else {
            escape_dismiss();
        }
        glib::Propagation::Stop
    });
    layer.add_controller(keys);
    focus_button(&confirm);
    layer
}
