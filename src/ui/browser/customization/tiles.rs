// SPDX-License-Identifier: MIT

//! A grid of choices, each drawn as the shown item would look with it.

use super::editor::{Editor, restyled};
use crate::model::{FolderLook, FolderSymbol};
use crate::ui::preferences::StyleEdit;
use gtk::prelude::*;
use std::rc::Rc;

const TILE_PX: i32 = 40;

type Change = Rc<dyn Fn(&mut FolderLook, &mut Option<FolderSymbol>)>;

pub(super) struct Tile {
    pub(super) label: String,
    change: Change,
}

impl Tile {
    pub(super) fn new(
        label: &str,
        change: impl Fn(&mut FolderLook, &mut Option<FolderSymbol>) + 'static,
    ) -> Self {
        Self {
            label: crate::i18n::tr(label),
            change: Rc::new(change),
        }
    }
}

struct TileButton {
    button: gtk::Button,
    image: gtk::Image,
    change: Change,
}

pub(super) fn choice_grid() -> gtk::FlowBox {
    let grid = gtk::FlowBox::new();
    grid.add_css_class("customize-icon-grid");
    grid.set_selection_mode(gtk::SelectionMode::None);
    grid.set_homogeneous(true);
    grid.set_min_children_per_line(4);
    grid.set_max_children_per_line(8);
    grid.set_row_spacing(6);
    grid.set_column_spacing(6);
    grid
}

pub(super) fn choice_button(label: &str, image: &gtk::Image) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("customize-icon-button");
    crate::ui::accessibility::set_tooltip_and_label(&button, label);
    button.set_child(Some(image));
    button
}

pub(super) fn show_active(button: &gtk::Button, active: bool) {
    if active {
        button.add_css_class("active");
    } else {
        button.remove_css_class("active");
    }
    crate::ui::accessibility::set_pressed(button, active);
}

pub(super) fn tile_grid(editor: &Rc<Editor>, tiles: Vec<Tile>) -> gtk::FlowBox {
    let grid = choice_grid();
    let buttons: Vec<_> = tiles
        .into_iter()
        .map(|tile| {
            let image = gtk::Image::new();
            let button = choice_button(&tile.label, &image);
            grid.append(&button);
            let (weak, change) = (Rc::downgrade(editor), tile.change.clone());
            button.connect_clicked(move |_| {
                if let Some(editor) = weak.upgrade() {
                    editor.edit(StyleEdit::Step, |look, symbol| change(look, symbol));
                }
            });
            TileButton {
                button,
                image,
                change: tile.change,
            }
        })
        .collect();
    let buttons = Rc::new(buttons);

    let weak = Rc::downgrade(editor);
    let (shown_grid, shown) = (grid.clone(), buttons.clone());
    editor.observe(move |_, _| {
        // A hidden page is drawn when it is opened.
        if shown_grid.is_mapped()
            && let Some(editor) = weak.upgrade()
        {
            draw_tiles(&editor, &shown);
        }
    });
    let weak = Rc::downgrade(editor);
    grid.connect_map(move |_| {
        if let Some(editor) = weak.upgrade() {
            draw_tiles(&editor, &buttons);
        }
    });
    grid
}

fn draw_tiles(editor: &Editor, tiles: &[TileButton]) {
    let current = editor.style();
    for tile in tiles {
        let style = restyled(&current, |look, symbol| (tile.change)(look, symbol));
        show_active(&tile.button, style == current);
        crate::ui::thumbnail::show_style_image(
            &tile.image,
            &style,
            editor.targets.fallback_icon,
            TILE_PX,
        );
    }
}
