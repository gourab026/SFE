// SPDX-License-Identifier: MIT

//! Find Duplicates: a folder's identical files, with chosen copies sent to the Trash.

use std::{path::PathBuf, rc::Rc};

use gtk::prelude::*;

use super::ViewState;
use crate::{
    model::Location,
    ui::{
        controls::{ModalLayout, ModalTone, modal_layout_with_tone, segmented_control},
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus, show_error_dialog,
        },
    },
};

mod similar;
mod view;

use similar::SimilarView;
use view::DuplicatesView;

impl ViewState {
    pub(super) fn show_duplicates(self: &Rc<Self>, root: PathBuf) {
        if crate::adapters::mount_watch::latest().is_remote_share(&root) {
            show_error_dialog(
                &self.overlay,
                &crate::i18n::tr("Find Duplicates"),
                &crate::i18n::tr("Duplicates can only be found on this computer's drives."),
            );
            return;
        }
        let Some(ModalHost {
            overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return;
        };
        let layout = modal_layout_with_tone(
            crate::assets::icons::COPY,
            &crate::i18n::tr("Find Duplicates"),
            &super::paths::compact_display_path(&Location::local(root.clone())),
            &crate::i18n::tr("Move to Trash"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("duplicates-dialog");
        layout.confirm.add_css_class("danger");
        layout
            .subtitle
            .set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        layout.body.add_css_class("duplicates-body");
        let (view, similar) = tabs(&layout, root);

        let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let close: Rc<dyn Fn()> = {
            let (layer, overlay) = (layer.clone(), overlay.clone());
            let (view, similar) = (view.clone(), similar.0.clone());
            Rc::new(move || {
                view.stop();
                similar.stop();
                dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref());
            })
        };
        for button in [&layout.close, &layout.cancel] {
            let close = close.clone();
            button.connect_clicked(move |_| close());
        }
        let escaped = close.clone();
        close_on_escape(&layer, move || escaped());
        let confirmed = view.clone();
        let trash = self.trash_and_close(&close);
        layout
            .confirm
            .connect_clicked(move |_| confirmed.confirm(trash.clone()));
        let (similar, trash_photos) = similar;
        let trash = self.trash_and_close(&close);
        trash_photos.connect_clicked(move |_| similar.confirm(trash.clone()));
        focus_modal_layer(&layer);
        view.start();
    }

    fn trash_and_close(
        self: &Rc<Self>,
        close: &Rc<dyn Fn()>,
    ) -> impl Fn(Vec<PathBuf>) + Clone + 'static {
        let (weak, close) = (Rc::downgrade(self), close.clone());
        move |paths| {
            let Some(state) = weak.upgrade().filter(|_| !paths.is_empty()) else {
                return;
            };
            close();
            state.trash_dropped_locations(paths.into_iter().map(Location::local).collect());
        }
    }
}

/// Fills the dialog with the two searches. Each has its own button to the Trash.
fn tabs(
    layout: &ModalLayout,
    root: PathBuf,
) -> (Rc<DuplicatesView>, (Rc<SimilarView>, gtk::Button)) {
    let trash_photos = gtk::Button::with_label(&crate::i18n::tr("Move to Trash"));
    trash_photos.add_css_class("action-dialog-confirm");
    trash_photos.add_css_class("danger");
    layout.actions.append(&trash_photos);
    let view = DuplicatesView::new(root.clone(), layout.confirm.clone());
    let similar = SimilarView::new(root, trash_photos.clone());

    let (control, choices) = segmented_control(&["Identical files", "Similar photos"], 0);
    control.set_halign(gtk::Align::Start);
    layout.body.append(&control);
    for (choice, widget, button) in [
        (&choices[0], &view.widget, &layout.confirm),
        (&choices[1], &similar.widget, &trash_photos),
    ] {
        layout.body.append(widget);
        for shown in [widget.upcast_ref::<gtk::Widget>(), button.upcast_ref()] {
            choice
                .bind_property("active", shown, "visible")
                .sync_create()
                .build();
        }
    }
    let opened = similar.clone();
    choices[1].connect_toggled(move |choice| {
        if choice.is_active() {
            opened.start();
        }
    });
    (view, (similar, trash_photos))
}
