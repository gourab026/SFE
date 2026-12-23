// SPDX-License-Identifier: MIT

//! What a new user sees once: useful features that start switched off.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{
    browser::BrowserView,
    controls::modal_layout,
    keys::{Keys, bindings::REFERENCE},
    modal::{
        ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
        remember_modal_focus,
    },
    preferences::PreferenceManager,
    settings::append_first_launch_options,
    shortcut_reference::with_keys,
};
use crate::{assets::icons, i18n::tr};

/// Shows the page over `view` on the very first launch and never again.
pub(crate) fn show_once(view: &BrowserView) {
    let preferences = PreferenceManager::shared();
    // A settings file means SFE was used before this page existed.
    let new_user = !preferences.welcomed() && preferences.is_first_launch();
    #[cfg(feature = "qa")]
    let new_user = new_user && !std::env::args().any(|argument| argument == "--qa");
    if !new_user {
        return;
    }
    let view = view.downgrade();
    glib::idle_add_local_full(glib::Priority::LOW, move || {
        if let Some(view) = view.upgrade()
            && show(&view)
        {
            PreferenceManager::shared().set_welcomed(true);
        }
        glib::ControlFlow::Break
    });
}

fn show(view: &BrowserView) -> bool {
    let Some(ModalHost {
        overlay,
        blurred_root,
    }) = ModalHost::blurred_for(&view.overlay())
    else {
        return false;
    };
    let layout = modal_layout(
        icons::FOLDER_OPEN,
        &tr("Welcome to SFE"),
        &tr("These features start switched off. Turn on what you want."),
        &tr("Start browsing"),
    );
    layout.content.add_css_class("welcome-dialog");
    layout.cancel.set_visible(false);
    append_first_launch_options(&layout.body);
    let note = super::controls::form_label(&with_keys(
        "Settings has the rest, and %{keys} lists every shortcut.",
        Keys::One(REFERENCE.shown()),
    ));
    note.set_wrap(true);
    layout.body.append(&note);

    let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
    remember_modal_focus(&layer, &overlay);
    overlay.add_overlay(&layer);
    let close: Rc<dyn Fn()> = {
        let layer = layer.clone();
        Rc::new(move || dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref()))
    };
    for button in [&layout.close, &layout.confirm] {
        let close = close.clone();
        button.connect_clicked(move |_| close());
    }
    close_on_escape(&layer, move || close());
    focus_modal_layer(&layer);
    true
}

#[cfg(test)]
mod tests;
