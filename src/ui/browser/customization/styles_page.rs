// SPDX-License-Identifier: MIT

use super::build_section;
use super::editor::Editor;
use super::tiles::{Tile, tile_grid};
use crate::assets::icons;
use crate::model::{FolderLook, FolderSymbol};
use crate::ui::controls::form_entry;
use crate::ui::preferences::{ItemStyle, PreferenceManager, StyleEdit};
use gtk::prelude::*;
use std::collections::BTreeMap;
use std::rc::Rc;

const ROW_ICON_PX: i32 = 24;
const MAX_NAME_CHARS: i32 = 60;

/// Ready-made styles: name, look and symbol.
const READY_MADE: [(&str, &str, &str); 16] = [
    (
        "Projects",
        "#6366f1;end=#a855f7;direction=diagonal;finish=satin;shape=solid",
        "strata-rocket",
    ),
    (
        "Code",
        "#0f172a;end=#334155;texture=grid;shape=sharp",
        "strata-terminal;ink=#4ade80",
    ),
    (
        "Documents",
        "#0ea5e9;finish=satin;shape=open",
        "strata-file-text",
    ),
    (
        "Pictures",
        "#10b981;end=#0ea5e9;direction=diagonal;shape=photo",
        "strata-image",
    ),
    (
        "Music",
        "#f43f5e;end=#7c3aed;direction=diagonal;finish=satin;shape=vinyl",
        "strata-music-2",
    ),
    (
        "Movies",
        "#1f2937;end=#111827;texture=stripes;shape=slim",
        "strata-film;ink=#fbbf24",
    ),
    (
        "Games",
        "#7c3aed;end=#ec4899;direction=across;finish=glass;shape=soft",
        "strata-gamepad-2",
    ),
    (
        "Books",
        "#b45309;finish=satin;texture=wood;shape=book",
        "strata-book-open",
    ),
    ("Notes", "#facc15;shape=notebook", "strata-notebook-pen"),
    ("Mail", "#38bdf8;end=#2563eb;shape=envelope", "strata-mail"),
    (
        "Work",
        "#475569;finish=metal;shape=briefcase",
        "strata-calendar",
    ),
    (
        "Finance",
        "#16a34a;end=#065f46;texture=waves;shape=solid",
        "strata-wallet",
    ),
    ("Private", "#64748b;finish=metal;shape=vault", "strata-lock"),
    ("Archive", "#d97706;shape=parcel", "strata-file-archive"),
    (
        "Cloud",
        "#7dd3fc;end=#e0f2fe;finish=satin;shape=cloud",
        "strata-cloud",
    ),
    (
        "Contracts",
        "#dc2626;finish=satin;shape=binder",
        "strata-handshake",
    ),
];

pub(super) fn build(editor: &Rc<Editor>) -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 14);
    let ready = build_section("Ready-made");
    let tiles = READY_MADE
        .iter()
        .map(|&(label, look, symbol)| {
            Tile::new(label, move |target, target_symbol| {
                wear(look, Some(symbol), target, target_symbol);
            })
        })
        .collect();
    ready.append(&tile_grid(editor, tiles));
    page.append(&ready);
    page.append(&named_styles(editor, &SAVED));
    page.append(&named_styles(editor, &RULES));
    page
}

/// Takes on a saved style; whether a folder shares its style stays its own choice.
fn wear(
    look: &str,
    symbol: Option<&str>,
    target: &mut FolderLook,
    target_symbol: &mut Option<FolderSymbol>,
) {
    let subfolders = target.subfolders;
    *target = FolderLook {
        subfolders,
        ..FolderLook::parse(look).unwrap_or_default()
    };
    *target_symbol = symbol.and_then(FolderSymbol::parse);
}

/// A list of styles kept by name, with the entry that adds the current one.
struct NamedStyles {
    title: &'static str,
    help: Option<&'static str>,
    placeholder: &'static str,
    add: &'static str,
    /// Whether a click on a row gives its style to the dialog's items.
    wearable: bool,
    read: fn(&PreferenceManager) -> BTreeMap<String, ItemStyle>,
    write: fn(&PreferenceManager, &str, Option<ItemStyle>),
}

static SAVED: NamedStyles = NamedStyles {
    title: "My styles",
    help: None,
    placeholder: "Name this style",
    add: "Save",
    wearable: true,
    read: PreferenceManager::saved_folder_styles,
    write: PreferenceManager::set_saved_folder_style,
};

static RULES: NamedStyles = NamedStyles {
    title: "By folder name",
    help: Some("Every folder with this name gets the current style. Use * for any text."),
    placeholder: "Folder name",
    add: "Add Rule",
    wearable: false,
    read: PreferenceManager::folder_rules,
    write: PreferenceManager::set_folder_rule,
};

fn named_styles(editor: &Rc<Editor>, kind: &'static NamedStyles) -> gtk::Box {
    let section = build_section(kind.title);
    if let Some(help) = kind.help {
        let help = gtk::Label::new(Some(&crate::i18n::tr(help)));
        help.add_css_class("customize-help");
        help.set_wrap(true);
        help.set_max_width_chars(48);
        help.set_xalign(0.0);
        section.append(&help);
    }
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    section.append(&list);
    let entry = form_entry();
    entry.set_hexpand(true);
    entry.set_max_length(MAX_NAME_CHARS);
    entry.set_placeholder_text(Some(&crate::i18n::tr(kind.placeholder)));
    if !kind.wearable
        && let [path] = editor.targets.paths.as_slice()
        && let Some(name) = path.file_name()
    {
        entry.set_text(&name.to_string_lossy());
    }
    let add = gtk::Button::with_label(&crate::i18n::tr(kind.add));
    add.add_css_class("customize-emoji-button");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&entry);
    row.append(&add);
    section.append(&row);

    fill_list(&list, editor, kind);
    connect_add(editor, kind, (&entry, &add), &list);
    section
}

fn connect_add(
    editor: &Rc<Editor>,
    kind: &'static NamedStyles,
    (entry, add): (&gtk::Entry, &gtk::Button),
    list: &gtk::Box,
) {
    let usable = {
        let (entry, add) = (entry.downgrade(), add.downgrade());
        move |styled: bool| {
            if let (Some(entry), Some(add)) = (entry.upgrade(), add.upgrade()) {
                add.set_sensitive(styled && !entry.text().trim().is_empty());
            }
        }
    };
    let weak = Rc::downgrade(editor);
    let on_change = usable.clone();
    entry.connect_changed(move |_| {
        on_change(
            weak.upgrade()
                .is_some_and(|editor| has_style(&editor.style())),
        );
    });
    editor.observe(move |look, symbol| usable(has_style(&ItemStyle::new(look, symbol))));

    let weak = Rc::downgrade(editor);
    let (name, list) = (entry.downgrade(), list.downgrade());
    let save = move || {
        if let (Some(editor), Some(list)) = (weak.upgrade(), list.upgrade())
            && let Some(name) = name.upgrade()
            && has_style(&editor.style())
            && !name.text().trim().is_empty()
        {
            let style = portable(&editor.style());
            (kind.write)(&PreferenceManager::shared(), &name.text(), Some(style));
            name.set_text("");
            fill_list(&list, &editor, kind);
        }
    };
    let save_on_enter = save.clone();
    entry.connect_activate(move |_| save_on_enter());
    add.connect_clicked(move |_| save());
}

/// The style without the choice to share it with the folders inside.
fn portable(style: &ItemStyle) -> ItemStyle {
    let look = FolderLook {
        subfolders: false,
        ..style.look()
    };
    ItemStyle::new(&look, style.symbol().as_ref())
}

fn has_style(style: &ItemStyle) -> bool {
    !portable(style).is_empty()
}

fn fill_list(list: &gtk::Box, editor: &Rc<Editor>, kind: &'static NamedStyles) {
    while let Some(row) = list.first_child() {
        list.remove(&row);
    }
    let styles = (kind.read)(&PreferenceManager::shared());
    list.set_visible(!styles.is_empty());
    for (name, style) in styles {
        list.append(&style_row(&name, &style, editor, kind, list));
    }
}

fn style_row(
    name: &str,
    style: &ItemStyle,
    editor: &Rc<Editor>,
    kind: &'static NamedStyles,
    list: &gtk::Box,
) -> gtk::Box {
    let image = gtk::Image::new();
    crate::ui::thumbnail::show_style_image(&image, style, icons::FOLDER, ROW_ICON_PX);
    let label = gtk::Label::new(Some(name));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.set_hexpand(true);
    content.append(&image);
    content.append(&label);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    row.add_css_class("customize-style-row");
    if kind.wearable {
        let wear_button = gtk::Button::new();
        wear_button.add_css_class("customize-style-button");
        wear_button.set_child(Some(&content));
        crate::ui::accessibility::set_label(&wear_button, name);
        let (weak, style) = (Rc::downgrade(editor), style.clone());
        wear_button.connect_clicked(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.edit(StyleEdit::Step, |look, symbol| {
                    let color = style.color.as_deref().unwrap_or_default();
                    wear(color, style.icon.as_deref(), look, symbol);
                });
            }
        });
        row.append(&wear_button);
    } else {
        row.append(&content);
    }
    row.append(&remove_button(name, editor, kind, list));
    row
}

fn remove_button(
    name: &str,
    editor: &Rc<Editor>,
    kind: &'static NamedStyles,
    list: &gtk::Box,
) -> gtk::Button {
    let remove = gtk::Button::new();
    remove.add_css_class("customize-style-button");
    remove.set_child(Some(&crate::assets::primary_icon(icons::X, 14)));
    crate::ui::accessibility::set_tooltip_and_label(
        &remove,
        &rust_i18n::t!("Remove %{name}", name = name),
    );
    let (weak, list, name) = (Rc::downgrade(editor), list.downgrade(), name.to_owned());
    remove.connect_clicked(move |_| {
        (kind.write)(&PreferenceManager::shared(), &name, None);
        if let (Some(editor), Some(list)) = (weak.upgrade(), list.upgrade()) {
            fill_list(&list, &editor, kind);
            editor.refresh();
        }
    });
    remove
}

#[cfg(test)]
mod tests;
