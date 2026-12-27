// SPDX-License-Identifier: MIT

//! Undo History: what Undo and Redo would take back, in the order they would do it.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gtk::{glib, prelude::*};

use super::{BrowserView, ViewState, paths::compact_display_path};
use crate::{
    app::{UndoAction, UndoStep, undo_steps},
    assets::icons,
    i18n::{count, tr},
    model::Location,
    services::image_rotation::Turn,
    ui::{
        controls::{ModalTone, modal_layout_with_tone},
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus,
        },
    },
};

/// Undo runs in the background and in other windows, so an open list keeps up with it.
const REFRESH_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Clone, Default, PartialEq)]
struct History {
    undo: Vec<UndoStep>,
    redo: Vec<UndoStep>,
}

impl History {
    fn read() -> Self {
        Self {
            undo: undo_steps(false),
            redo: undo_steps(true),
        }
    }

    fn running(&self) -> bool {
        self.undo.iter().chain(&self.redo).any(|step| step.running)
    }
}

struct HistoryView {
    status: gtk::Label,
    list: gtk::Box,
    scroll: gtk::ScrolledWindow,
    undo: gtk::Button,
    redo: gtk::Button,
    shown: RefCell<Option<History>>,
}

impl HistoryView {
    fn new(body: &gtk::Box, undo: &gtk::Button) -> Rc<Self> {
        let status = gtk::Label::new(None);
        status.add_css_class("undo-history-status");
        status.set_xalign(0.0);
        status.set_wrap(true);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.set_accessible_role(gtk::AccessibleRole::List);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(380)
            .build();
        body.append(&status);
        body.append(&scroll);
        let redo = gtk::Button::with_label(&tr("Redo"));
        redo.add_css_class("action-dialog-cancel");
        if let Some(actions) = undo.parent().and_downcast::<gtk::Box>() {
            actions.insert_child_after(&redo, undo.prev_sibling().as_ref());
        }
        Rc::new(Self {
            status,
            list,
            scroll,
            undo: undo.clone(),
            redo,
            shown: RefCell::default(),
        })
    }

    fn refresh(&self) {
        let history = History::read();
        if self.shown.borrow().as_ref() == Some(&history) {
            return;
        }
        while let Some(row) = self.list.first_child() {
            self.list.remove(&row);
        }
        for step in history.redo.iter().rev() {
            self.list.append(&step_row(step, true));
        }
        for step in &history.undo {
            self.list.append(&step_row(step, false));
        }
        let empty = history.undo.is_empty() && history.redo.is_empty();
        self.status.set_text(&if empty {
            tr("Nothing to undo yet. File changes you make in SFE are listed here until you close it.")
        } else {
            tr("Undo takes back the newest change first.")
        });
        self.scroll.set_visible(!empty);
        let idle = !history.running();
        self.undo.set_sensitive(idle && !history.undo.is_empty());
        self.redo.set_sensitive(idle && !history.redo.is_empty());
        self.shown.replace(Some(history));
    }
}

fn step_row(step: &UndoStep, undone: bool) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("undo-history-row");
    row.set_accessible_role(gtk::AccessibleRole::ListItem);
    row.append(&crate::assets::primary_icon(step_icon(step), 15));
    let text = gtk::Label::new(Some(&step_text(step)));
    text.set_xalign(0.0);
    text.set_hexpand(true);
    text.set_wrap(true);
    text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    row.append(&text);
    if undone {
        row.add_css_class("undone");
        row.append(&gtk::Label::new(Some(&tr("Undone"))));
    }
    row
}

fn step_icon(step: &UndoStep) -> &'static str {
    match step.action {
        UndoAction::Trashed => icons::TRASH,
        UndoAction::MovedTo(_) => icons::FOLDER_INPUT,
        UndoAction::AddedTo(_) => icons::PLUS,
        UndoAction::RenamedTo(_) => icons::PENCIL,
        UndoAction::GroupedInto(_) => icons::FOLDER_PLUS,
        UndoAction::Rotated(Turn::Left) => icons::ROTATE_CCW,
        UndoAction::Rotated(Turn::Right) => icons::ROTATE_CW,
    }
}

fn step_text(step: &UndoStep) -> String {
    let what = if step.items == 1 {
        step.first.display_name()
    } else {
        count("items", step.items)
    };
    let shown = |folder: &Option<Location>| {
        folder
            .as_ref()
            .map_or_else(String::new, compact_display_path)
    };
    match &step.action {
        UndoAction::Trashed => rust_i18n::t!("Moved to Trash: %{items}", items = what),
        UndoAction::MovedTo(folder) => rust_i18n::t!(
            "Moved to %{folder}: %{items}",
            folder = shown(folder),
            items = what
        ),
        UndoAction::AddedTo(folder) => rust_i18n::t!(
            "Added to %{folder}: %{items}",
            folder = shown(folder),
            items = what
        ),
        UndoAction::RenamedTo(name) if step.items == 1 => {
            rust_i18n::t!("Renamed to “%{name}”: %{items}", name = name, items = what)
        }
        UndoAction::RenamedTo(_) => rust_i18n::t!("Renamed: %{items}", items = what),
        UndoAction::GroupedInto(folder) => rust_i18n::t!(
            "Moved to the new folder “%{name}”: %{items}",
            name = folder.display_name(),
            items = what
        ),
        UndoAction::Rotated(Turn::Left) => rust_i18n::t!("Rotated left: %{items}", items = what),
        UndoAction::Rotated(Turn::Right) => rust_i18n::t!("Rotated right: %{items}", items = what),
    }
    .into_owned()
}

impl BrowserView {
    pub(in crate::ui) fn show_undo_history(&self) {
        self.state.show_undo_history();
    }
}

impl ViewState {
    pub(super) fn show_undo_history(self: &Rc<Self>) {
        let Some(ModalHost {
            overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return;
        };
        let layout = modal_layout_with_tone(
            icons::UNDO_2,
            &tr("Undo history"),
            &tr("File changes, newest first"),
            &tr("Undo"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("undo-history-dialog");
        layout.cancel.set_label(&tr("Close"));
        let view = HistoryView::new(&layout.body, &layout.confirm);
        view.refresh();

        let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let close: Rc<dyn Fn()> = {
            let (layer, overlay) = (layer.clone(), overlay.clone());
            Rc::new(move || dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref()))
        };
        for button in [&layout.close, &layout.cancel] {
            let close = close.clone();
            button.connect_clicked(move |_| close());
        }
        close_on_escape(&layer, move || close());
        self.connect_replay(&view.undo, &view, BrowserView::undo_last_operation);
        self.connect_replay(&view.redo, &view, BrowserView::redo_last_operation);
        focus_modal_layer(&layer);
        let weak_layer = layer.downgrade();
        glib::timeout_add_local(REFRESH_INTERVAL, move || {
            if weak_layer
                .upgrade()
                .is_none_or(|layer| layer.parent().is_none())
            {
                return glib::ControlFlow::Break;
            }
            view.refresh();
            glib::ControlFlow::Continue
        });
    }

    fn connect_replay(
        self: &Rc<Self>,
        button: &gtk::Button,
        view: &Rc<HistoryView>,
        replay: fn(&BrowserView) -> bool,
    ) {
        let (weak, view) = (Rc::downgrade(self), Rc::downgrade(view));
        button.connect_clicked(move |_| {
            if let (Some(state), Some(view)) = (weak.upgrade(), view.upgrade()) {
                replay(&BrowserView { state });
                view.refresh();
            }
        });
    }
}
