// SPDX-License-Identifier: MIT

//! The card that follows the pointer while files are dragged, and the label on the
//! folder under it. Both show the decision `file_drop_action` made for that drop, so
//! they always name what a release would do.

use std::cell::{Cell, RefCell};

use gtk::{glib, prelude::*};

use crate::model::{FileEntry, Location};
use crate::services::DropCommit;

const SHOWN_NAMES: usize = 3;
const CARD_ICON_PX: i32 = 32;

/// The action a window can offer to hear of a file drag before it moves.
pub(in crate::ui) const DRAG_STARTED_GROUP: &str = "file-drag";
pub(in crate::ui) const DRAG_STARTED: &str = "started";

struct Card {
    root: gtk::Box,
    action: gtk::Label,
}

struct Target {
    host: glib::WeakRef<gtk::Box>,
    label: gtk::Label,
}

thread_local! {
    static PENDING: RefCell<Option<Vec<FileEntry>>> = const { RefCell::new(None) };
    static CARD: RefCell<Option<Card>> = const { RefCell::new(None) };
    static HOVER: Cell<Option<(DropCommit, bool)>> = const { Cell::new(None) };
    static OWNER: RefCell<Option<glib::WeakRef<gtk::DropTarget>>> = const { RefCell::new(None) };
    static HOVER_NAME: RefCell<String> = const { RefCell::new(String::new()) };
    static TARGET: RefCell<Option<Target>> = const { RefCell::new(None) };
}

/// The text on the card and on the target for one drop decision; none when the
/// drop is refused.
pub(crate) fn drop_labels(commit: DropCommit, destination: &str) -> Option<(String, String)> {
    let name = destination;
    match commit {
        DropCommit::Copy => Some((
            rust_i18n::t!("Copy to %{name}", name = name).into_owned(),
            crate::i18n::tr("Copy here"),
        )),
        DropCommit::Move => Some((
            rust_i18n::t!("Move to %{name}", name = name).into_owned(),
            crate::i18n::tr("Move here"),
        )),
        DropCommit::Ask { .. } => Some((
            rust_i18n::t!("Copy or move to %{name}", name = name).into_owned(),
            crate::i18n::tr("Copy or move here"),
        )),
        DropCommit::Forbidden => None,
    }
}

/// Shows the card for drags `source` starts after `prepare`.
pub(crate) fn install(source: &gtk::DragSource) {
    source.connect_drag_begin(|source, drag| {
        begin(drag);
        if let Some(widget) = source.widget() {
            let action = format!("{DRAG_STARTED_GROUP}.{DRAG_STARTED}");
            // Windows without tabs don't have it.
            let _ = widget.activate_action(&action, None);
        }
    });
    source.connect_drag_end(|_, _, _| end());
}

/// Records what the drag about to begin carries.
pub(crate) fn prepare(entries: &[FileEntry]) {
    PENDING.with_borrow_mut(|pending| *pending = Some(entries.to_vec()));
}

fn begin(drag: &gtk::gdk::Drag) {
    let Some(entries) = PENDING.with_borrow_mut(Option::take) else {
        return;
    };
    let card = build_card(&entries);
    if let Ok(icon) = gtk::DragIcon::for_drag(drag).downcast::<gtk::DragIcon>() {
        icon.set_child(Some(&card.root));
    }
    drag.set_hotspot(-8, -8);
    CARD.with_borrow_mut(|current| *current = Some(card));
    refresh_card();
}

fn end() {
    CARD.with_borrow_mut(Option::take);
    PENDING.with_borrow_mut(Option::take);
    clear();
}

/// Publishes the decision of `target`, which the pointer is over. GTK also sends the
/// motion to targets behind it, which must not replace the innermost decision.
pub(crate) fn hover(target: &gtk::DropTarget, commit: DropCommit, destination: Option<&Location>) {
    let owner = OWNER.with_borrow(|owner| owner.as_ref().and_then(glib::WeakRef::upgrade));
    if owner.is_some_and(|owner| holds_drop_inside(&owner, target)) {
        return;
    }
    OWNER.with_borrow_mut(|owner| *owner = Some(target.downgrade()));
    publish(commit, destination);
}

fn holds_drop_inside(owner: &gtk::DropTarget, outer: &gtk::DropTarget) -> bool {
    owner != outer
        && owner.current_drop().is_some()
        && owner
            .widget()
            .zip(outer.widget())
            .is_some_and(|(inner, outer)| inner.is_ancestor(&outer))
}

/// Republishes a decision that changed without pointer motion, only while `target`
/// is the one under the pointer; targets behind it also reclassify.
pub(crate) fn update(target: &gtk::DropTarget, commit: DropCommit, destination: Option<&Location>) {
    if owns(target) {
        publish(commit, destination);
    }
}

fn owns(target: &gtk::DropTarget) -> bool {
    OWNER.with_borrow(|owner| {
        owner
            .as_ref()
            .and_then(glib::WeakRef::upgrade)
            .is_some_and(|owner| &owner == target)
    })
}

fn publish(commit: DropCommit, destination: Option<&Location>) {
    HOVER_NAME.with_borrow_mut(|name| {
        *name = destination.map(Location::display_name).unwrap_or_default();
    });
    HOVER.set(Some((commit, destination.is_some())));
    refresh_card();
    refresh_target();
}

/// The pointer left `target`.
pub(crate) fn leave(target: &gtk::DropTarget) {
    if owns(target) {
        clear();
    }
}

fn clear() {
    OWNER.with_borrow_mut(Option::take);
    HOVER.set(None);
    refresh_card();
    clear_target();
}

/// Labels `host` with the current decision while a drop hovers it.
pub(crate) fn mark_target(host: &gtk::Widget, hovered: bool) {
    let Some(host) = host.downcast_ref::<gtk::Box>() else {
        return;
    };
    let marked = TARGET.with_borrow(|target| {
        target
            .as_ref()
            .is_some_and(|target| target.host.upgrade().as_ref() == Some(host))
    });
    if !hovered {
        if marked {
            clear_target();
        }
        return;
    }
    if !marked {
        clear_target();
        let label = gtk::Label::new(None);
        label.add_css_class("drop-verb");
        label.set_can_target(false);
        host.append(&label);
        TARGET.with_borrow_mut(|target| {
            *target = Some(Target {
                host: host.downgrade(),
                label,
            });
        });
    }
    refresh_target();
}

fn current_labels() -> Option<(String, String)> {
    let (commit, has_destination) = HOVER.get()?;
    if !has_destination {
        return None;
    }
    HOVER_NAME.with_borrow(|name| drop_labels(commit, name))
}

fn refresh_card() {
    let labels = current_labels();
    CARD.with_borrow(|card| {
        let Some(card) = card else {
            return;
        };
        match &labels {
            Some((action, _)) => {
                card.action.set_text(&format!("+ {action}"));
                card.action.set_visible(true);
            }
            None => card.action.set_visible(false),
        }
    });
}

fn refresh_target() {
    let labels = current_labels();
    TARGET.with_borrow(|target| {
        let Some(target) = target else {
            return;
        };
        match &labels {
            Some((_, here)) => {
                target.label.set_text(&format!("+ {here}"));
                target.label.set_visible(true);
            }
            None => target.label.set_visible(false),
        }
    });
}

fn clear_target() {
    if let Some(target) = TARGET.with_borrow_mut(Option::take)
        && let Some(host) = target.host.upgrade()
        && target.label.parent().as_ref() == Some(host.upcast_ref())
    {
        host.remove(&target.label);
    }
}

fn build_card(entries: &[FileEntry]) -> Card {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.add_css_class("drag-card");
    if entries.len() > 1 {
        root.add_css_class("multiple");
    }
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    top.append(&card_icon(entries));
    let names = gtk::Box::new(gtk::Orientation::Vertical, 0);
    names.set_valign(gtk::Align::Center);
    names.set_hexpand(true);
    for entry in entries.iter().take(SHOWN_NAMES) {
        let name = gtk::Label::new(Some(&entry.display_name));
        name.add_css_class("drag-card-name");
        name.set_xalign(0.0);
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        name.set_max_width_chars(28);
        names.append(&name);
    }
    top.append(&names);
    if entries.len() > 1 {
        let badge = gtk::Label::new(Some(&entries.len().to_string()));
        badge.add_css_class("drag-card-badge");
        badge.set_valign(gtk::Align::Start);
        top.append(&badge);
    }
    root.append(&top);
    let action = gtk::Label::new(None);
    action.add_css_class("drag-card-action");
    action.set_xalign(0.0);
    action.set_visible(false);
    root.append(&action);
    Card { root, action }
}

fn card_icon(entries: &[FileEntry]) -> gtk::Image {
    let name = entries
        .first()
        .map(super::entry::entry_icon)
        .unwrap_or(crate::assets::icons::DOCUMENTS);
    let image = gtk::Image::new();
    let size = crate::assets::fixed_icon_px(CARD_ICON_PX);
    image.set_pixel_size(size);
    image.add_css_class("drag-card-icon");
    if let Some(texture) = crate::assets::sized_icon_paintable(
        name,
        &crate::assets::entry_icon_color(name),
        size,
        image.scale_factor().max(1),
        crate::assets::IconContext::Interface,
    ) {
        image.set_paintable(Some(&texture));
    }
    image
}

#[cfg(test)]
mod tests;
