// SPDX-License-Identifier: MIT

//! Closing while files are copied or moved: asks first, and lets a stopped transfer remove its
//! unfinished files before the application exits. Killed halfway, a copy onto a pendrive leaves
//! a hidden file that fills it.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gio, glib, prelude::*};

use crate::{
    i18n::tr,
    services::file_activity,
    ui::{
        controls::{
            ModalLayout, ModalTone, focus_button, message_dialog_description,
            message_dialog_layout, set_modal_loading, stack_actions_when_constrained,
        },
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer_then, modal_layer, remember_modal_focus,
        },
    },
};

type AfterDismiss = Option<Rc<dyn Fn()>>;

const POLL: Duration = Duration::from_millis(100);
/// A drive that no longer answers must not keep an invisible process around for good.
const LONGEST_CLEANUP: Duration = Duration::from_secs(60);

/// Copies and moves a close would cut short.
#[derive(Clone)]
pub(in crate::ui) struct Stoppable {
    pub(in crate::ui) cancel: Rc<dyn Fn()>,
    pub(in crate::ui) running: Rc<dyn Fn() -> bool>,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Stage {
    #[default]
    Idle,
    Asking,
    Stopping,
}

/// How far one window's question has come.
#[derive(Clone, Default)]
pub(in crate::ui) struct Asked(Rc<Cell<Stage>>);

impl Asked {
    pub(super) fn is_stopping(&self) -> bool {
        self.0.get() == Stage::Stopping
    }
}

pub(super) fn ask(window: &gtk::Window, stop: Stoppable, (asked, close): (&Asked, Rc<dyn Fn()>)) {
    if asked.0.get() != Stage::Idle {
        return;
    }
    let Some(ModalHost {
        overlay,
        blurred_root,
    }) = ModalHost::blurred_for(window)
    else {
        return;
    };
    asked.0.set(Stage::Asking);
    let layout = question();
    let layer = modal_layer(
        &layout.content,
        &overlay,
        blurred_root.clone(),
        Some(Rc::new(|| true)),
    );
    remember_modal_focus(&layer, &overlay);
    overlay.add_overlay(&layer);

    let dismiss: Rc<dyn Fn(AfterDismiss)> = {
        let (asked, layer) = (asked.clone(), layer.clone());
        Rc::new(move |then| {
            asked.0.set(Stage::Idle);
            dismiss_modal_layer_then(&layer, &overlay, blurred_root.as_ref(), move || {
                if let Some(then) = then {
                    then();
                }
            });
        })
    };
    let keep = {
        let (asked, dismiss) = (asked.clone(), dismiss.clone());
        move || {
            if asked.0.get() == Stage::Asking {
                dismiss(None);
            }
        }
    };
    for button in [&layout.cancel, &layout.close] {
        let keep = keep.clone();
        button.connect_clicked(move |_| keep());
    }
    close_on_escape(&layer, keep);
    focus_button(&layout.cancel);

    let asked = asked.clone();
    let shown = Shown::of(&layout);
    layout.confirm.connect_clicked(move |_| {
        if asked.0.replace(Stage::Stopping) == Stage::Stopping {
            return;
        }
        shown.show_stopping();
        (stop.cancel)();
        let (stop, dismiss, close) = (stop.clone(), dismiss.clone(), close.clone());
        glib::timeout_add_local(POLL, move || {
            if (stop.running)() {
                return glib::ControlFlow::Continue;
            }
            dismiss(Some(close.clone()));
            glib::ControlFlow::Break
        });
    });
}

fn question() -> ModalLayout {
    let layout = message_dialog_layout(
        crate::assets::icons::TRIANGLE_ALERT,
        &tr("Files are still being copied or moved"),
        &tr("Closing now stops this before it is finished."),
        &tr("Stop and close"),
        ModalTone::Danger,
    );
    layout.cancel.set_label(&tr("Keep copying"));
    stack_actions_when_constrained(&layout);
    layout.body.append(&message_dialog_description(&tr(
        "If you stop, finished items stay and the unfinished one is removed. Files that were not moved yet stay where they are.",
    )));
    layout
}

struct Shown {
    status: glib::WeakRef<gtk::Label>,
    loading: glib::WeakRef<gtk::Spinner>,
    buttons: [glib::WeakRef<gtk::Button>; 3],
}

impl Shown {
    fn of(layout: &ModalLayout) -> Self {
        Self {
            status: layout.subtitle.downgrade(),
            loading: layout.loading.downgrade(),
            buttons: [&layout.cancel, &layout.close, &layout.confirm].map(ObjectExt::downgrade),
        }
    }

    fn show_stopping(&self) {
        let text = tr("Stopping and removing the unfinished files…");
        if let Some(status) = self.status.upgrade() {
            status.set_text(&text);
        }
        if let Some(loading) = self.loading.upgrade() {
            set_modal_loading(&loading, true, Some(&text));
        }
        for button in self.buttons.iter().filter_map(glib::WeakRef::upgrade) {
            button.set_sensitive(false);
        }
    }
}

/// Holds the application, which otherwise exits with its last window, until cancelled
/// operations have cleaned up.
pub(in crate::ui) fn finish_operations_before_exit() {
    if !file_activity::any_operation() {
        return;
    }
    let Some(application) = gio::Application::default() else {
        return;
    };
    let held = Cell::new(Some(application.hold()));
    let started = Instant::now();
    glib::timeout_add_local(POLL, move || {
        if file_activity::any_operation() && started.elapsed() < LONGEST_CLEANUP {
            return glib::ControlFlow::Continue;
        }
        held.take();
        glib::ControlFlow::Break
    });
}
