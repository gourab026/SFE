// SPDX-License-Identifier: MIT

use super::build_section;
use super::color_bar::{ColorRole, build_color_bar};
use super::editor::Editor;
use super::tiles::{choice_button, choice_grid, show_active};
use crate::assets::folder_symbols::FOLDER_SYMBOLS;
use crate::model::{FolderSymbol, SymbolKind};
use crate::ui::browser_modes::{disable_scale_long_press_zoom, disable_scale_wheel};
use crate::ui::controls::{form_entry, form_error_label, segmented_control};
use crate::ui::preferences::{ItemStyle, PreferenceManager, StyleEdit};
use crate::ui::thumbnail::pictures;
use gtk::gio;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const ICONS_HEIGHT: i32 = 176;
const PICTURE_SUFFIXES: [&str; 12] = [
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "svg", "heic", "avif", "jxl",
];

pub(super) struct SymbolPage {
    pub(super) widget: gtk::Box,
    pub(super) emoji_chooser: gtk::EmojiChooser,
}

pub(super) fn build(editor: &Rc<Editor>) -> SymbolPage {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 14);
    let section = build_section("ICON");
    let search = form_entry();
    search.set_placeholder_text(Some(&crate::i18n::tr("Search icons")));
    section.append(&search);
    section.append(&icon_list(editor, &search));
    let (sources, emoji_chooser) = other_sources(editor);
    section.append(&sources);
    widget.append(&section);
    if editor.targets.folders {
        widget.append(&picture_fit(editor));
        widget.append(&symbol_color(editor));
        widget.append(&placement(editor));
    }
    SymbolPage {
        widget,
        emoji_chooser,
    }
}

/// Puts `kind` in place of the current symbol. A placement made for an icon would rarely
/// suit a picture, so it is kept only between symbols of one sort.
fn replace_kind(symbol: &mut Option<FolderSymbol>, kind: SymbolKind) {
    let is_picture = |kind: &SymbolKind| matches!(kind, SymbolKind::Picture(_));
    *symbol = Some(match symbol.take() {
        Some(current) if is_picture(&current.kind) == is_picture(&kind) => current.with_kind(kind),
        _ => FolderSymbol::new(kind),
    });
}

fn icon_list(editor: &Rc<Editor>, search: &gtk::Entry) -> gtk::ScrolledWindow {
    let grid = choice_grid();
    let buttons: Vec<_> = FOLDER_SYMBOLS
        .iter()
        .map(|&(icon, label)| {
            let label = crate::i18n::tr(label);
            let button = choice_button(&label, &crate::assets::primary_icon(icon, 20));
            connect_icon(editor, &button, icon);
            grid.append(&button);
            (icon, button)
        })
        .collect();
    editor.observe(move |_, symbol| {
        let current = match symbol.map(|symbol| &symbol.kind) {
            Some(SymbolKind::Icon(name)) => name.as_str(),
            _ => "",
        };
        for (icon, button) in &buttons {
            show_active(button, *icon == current);
        }
    });

    let query = Rc::new(RefCell::new(String::new()));
    let filter_query = query.clone();
    grid.set_filter_func(move |child| {
        usize::try_from(child.index())
            .ok()
            .and_then(|index| FOLDER_SYMBOLS.get(index))
            .is_some_and(|&(icon, label)| icon_matches(icon, label, &filter_query.borrow()))
    });
    let filtered = grid.downgrade();
    search.connect_changed(move |entry| {
        query.replace(entry.text().trim().to_lowercase());
        if let Some(grid) = filtered.upgrade() {
            grid.invalidate_filter();
        }
    });

    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .height_request(ICONS_HEIGHT)
        .child(&grid)
        .build()
}

/// Icons are found by their translated name, their English name and Lucide's own name.
fn icon_matches(icon: &str, label: &str, query: &str) -> bool {
    query.is_empty()
        || icon.trim_start_matches("strata-").contains(query)
        || label.to_lowercase().contains(query)
        || crate::i18n::tr(label).to_lowercase().contains(query)
}

/// Choosing the active icon again takes it off.
fn connect_icon(editor: &Rc<Editor>, button: &gtk::Button, icon: &'static str) {
    let weak = Rc::downgrade(editor);
    button.connect_clicked(move |_| {
        let Some(editor) = weak.upgrade() else {
            return;
        };
        let kind = SymbolKind::Icon(icon.to_owned());
        let remove = editor
            .style()
            .symbol()
            .is_some_and(|symbol| symbol.kind == kind);
        editor.edit(StyleEdit::Step, |_, symbol| {
            if remove {
                *symbol = None;
            } else {
                replace_kind(symbol, kind.clone());
            }
        });
    });
}

fn source_button(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&crate::i18n::tr(label));
    button.add_css_class("customize-emoji-button");
    button
}

/// Emoji, pictures and letters, with the button that takes any symbol off.
fn other_sources(editor: &Rc<Editor>) -> (gtk::Box, gtk::EmojiChooser) {
    let sources = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_homogeneous(true);
    let (emoji, chooser) = emoji_button(editor);
    let error = form_error_label();
    row.append(&emoji);
    row.append(&picture_button(editor, &error));
    if editor.targets.folders {
        row.append(&cover_button(editor, &error));
    }
    sources.append(&row);
    sources.append(&error);
    if editor.targets.folders {
        sources.append(&letters_entry(editor));
    }
    let remove = source_button("No symbol");
    let weak = Rc::downgrade(editor);
    remove.connect_clicked(move |_| {
        if let Some(editor) = weak.upgrade() {
            editor.edit(StyleEdit::Step, |_, symbol| *symbol = None);
        }
    });
    sources.append(&remove);
    editor.observe(move |_, symbol| remove.set_sensitive(symbol.is_some()));
    (sources, chooser)
}

fn emoji_button(editor: &Rc<Editor>) -> (gtk::Button, gtk::EmojiChooser) {
    let button = source_button("Choose Emoji…");
    button.update_property(&[gtk::accessible::Property::Description(&crate::i18n::tr(
        "Choose any emoji for this item",
    ))]);
    let chooser = gtk::EmojiChooser::new();
    chooser.add_css_class("customize-emoji-chooser");
    chooser.set_parent(&button);
    let opened = chooser.clone();
    button.connect_clicked(move |_| opened.popup());
    let attached = chooser.clone();
    button.connect_destroy(move |_| attached.unparent());

    let weak = Rc::downgrade(editor);
    chooser.connect_emoji_picked(move |chooser, emoji| {
        if let Some(editor) = weak.upgrade() {
            let kind = SymbolKind::Emoji(emoji.to_owned());
            editor.edit(StyleEdit::Step, |_, symbol| {
                replace_kind(symbol, kind.clone());
            });
        }
        chooser.popdown();
    });
    let shown = button.clone();
    editor.observe(move |_, symbol| {
        let label = match symbol.map(|symbol| &symbol.kind) {
            Some(SymbolKind::Emoji(emoji)) => {
                rust_i18n::t!("Emoji  %{emoji}", emoji = emoji).into_owned()
            }
            _ => crate::i18n::tr("Choose Emoji…"),
        };
        shown.set_label(&label);
    });
    (button, chooser)
}

fn show_error(label: &gtk::Label, message: Option<&str>) {
    label.set_text(&message.map(crate::i18n::tr).unwrap_or_default());
    label.set_visible(message.is_some());
}

fn picture_button(editor: &Rc<Editor>, error: &gtk::Label) -> gtk::Button {
    let button = source_button("Choose Picture…");
    let weak = Rc::downgrade(editor);
    let error = error.clone();
    button.connect_clicked(move |button| {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&crate::i18n::tr("Pictures")));
        for suffix in PICTURE_SUFFIXES {
            filter.add_suffix(suffix);
        }
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title(crate::i18n::tr("Choose Picture…"))
            .modal(true)
            .filters(&filters)
            .default_filter(&filter)
            .build();
        let window = button.root().and_downcast::<gtk::Window>();
        let (weak, error) = (weak.clone(), error.clone());
        dialog.open(window.as_ref(), gio::Cancellable::NONE, move |chosen| {
            if let Some(path) = chosen.ok().and_then(|file| file.path()) {
                use_picture(weak, path, error);
            }
        });
    });
    button
}

fn use_picture(editor: std::rc::Weak<Editor>, path: std::path::PathBuf, error: gtk::Label) {
    show_error(&error, None);
    pictures::add(path, move |added| match added {
        Ok(id) => {
            if let Some(editor) = editor.upgrade() {
                let kind = SymbolKind::Picture(id);
                editor.edit(StyleEdit::Step, |_, symbol| {
                    replace_kind(symbol, kind.clone());
                });
            }
        }
        Err(reason) => {
            tracing::warn!(%reason, "unable to use a picture as an icon");
            show_error(&error, Some("SFE could not read this picture."));
        }
    });
}

/// Gives each folder the cover picture found inside it.
fn cover_button(editor: &Rc<Editor>, error: &gtk::Label) -> gtk::Button {
    let button = source_button("Use Cover Inside");
    let weak = Rc::downgrade(editor);
    let error = error.clone();
    button.connect_clicked(move |button| {
        let Some(editor) = weak.upgrade() else {
            return;
        };
        show_error(&error, None);
        button.set_sensitive(false);
        let (weak, error, button) = (weak.clone(), error.clone(), button.clone());
        pictures::add_covers(editor.targets.paths.clone(), move |covers| {
            button.set_sensitive(true);
            if covers.is_empty() {
                show_error(
                    &error,
                    Some("No picture named cover, folder, poster or front was found inside."),
                );
            } else if let Some(editor) = weak.upgrade() {
                apply_covers(&editor, covers);
            }
        });
    });
    button
}

fn apply_covers(editor: &Editor, covers: Vec<(std::path::PathBuf, String)>) {
    let preferences = PreferenceManager::shared();
    let styles: Vec<_> = editor
        .targets
        .paths
        .iter()
        .map(|path| {
            let style = preferences.item_style(path);
            let cover = covers.iter().find(|(folder, _)| folder == path);
            let style = match cover {
                Some((_, id)) => {
                    let mut symbol = style.symbol();
                    replace_kind(&mut symbol, SymbolKind::Picture(id.clone()));
                    ItemStyle::new(&style.look(), symbol.as_ref())
                }
                None => style,
            };
            (path.clone(), style)
        })
        .collect();
    preferences.set_item_styles(styles, StyleEdit::Step);
    editor.refresh();
}

fn letters_entry(editor: &Rc<Editor>) -> gtk::Entry {
    let entry = form_entry();
    entry.set_max_length(3);
    entry.set_placeholder_text(Some(&crate::i18n::tr("Or type up to three letters")));
    let weak = Rc::downgrade(editor);
    entry.connect_changed(move |entry| {
        let Some(editor) = weak.upgrade() else {
            return;
        };
        let letters = SymbolKind::letters(&entry.text());
        editor.edit(StyleEdit::Slide, |_, symbol| match &letters {
            Some(letters) => replace_kind(symbol, letters.clone()),
            None => {
                if matches!(
                    symbol.as_ref().map(|symbol| &symbol.kind),
                    Some(SymbolKind::Letters(_))
                ) {
                    *symbol = None;
                }
            }
        });
    });
    let shown = entry.clone();
    editor.observe(move |_, symbol| {
        let letters = match symbol.map(|symbol| &symbol.kind) {
            Some(kind @ SymbolKind::Letters(_)) => Some(kind.clone()),
            _ => None,
        };
        // Text that already means these letters is left alone, so typing is never rewritten.
        if SymbolKind::letters(&shown.text()) != letters {
            shown.set_text(match &letters {
                Some(SymbolKind::Letters(letters)) => letters,
                _ => "",
            });
        }
    });
    entry
}

fn picture_fit(editor: &Rc<Editor>) -> gtk::Box {
    let section = build_section("Picture");
    let (control, buttons) = segmented_control(&["On the folder", "Instead of the folder"], 0);
    for (button, whole) in buttons.iter().zip([false, true]) {
        let weak = Rc::downgrade(editor);
        button.connect_toggled(move |button| {
            if let Some(editor) = weak.upgrade().filter(|_| button.is_active()) {
                editor.edit(StyleEdit::Step, |_, symbol| {
                    if let Some(symbol) = symbol {
                        symbol.whole = whole;
                    }
                });
            }
        });
    }
    section.append(&control);
    let shown = section.clone();
    editor.observe(move |_, symbol| {
        let picture = symbol.filter(|symbol| matches!(symbol.kind, SymbolKind::Picture(_)));
        shown.set_visible(picture.is_some());
        let whole = picture.is_some_and(|symbol| symbol.whole);
        buttons[usize::from(whole)].set_active(true);
    });
    section
}

fn symbol_color(editor: &Rc<Editor>) -> gtk::Box {
    let section = build_section("Symbol color");
    let weak = Rc::downgrade(editor);
    let bar = build_color_bar(ColorRole::Symbol, &editor.targets, move |color| {
        if let Some(editor) = weak.upgrade() {
            editor.edit(StyleEdit::Step, |_, symbol| {
                if let Some(symbol) = symbol {
                    symbol.ink = color.as_ref().map(|color| color.hex().to_owned());
                }
            });
        }
    });
    section.append(&bar.container);
    let (selection, shown) = (bar.selection, section.clone());
    editor.observe(move |_, symbol| {
        let inked = symbol
            .filter(|symbol| matches!(symbol.kind, SymbolKind::Icon(_) | SymbolKind::Letters(_)));
        shown.set_visible(inked.is_some());
        let ink = inked.and_then(|symbol| symbol.ink.as_deref());
        selection.update_active(ink.and_then(super::color_page::known_color));
    });
    section
}

struct Slider {
    label: &'static str,
    range: (i32, i32),
    read: fn(&FolderSymbol) -> i32,
    write: fn(&mut FolderSymbol, i32),
}

static SLIDERS: [Slider; 4] = [
    Slider {
        label: "Size",
        range: FolderSymbol::SIZES,
        read: |symbol| symbol.size,
        write: |symbol, value| symbol.size = value,
    },
    Slider {
        label: "Left and right",
        range: FolderSymbol::OFFSETS,
        read: |symbol| symbol.x,
        write: |symbol, value| symbol.x = value,
    },
    Slider {
        label: "Up and down",
        range: FolderSymbol::OFFSETS,
        read: |symbol| symbol.y,
        write: |symbol, value| symbol.y = value,
    },
    Slider {
        label: "Rotation",
        range: FolderSymbol::ANGLES,
        read: |symbol| symbol.angle,
        write: |symbol, value| symbol.angle = value,
    },
];

fn placement(editor: &Rc<Editor>) -> gtk::Box {
    let section = build_section("Placement");
    let grid = gtk::Grid::new();
    grid.set_row_spacing(4);
    grid.set_column_spacing(10);
    for (row, slider) in (0..).zip(&SLIDERS) {
        let label = gtk::Label::new(Some(&crate::i18n::tr(slider.label)));
        label.set_xalign(0.0);
        let scale = placement_scale(editor, slider);
        crate::ui::accessibility::set_labelled_by(&scale, &[label.upcast_ref()]);
        grid.attach(&label, 0, row, 1, 1);
        grid.attach(&scale, 1, row, 1, 1);
    }
    section.append(&grid);
    let reset = source_button("Reset Placement");
    let weak = Rc::downgrade(editor);
    reset.connect_clicked(move |_| {
        if let Some(editor) = weak.upgrade() {
            editor.edit(StyleEdit::Step, |_, symbol| {
                if let Some(symbol) = symbol {
                    let usual = FolderSymbol::new(symbol.kind.clone());
                    for slider in &SLIDERS {
                        (slider.write)(symbol, (slider.read)(&usual));
                    }
                }
            });
        }
    });
    section.append(&reset);
    let shown = section.clone();
    editor.observe(move |_, symbol| shown.set_visible(symbol.is_some()));
    section
}

fn placement_scale(editor: &Rc<Editor>, slider: &'static Slider) -> gtk::Scale {
    let (low, high) = slider.range;
    let scale = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        f64::from(low),
        f64::from(high),
        1.0,
    );
    scale.add_css_class("icons-thumbnail-scale");
    scale.set_draw_value(false);
    scale.set_hexpand(true);
    disable_scale_long_press_zoom(&scale);
    disable_scale_wheel(&scale);
    let weak = Rc::downgrade(editor);
    scale.connect_value_changed(move |scale| {
        if let Some(editor) = weak.upgrade() {
            let value = scale.value().round() as i32;
            editor.edit(StyleEdit::Slide, |_, symbol| {
                if let Some(symbol) = symbol {
                    (slider.write)(symbol, value);
                }
            });
        }
    });
    let shown = scale.clone();
    editor.observe(move |_, symbol| {
        if let Some(symbol) = symbol {
            shown.set_value(f64::from((slider.read)(symbol)));
        }
    });
    scale
}
