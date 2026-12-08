// SPDX-License-Identifier: MIT

//! The item menu's "Colour tag" entries: a colour already on every chosen item
//! shows a check and removes it; any other colour is added to them all.

use std::{path::PathBuf, rc::Rc, time::Duration};

use gtk::prelude::*;

use super::item_options::ColourTagRow;
use crate::model::FileEntry;
use crate::ui::browser::ViewState;
use crate::ui::tag_colours::{self, ColourSet, TagColour};

const FAILURE_NOTICE: Duration = Duration::from_secs(4);

/// The native paths of `entries`, or `None` when any of them is not a local item.
fn native_paths(entries: &[FileEntry]) -> Option<Vec<PathBuf>> {
    entries
        .iter()
        .map(|entry| entry.location.native_path().map(PathBuf::from))
        .collect()
}

/// Colours that every item in `entries` carries, as last read.
pub(super) fn shared_colours(entries: &[FileEntry]) -> ColourSet {
    let mut shared: Option<ColourSet> = None;
    for entry in entries {
        let colours = entry
            .location
            .native_path()
            .and_then(tag_colours::cached)
            .unwrap_or_default();
        let mut both = ColourSet::default();
        for colour in colours.iter() {
            if shared.is_none_or(|known| known.contains(colour)) {
                both.insert(colour);
            }
        }
        shared = Some(both);
    }
    shared.unwrap_or_default()
}

pub(super) fn refresh(row: &ColourTagRow, entries: &[FileEntry], in_trash: bool) {
    let offered = !in_trash && !entries.is_empty() && native_paths(entries).is_some();
    row.row.set_visible(offered);
    if !offered {
        return;
    }
    let shared = shared_colours(entries);
    for (colour, button) in &row.colours {
        row_icon(button, *colour, shared.contains(*colour));
    }
}

fn row_icon(button: &gtk::Button, colour: TagColour, applied: bool) {
    let Some(image) = button
        .child()
        .and_then(|row| row.first_child())
        .and_downcast::<gtk::Image>()
    else {
        return;
    };
    let icon = if applied {
        crate::assets::icons::CIRCLE_CHECK
    } else {
        crate::assets::icons::TAG_DOT
    };
    crate::assets::set_custom_colored_icon(&image, icon, tag_colours::hex(colour));
}

/// Adds `colour` to every item, or removes it when they all have it already.
pub(super) fn toggle(state: &Rc<ViewState>, entries: &[FileEntry], colour: TagColour) {
    let Some(paths) = native_paths(entries) else {
        return;
    };
    let on = !shared_colours(entries).contains(colour);
    let overlay = state.overlay.downgrade();
    tag_colours::set_colour(paths, colour, on, move |failed| {
        if failed == 0 {
            return;
        }
        if let Some(overlay) = overlay.upgrade() {
            let text = rust_i18n::t!(
                "%{items} couldn't be tagged. The drive may not store tags.",
                items = crate::i18n::count("items", failed)
            );
            crate::ui::notice::show_status(&overlay, &text, FAILURE_NOTICE);
        }
    });
}
