// SPDX-License-Identifier: MIT

//! Keeps the computer awake while an operation runs, and has the desktop ask before it ends
//! the session.

use gtk::{gio, prelude::*};

use super::FileProgressState;

pub(super) struct Awake {
    application: gtk::Application,
    cookie: u32,
}

impl Awake {
    fn keep(overlay: &gtk::Overlay) -> Option<Self> {
        let application = gio::Application::default().and_downcast::<gtk::Application>()?;
        let window = overlay.root().and_downcast::<gtk::Window>();
        let cookie = application.inhibit(
            window.as_ref(),
            gtk::ApplicationInhibitFlags::SUSPEND | gtk::ApplicationInhibitFlags::LOGOUT,
            Some(&crate::i18n::tr("File operations are still active")),
        );
        // Built only for a real cookie, as dropping it gives the cookie back.
        (cookie != 0).then(|| Self {
            application,
            cookie,
        })
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.application.uninhibit(self.cookie);
    }
}

impl FileProgressState {
    pub(super) fn keep_awake(&self) {
        if self.awake.borrow().is_none() {
            self.awake.replace(Awake::keep(&self.overlay));
        }
    }
}
