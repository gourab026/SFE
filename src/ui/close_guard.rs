// SPDX-License-Identifier: MIT

use gtk::{glib, prelude::*};
use std::{cell::RefCell, rc::Rc};

mod stopping;

pub(super) use stopping::{Asked, Stoppable, finish_operations_before_exit};

pub(super) struct CloseBlocker {
    pub(super) title: String,
    pub(super) detail: String,
    /// Set where the close may go on once this has stopped.
    pub(super) stop: Option<Stoppable>,
}

impl CloseBlocker {
    pub(super) fn refuse(&self, window: &gtk::Window) {
        super::modal::show_error_dialog(window, &self.title, &self.detail);
    }

    /// Refuses, or asks whether to stop what runs and then `close`.
    pub(super) fn show(&self, window: &gtk::Window, asked: &Asked, close: impl Fn() + 'static) {
        match &self.stop {
            Some(stop) => {
                let close: Rc<dyn Fn()> = Rc::new(close);
                stopping::ask(window, stop.clone(), (asked, close));
            }
            None => self.refuse(window),
        }
    }
}

pub(super) fn operations_active(stop: Option<Stoppable>) -> CloseBlocker {
    CloseBlocker {
        title: crate::i18n::tr("File operations are still active"),
        detail: crate::i18n::tr(
            "Wait for these operations to finish, or cancel them before closing this tab or window. Cancellation does not undo completed changes.",
        ),
        stop,
    }
}

/// Receives whether the application would exit once this window closes.
type Guard = Rc<dyn Fn(bool) -> Option<CloseBlocker>>;

thread_local! {
    static GUARDS: RefCell<Vec<(glib::WeakRef<gtk::Window>, Guard)>> =
        const { RefCell::new(Vec::new()) };
}

/// Registers a close refusal that application-wide closes (restart) can query
/// before closing any window.
pub(super) fn install(
    window: &impl IsA<gtk::Window>,
    guard: impl Fn(bool) -> Option<CloseBlocker> + 'static,
) {
    let window = window.upcast_ref::<gtk::Window>();
    let guard: Guard = Rc::new(guard);
    GUARDS.with(|guards| {
        let mut guards = guards.borrow_mut();
        guards.retain(|(window, _)| window.upgrade().is_some());
        guards.push((window.downgrade(), guard.clone()));
    });
    let asked = Asked::default();
    window.connect_close_request(move |window| {
        // Closed again while it cleans up: `finish_operations_before_exit` sees that through.
        if asked.is_stopping() {
            return glib::Propagation::Proceed;
        }
        let closing_application = window
            .application()
            .is_some_and(|application| application.windows().len() == 1);
        match guard(closing_application) {
            Some(blocker) => {
                let weak = window.downgrade();
                blocker.show(window, &asked, move || {
                    if let Some(window) = weak.upgrade() {
                        window.close();
                    }
                });
                glib::Propagation::Stop
            }
            None => glib::Propagation::Proceed,
        }
    });
}

pub(super) fn application_blocker(
    application: &gtk::Application,
) -> Option<(gtk::Window, CloseBlocker)> {
    let windows = application.windows();
    let guards = GUARDS.with(|guards| guards.borrow().clone());
    let blocked = guards.into_iter().find_map(|(window, guard)| {
        let window = window.upgrade().filter(|window| windows.contains(window))?;
        guard(true).map(|blocker| (window, blocker))
    });
    // Quitting ends even the cleanup of an operation whose window has closed.
    blocked.or_else(|| {
        let window = application.active_window()?;
        crate::services::file_activity::any_operation().then(|| (window, operations_active(None)))
    })
}
