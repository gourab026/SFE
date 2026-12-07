// SPDX-License-Identifier: MIT

//! Optional colors for single interface parts. A part stays unset, and follows the
//! theme's own colors, until the user picks a color for it.

use std::{cell::RefCell, rc::Rc};

use gtk::{gdk, prelude::*};

use super::PreviewState;
use crate::ui::theme::{ThemeManager, ThemeTokens, color_to_hex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PartField {
    FolderIcon,
    FileIcon,
    Selection,
    DropTarget,
    ControlBorder,
}

impl PartField {
    pub(super) const ALL: [(&'static str, Self); 5] = [
        ("Folder icons", Self::FolderIcon),
        ("File icons", Self::FileIcon),
        ("Selection highlight", Self::Selection),
        ("Drop target", Self::DropTarget),
        ("Button frames", Self::ControlBorder),
    ];

    pub(super) fn slot(self, tokens: &mut ThemeTokens) -> &mut Option<String> {
        match self {
            Self::FolderIcon => &mut tokens.folder_icon,
            Self::FileIcon => &mut tokens.file_icon,
            Self::Selection => &mut tokens.selection,
            Self::DropTarget => &mut tokens.drop_target,
            Self::ControlBorder => &mut tokens.control_border,
        }
    }

    /// The color an unset part shows, approximating its stylesheet fallback on the
    /// theme background.
    pub(super) fn fallback(self, tokens: &ThemeTokens) -> String {
        match self {
            Self::FolderIcon | Self::FileIcon => tokens.accent.clone(),
            Self::Selection => mix(&tokens.accent, &tokens.background, 0.22),
            Self::DropTarget => mix(&tokens.highlight, &tokens.background, 0.72),
            Self::ControlBorder => tokens.background.clone(),
        }
    }
}

fn mix(over: &str, under: &str, amount: f32) -> String {
    let (Ok(over), Ok(under)) = (gdk::RGBA::parse(over), gdk::RGBA::parse(under)) else {
        return over.to_owned();
    };
    let blend = |top: f32, bottom: f32| top * amount + bottom * (1.0 - amount);
    let mixed = gdk::RGBA::new(
        blend(over.red(), under.red()),
        blend(over.green(), under.green()),
        blend(over.blue(), under.blue()),
        1.0,
    );
    color_to_hex(&mixed.to_string())
}

struct PartRow {
    field: PartField,
    picker: gtk::ColorDialogButton,
    status: gtk::Label,
    reset: gtk::Button,
}

/// Reacts to every change in the draft.
pub(super) type DraftChanged = Rc<dyn Fn(&ThemeTokens)>;

/// The part rows; `sync` shows the draft's values after any change to it.
#[derive(Clone)]
pub(super) struct PartPickers {
    pub(super) grid: gtk::FlowBox,
    rows: Rc<Vec<PartRow>>,
    preview: PreviewState,
    changed: DraftChanged,
}

impl PartPickers {
    pub(super) fn sync(&self, tokens: &mut ThemeTokens) {
        let was_syncing = self.preview.syncing.replace(true);
        for row in self.rows.iter() {
            let chosen = row.field.slot(tokens).clone();
            let shown = chosen
                .clone()
                .unwrap_or_else(|| row.field.fallback(tokens));
            if let Ok(color) = gdk::RGBA::parse(&shown) {
                row.picker.set_rgba(&color);
            }
            row.status.set_visible(chosen.is_none());
            row.reset.set_visible(chosen.is_some());
        }
        self.preview.syncing.set(was_syncing);
        (self.changed)(tokens);
    }
}

pub(super) fn part_fields(
    manager: &Rc<ThemeManager>,
    values: &Rc<RefCell<ThemeTokens>>,
    preview: &PreviewState,
    changed: DraftChanged,
) -> (gtk::Box, PartPickers) {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    section.add_css_class("theme-part-fields");
    let title = gtk::Label::new(Some(&crate::i18n::tr("Interface parts")));
    title.add_css_class("settings-option-title");
    title.set_xalign(0.0);
    section.append(&title);
    let grid = gtk::FlowBox::builder()
        .column_spacing(18)
        .row_spacing(10)
        .max_children_per_line(3)
        .min_children_per_line(1)
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .build();
    let rows: Vec<PartRow> = PartField::ALL
        .into_iter()
        .map(|(label, field)| {
            let row = part_row(label, field);
            let cell = gtk::FlowBoxChild::builder().child(&row.0).build();
            crate::ui::accessibility::set_label(&cell, &crate::i18n::tr(label));
            grid.insert(&cell, -1);
            row.1
        })
        .collect();
    section.append(&grid);
    let pickers = PartPickers {
        grid,
        rows: Rc::new(rows),
        preview: preview.clone(),
        changed,
    };
    for index in 0..pickers.rows.len() {
        connect_part_row(index, &pickers, manager, values);
    }
    pickers.sync(&mut values.borrow_mut());
    (section, pickers)
}

fn part_row(label_text: &str, field: PartField) -> (gtk::Box, PartRow) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    let label_text = crate::i18n::tr(label_text);
    let dialog = gtk::ColorDialog::builder()
        .title(rust_i18n::t!("%{label_text} color", label_text = label_text).into_owned())
        .with_alpha(false)
        .build();
    let picker = gtk::ColorDialogButton::new(Some(dialog));
    picker.add_css_class("theme-color-picker");
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    let label = gtk::Label::new(Some(&label_text));
    label.set_xalign(0.0);
    label.add_css_class("settings-word-wrap");
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::Word);
    let status = gtk::Label::new(Some(&crate::i18n::tr("Theme default")));
    status.set_xalign(0.0);
    status.add_css_class("settings-option-description");
    text.append(&label);
    text.append(&status);
    let reset = gtk::Button::with_label(&crate::i18n::tr("Use theme default"));
    reset.add_css_class("flat");
    reset.add_css_class("theme-part-reset");
    reset.set_valign(gtk::Align::Center);
    crate::ui::accessibility::set_labelled_by(&picker, &[label.upcast_ref()]);
    row.append(&picker);
    row.append(&text);
    row.append(&reset);
    (
        row,
        PartRow {
            field,
            picker,
            status,
            reset,
        },
    )
}

fn connect_part_row(
    index: usize,
    pickers: &PartPickers,
    manager: &Rc<ThemeManager>,
    values: &Rc<RefCell<ThemeTokens>>,
) {
    let row = &pickers.rows[index];
    let field = row.field;
    let changed = {
        let (manager, values, pickers) = (manager.clone(), values.clone(), pickers.clone());
        move |color: Option<String>| {
            *field.slot(&mut values.borrow_mut()) = color;
            pickers.sync(&mut values.borrow_mut());
            if let Some(generation) = manager.preview(&values.borrow()) {
                pickers.preview.applied.set(Some(generation));
            }
        }
    };
    let preview = pickers.preview.clone();
    let on_pick = changed.clone();
    row.picker.connect_rgba_notify(move |picker| {
        if !preview.syncing.get() {
            on_pick(Some(color_to_hex(&picker.rgba().to_string())));
        }
    });
    row.reset.connect_clicked(move |_| changed(None));
}
