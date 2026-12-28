// SPDX-License-Identifier: MIT

//! Offers to go on with copies that a crash or a missing drive cut off.

use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use gtk::{gio, gio::prelude::*, glib};

use crate::{
    i18n::tr,
    services::InterruptedCopy,
    ui::{browser::BrowserView, modal::show_error_dialog, notice},
};

/// A drive's folder is there a moment after the drive is.
const SETTLED: Duration = Duration::from_secs(3);

type View = Box<dyn Fn() -> Option<BrowserView>>;

#[derive(Default)]
struct Hub {
    windows: RefCell<Vec<View>>,
    monitor: OnceCell<gio::VolumeMonitor>,
    waiting: Cell<bool>,
    /// Copies whose question is on the screen.
    asked: RefCell<HashSet<PathBuf>>,
}

thread_local! {
    static HUB: Hub = Hub::default();
}

/// Asks in `view`'s window, now and whenever a drive is connected.
pub(super) fn follow(view: impl Fn() -> Option<BrowserView> + 'static) {
    HUB.with(|hub| {
        hub.windows.borrow_mut().push(Box::new(view));
        hub.monitor.get_or_init(|| {
            let monitor = gio::VolumeMonitor::get();
            monitor.connect_mount_added(|_, _| check_soon());
            check_soon();
            monitor
        });
    });
}

fn check_soon() {
    if HUB.with(|hub| hub.waiting.replace(true)) {
        return;
    }
    glib::timeout_add_local_once(SETTLED, || {
        HUB.with(|hub| hub.waiting.set(false));
        check();
    });
}

fn open_view() -> Option<BrowserView> {
    HUB.with(|hub| {
        let mut windows = hub.windows.borrow_mut();
        windows.retain(|view| view().is_some());
        windows.iter().find_map(|view| view())
    })
}

fn check() {
    if let Some(view) = open_view() {
        let browser = view.browser();
        browser.interrupted_copies(Box::new(move |copies| {
            for copy in copies.into_iter().filter(|copy| copy.ready) {
                if HUB.with(|hub| hub.asked.borrow_mut().insert(copy.record.clone())) {
                    ask(&view, copy);
                }
            }
        }));
    }
}

fn answered(copy: &InterruptedCopy) {
    HUB.with(|hub| hub.asked.borrow_mut().remove(&copy.record));
}

fn question(copy: &InterruptedCopy) -> String {
    let name = copy
        .sources
        .first()
        .map(crate::model::Location::display_name)
        .unwrap_or_default();
    let folder = copy.destination.display_name();
    match (copy.moving, copy.sources.len() > 1) {
        (false, false) => rust_i18n::t!(
            "Copying “%{name}” to “%{folder}” was cut off.",
            name = name,
            folder = folder
        ),
        (false, true) => rust_i18n::t!(
            "Copying “%{name}” and more to “%{folder}” was cut off.",
            name = name,
            folder = folder
        ),
        (true, false) => rust_i18n::t!(
            "Moving “%{name}” to “%{folder}” was cut off.",
            name = name,
            folder = folder
        ),
        (true, true) => rust_i18n::t!(
            "Moving “%{name}” and more to “%{folder}” was cut off.",
            name = name,
            folder = folder
        ),
    }
    .into_owned()
}

fn ask(view: &BrowserView, copy: InterruptedCopy) {
    let copy = Rc::new(copy);
    let overlay = view.overlay();
    let (go_on, throw_away, later) = (copy.clone(), copy.clone(), copy.clone());
    let discarding = overlay.clone();
    notice::show_question(
        &overlay,
        &question(&copy),
        notice::Answers {
            first: (
                &tr("Discard"),
                Box::new(move || discard(&throw_away, discarding.clone())),
            ),
            main: (&tr("Continue"), Box::new(move || continue_copy(&go_on))),
            later: Box::new(move || answered(&later)),
        },
    );
}

fn continue_copy(copy: &InterruptedCopy) {
    answered(copy);
    let free = open_view().filter(|view| {
        let browser = view.browser();
        browser.can_start_operation() && !browser.is_operating()
    });
    match free {
        Some(view) => view.browser().continue_copy(copy.clone()),
        // Its question comes back once the running operation had time to end.
        None => {
            if let Some(view) = open_view() {
                let text = tr("Wait for the running operation to finish, then try again.");
                notice::show_status(&view.overlay(), &text, crate::ui::projects::NOTICE_TIME);
            }
            check_soon();
        }
    }
}

fn discard(copy: &Rc<InterruptedCopy>, overlay: gtk::Overlay) {
    let Some(view) = open_view() else {
        return;
    };
    let discarded = copy.clone();
    let done = move |result: Result<(), String>| {
        answered(&discarded);
        if let Err(error) = result {
            show_error_dialog(
                &overlay,
                &tr("The unfinished copy could not be removed"),
                &error,
            );
        }
    };
    view.browser()
        .discard_copy(copy.record.clone(), Box::new(done));
}
