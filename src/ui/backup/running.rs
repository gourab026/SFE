// SPDX-License-Identifier: MIT

//! The card of a running backup.

use std::{cell::Cell, rc::Rc};

use gtk::{gio, gio::prelude::*, glib, prelude::*};

use super::{ConnectedDrive, Missing};
use crate::{
    adapters::backup::{Outcome, Progress, run},
    assets::icons,
    i18n::{self, tr},
    ui::{
        close_guard::{self, Stoppable, operations_active},
        modal::show_error_dialog,
        progress_dock::CompactProgress,
    },
};

const NAMED_FAILURES: usize = 8;

/// `ended` hears whether everything was copied.
pub(super) fn start(
    overlay: &gtk::Overlay,
    drive: &ConnectedDrive,
    missing: Missing,
    ended: impl FnOnce(bool) + 'static,
) {
    let overlay = crate::ui::modal::window_overlay(overlay).unwrap_or_else(|| overlay.clone());
    let card = Rc::new(card(&overlay, drive));
    let cancellable = gio::Cancellable::new();
    let stopped = cancellable.clone();
    card.set_cancel_action(Rc::new(move || stopped.cancel()));
    let is_running = Rc::new(Cell::new(true));
    guard_window(&overlay, &cancellable, &is_running);
    let shown = card.clone();
    let progress = Rc::new(move |progress| show_progress(&shown, &progress));
    let left_out = missing.changes.left_out;
    glib::spawn_future_local(async move {
        let outcome = run(
            missing.task,
            missing.changes,
            dated(),
            progress,
            cancellable,
        )
        .await;
        is_running.set(false);
        ended(!outcome.cancelled && outcome.stopped.is_none() && outcome.failed.is_empty());
        finish(&card, &overlay, outcome, left_out);
    });
}

fn card(overlay: &gtk::Overlay, drive: &ConnectedDrive) -> CompactProgress {
    let card = CompactProgress::new(overlay, icons::HARD_DRIVE);
    let title = rust_i18n::t!("Backing up to “%{drive}”", drive = drive.name);
    card.title.set_text(&title);
    card.destination.set_visible(false);
    card.status.set_visible(false);
    card
}

/// The name of the folder for replaced versions, which FAT has to hold too.
fn dated() -> String {
    glib::DateTime::now_local()
        .and_then(|now| now.format("%Y-%m-%d %H.%M.%S"))
        .map_or_else(|_| super::now().to_string(), Into::into)
}

fn guard_window(
    overlay: &gtk::Overlay,
    cancellable: &gio::Cancellable,
    is_running: &Rc<Cell<bool>>,
) {
    let Some(window) = overlay.root().and_downcast::<gtk::Window>() else {
        return;
    };
    let (cancellable, is_running) = (cancellable.clone(), is_running.clone());
    close_guard::install(&window, move |_| {
        let (cancellable, running) = (cancellable.clone(), is_running.clone());
        is_running.get().then(|| {
            operations_active(Some(Stoppable {
                cancel: Rc::new(move || cancellable.cancel()),
                running: Rc::new(move || running.get()),
            }))
        })
    });
}

fn show_progress(card: &CompactProgress, progress: &Progress) {
    card.info.set_text(&progress.name);
    card.meta.set_text(&rust_i18n::t!(
        "%{done} of %{total}",
        done = i18n::file_size(progress.bytes),
        total = i18n::file_size(progress.total_bytes)
    ));
    let share = if progress.total_bytes == 0 {
        progress.files as f64 / progress.total_files.max(1) as f64
    } else {
        progress.bytes as f64 / progress.total_bytes as f64
    };
    card.progress.set_fraction(share.clamp(0.0, 1.0));
}

fn finish(card: &CompactProgress, overlay: &gtk::Overlay, outcome: Outcome, left_out: usize) {
    if outcome.stopped.is_some() || !outcome.failed.is_empty() {
        card.remove();
        return report(overlay, outcome);
    }
    card.info
        .set_text(&i18n::count("backup_copied", outcome.copied));
    let left_out = match left_out {
        0 => String::new(),
        left_out => i18n::count("backup_left_out", left_out),
    };
    card.meta.set_text(&left_out);
    card.completed(&tr(if outcome.cancelled {
        "Backup stopped"
    } else {
        "Backup complete"
    }));
}

fn report(overlay: &gtk::Overlay, outcome: Outcome) {
    let Outcome {
        copied,
        failed,
        stopped,
        ..
    } = outcome;
    let title = tr(if stopped.is_some() {
        "The backup stopped early"
    } else {
        "Some files were not backed up"
    });
    let named = failed
        .iter()
        .take(NAMED_FAILURES)
        .map(|(path, error)| format!("{}: {error}", crate::ui::settings::abbreviate_home(path)));
    let mut lines: Vec<String> = stopped.into_iter().chain(named).collect();
    if failed.len() > NAMED_FAILURES {
        lines.push(i18n::count(
            "backup_more_failed",
            failed.len() - NAMED_FAILURES,
        ));
    }
    lines.push(i18n::count("backup_copied", copied));
    show_error_dialog(overlay, &title, &lines.join("\n"));
}
