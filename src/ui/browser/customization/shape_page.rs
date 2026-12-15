// SPDX-License-Identifier: MIT

use super::build_section;
use super::editor::Editor;
use super::tiles::{Tile, tile_grid};
use crate::model::FolderShape;
use crate::ui::controls::form_check_button;
use crate::ui::preferences::StyleEdit;
use gtk::prelude::*;
use std::rc::Rc;

pub(super) fn build(editor: &Rc<Editor>) -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 14);
    let shapes = build_section("Shape");
    let tiles = FolderShape::ALL
        .iter()
        .map(|&shape| Tile::new(shape.label(), move |look, _| look.shape = shape))
        .collect();
    shapes.append(&tile_grid(editor, tiles));
    page.append(&shapes);

    let subfolders = form_check_button(&crate::i18n::tr(
        "Use this style for the folders inside too",
    ));
    let weak = Rc::downgrade(editor);
    subfolders.connect_toggled(move |check| {
        if let Some(editor) = weak.upgrade() {
            let shared = check.is_active();
            editor.edit(StyleEdit::Step, |look, _| look.subfolders = shared);
        }
    });
    page.append(&subfolders);
    editor.observe(move |look, _| subfolders.set_active(look.subfolders));
    page
}
