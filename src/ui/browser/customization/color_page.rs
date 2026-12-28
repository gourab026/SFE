// SPDX-License-Identifier: MIT

use super::build_section;
use super::color_bar::{ColorRole, build_color_bar};
use super::editor::Editor;
use super::tiles::{Tile, tile_grid};
use crate::assets::folder_art::color::Rgb;
use crate::model::{BlendDirection, FolderColorValue, FolderFinish, FolderLook, FolderTexture};
use crate::ui::controls::{segmented_control, wrap_segmented_labels};
use crate::ui::preferences::StyleEdit;
use gtk::prelude::*;
use std::rc::Rc;

pub(super) fn build(editor: &Rc<Editor>) -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 14);
    page.append(&main_color(editor));
    if editor.targets.folders {
        page.append(&second_color(editor));
        page.append(&finishes(editor));
        page.append(&textures(editor));
    }
    if editor.targets.paths.len() > 1 {
        page.append(&spread_colors(editor));
    }
    page
}

fn main_color(editor: &Rc<Editor>) -> gtk::Box {
    let section = build_section("COLOR");
    let weak = Rc::downgrade(editor);
    let bar = build_color_bar(ColorRole::Main, &editor.targets, move |color| {
        if let Some(editor) = weak.upgrade() {
            editor.edit(StyleEdit::Step, |look, _| look.color.clone_from(&color));
        }
    });
    let selection = bar.selection;
    editor.observe(move |look, _| selection.update_active(look.color.clone()));
    section.append(&bar.container);
    section
}

fn second_color(editor: &Rc<Editor>) -> gtk::Box {
    let section = build_section("Second color");
    let weak = Rc::downgrade(editor);
    let bar = build_color_bar(ColorRole::Second, &editor.targets, move |color| {
        if let Some(editor) = weak.upgrade() {
            editor.edit(StyleEdit::Step, |look, _| {
                look.end = color.as_ref().map(|color| color.hex().to_owned());
            });
        }
    });
    let labels: Vec<_> = BlendDirection::ALL
        .iter()
        .map(|direction| direction.label())
        .collect();
    let (control, buttons) = segmented_control(&labels, 0);
    wrap_segmented_labels(&buttons);
    for (button, &direction) in buttons.iter().zip(BlendDirection::ALL) {
        let weak = Rc::downgrade(editor);
        button.connect_toggled(move |button| {
            if let Some(editor) = weak.upgrade().filter(|_| button.is_active()) {
                editor.edit(StyleEdit::Step, |look, _| look.direction = direction);
            }
        });
    }
    let (selection, blend) = (bar.selection, control.clone());
    editor.observe(move |look, _| {
        selection.update_active(look.end.as_deref().and_then(known_color));
        blend.set_visible(look.end.is_some());
        for (button, direction) in buttons.iter().zip(BlendDirection::ALL) {
            if *direction == look.direction {
                button.set_active(true);
            }
        }
    });
    section.append(&bar.container);
    section.append(&control);
    section
}

/// The second color is saved as hex, so a preset is recognized by its value.
pub(super) fn known_color(hex: &str) -> Option<FolderColorValue> {
    crate::model::FolderColor::ALL
        .into_iter()
        .find(|color| color.hex() == hex)
        .map(FolderColorValue::Preset)
        .or_else(|| FolderColorValue::parse(hex))
}

fn finishes(editor: &Rc<Editor>) -> gtk::Box {
    let section = build_section("Finish");
    let tiles = FolderFinish::ALL
        .iter()
        .map(|&finish| Tile::new(finish.label(), move |look, _| look.finish = finish))
        .collect();
    section.append(&tile_grid(editor, tiles));
    section
}

fn textures(editor: &Rc<Editor>) -> gtk::Box {
    let section = build_section("Texture");
    let tiles = FolderTexture::ALL
        .iter()
        .map(|&texture| Tile::new(texture.label(), move |look, _| look.texture = texture))
        .collect();
    section.append(&tile_grid(editor, tiles));
    section
}

#[derive(Clone, Copy)]
enum Spread {
    Rainbow,
    Similar,
    Shades,
}

fn spread_colors(editor: &Rc<Editor>) -> gtk::Box {
    let section = build_section("A different color for each");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_homogeneous(true);
    for (label, spread) in [
        ("Rainbow", Spread::Rainbow),
        ("Similar colors", Spread::Similar),
        ("Light to dark", Spread::Shades),
    ] {
        let button = gtk::Button::with_label(&crate::i18n::tr(label));
        button.add_css_class("customize-emoji-button");
        let weak = Rc::downgrade(editor);
        button.connect_clicked(move |_| {
            if let Some(editor) = weak.upgrade() {
                apply_spread(&editor, spread);
            }
        });
        row.append(&button);
    }
    section.append(&row);
    section
}

fn apply_spread(editor: &Editor, spread: Spread) {
    let FolderLook { color, .. } = editor.style().look();
    let base = color.map_or_else(
        || crate::assets::entry_icon_color(crate::assets::icons::FOLDER),
        |color| color.hex().to_owned(),
    );
    let base = Rgb::parse(&base);
    let last = editor.targets.paths.len().saturating_sub(1).max(1);
    editor.edit_each(StyleEdit::Step, |index, look, _| {
        let color = spread_color(base, spread, index as f64 / last as f64, last + 1);
        look.color = Some(FolderColorValue::Custom(color.hex()));
    });
}

/// `position` runs from 0 for the first item to 1 for the last of `count`.
fn spread_color(base: Rgb, spread: Spread, position: f64, count: usize) -> Rgb {
    let (hue, saturation, lightness) = base.to_hsl();
    match spread {
        Spread::Rainbow => {
            // The last hue stops one step short of the first, which it would repeat.
            let turn = position * (count as f64 - 1.0) / count as f64;
            Rgb::from_hsl(hue + turn, saturation.max(0.6), lightness.clamp(0.42, 0.6))
        }
        Spread::Similar => Rgb::from_hsl(
            hue + (position - 0.5) * 0.22,
            saturation.max(0.5),
            lightness.clamp(0.35, 0.7),
        ),
        Spread::Shades => Rgb::from_hsl(hue, saturation, 0.74 - position * 0.46),
    }
}

#[cfg(test)]
mod tests;
