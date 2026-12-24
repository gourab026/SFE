// SPDX-License-Identifier: MIT

//! The process-wide update check: its schedule, the generation that discards
//! superseded results, and the sidebar notices fed by every completed check.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};

use gtk::glib;

use super::{super::preferences::PreferenceManager, update_status};
use crate::services::{self, InstallRequest, ReleaseMetadata, UpdateCheck};

pub(super) type CachedUpdate = Option<(ReleaseMetadata, InstallRequest)>;
pub(crate) type UpdateNoticeHandler = Rc<dyn Fn(CachedUpdate)>;
type WeakUpdateNoticeHandler = Weak<dyn Fn(CachedUpdate)>;

thread_local! {
    /// Shared by the due scheduler so every window uses one TTL.
    static LAST_COMPLETED_CHECK: Cell<Option<Instant>> = const { Cell::new(None) };
    static CHECK_IN_FLIGHT: Cell<bool> = const { Cell::new(false) };
    static CHECK_GENERATION: Cell<u64> = const { Cell::new(0) };
    static UPDATE_NOTICE_HANDLERS: RefCell<Vec<WeakUpdateNoticeHandler>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn next_check_generation() -> u64 {
    CHECK_IN_FLIGHT.set(true);
    let next = CHECK_GENERATION.get().saturating_add(1);
    CHECK_GENERATION.set(next);
    next
}

const UPDATE_DUE_INTERVAL: Duration = Duration::from_secs(24 * 3600);

fn update_check_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|completed| now.duration_since(completed) >= UPDATE_DUE_INTERVAL)
}

fn force_due_update_check(last: Option<Instant>) -> bool {
    last.is_none()
}

pub(crate) fn maybe_run_due_update_check(manager: &Rc<PreferenceManager>) {
    if due_check_blocked(manager) {
        return;
    }
    let last_completed = LAST_COMPLETED_CHECK.get();
    if !update_check_due(last_completed, Instant::now()) {
        return;
    }
    let force = force_due_update_check(last_completed);
    let generation = next_check_generation();
    let receiver = services::check_for_updates(crate::build_info::installed_version(), force);
    let due = DueCheck {
        manager: Rc::downgrade(manager),
        generation,
    };
    glib::timeout_add_local(Duration::from_millis(100), move || due.poll(&receiver));
}

fn due_check_blocked(manager: &PreferenceManager) -> bool {
    !crate::build_info::updater_enabled() || !manager.checks_for_updates() || CHECK_IN_FLIGHT.get()
}

/// A background check started by the due scheduler, identified by its generation.
struct DueCheck {
    manager: Weak<PreferenceManager>,
    generation: u64,
}

impl DueCheck {
    fn poll(&self, receiver: &std::sync::mpsc::Receiver<UpdateCheck>) -> glib::ControlFlow {
        if is_superseded(self.generation) {
            return glib::ControlFlow::Break;
        }
        let result = match receiver.try_recv() {
            Err(TryRecvError::Empty) => return glib::ControlFlow::Continue,
            Err(TryRecvError::Disconnected) => unexpected_failure(),
            Ok(result) => result,
        };
        complete_due_update_check(&self.manager, result, self.generation);
        glib::ControlFlow::Break
    }
}

fn unexpected_failure() -> UpdateCheck {
    UpdateCheck::Failed(crate::i18n::tr(crate::services::UNEXPECTED_SYSTEM_ERROR))
}

pub(super) fn complete_due_update_check(
    manager: &Weak<PreferenceManager>,
    result: UpdateCheck,
    generation: u64,
) {
    if is_superseded(generation) {
        return;
    }
    CHECK_IN_FLIGHT.set(false);
    if !still_checking(manager) {
        return;
    }
    LAST_COMPLETED_CHECK.set(Some(Instant::now()));
    publish_update_check(result);
}

fn still_checking(manager: &Weak<PreferenceManager>) -> bool {
    manager
        .upgrade()
        .is_some_and(|manager| manager.checks_for_updates())
}

/// Records a check that a Settings row ran to completion and publishes its result.
pub(super) fn complete_row_check(result: UpdateCheck) {
    CHECK_IN_FLIGHT.set(false);
    LAST_COMPLETED_CHECK.set(Some(Instant::now()));
    publish_update_check(result);
}

/// Publishes the failure of a row's check whose worker went away without a result.
pub(super) fn abandon_row_check() {
    CHECK_IN_FLIGHT.set(false);
    publish_update_check(unexpected_failure());
}

fn publish_update_check(result: UpdateCheck) {
    update_status::publish(result);
    publish_update_notice(update_status::available());
}

pub(crate) fn register_update_notice(notice: &UpdateNoticeHandler) {
    UPDATE_NOTICE_HANDLERS.with(|handlers| {
        handlers.borrow_mut().push(Rc::downgrade(notice));
    });
    if let Some(result) = update_status::available() {
        notice(Some(result));
    }
}

pub(super) fn publish_update_notice(result: CachedUpdate) {
    let handlers = UPDATE_NOTICE_HANDLERS.with(|handlers| {
        let mut handlers = handlers.borrow_mut();
        handlers.retain(|notice| notice.strong_count() > 0);
        handlers
            .iter()
            .filter_map(Weak::upgrade)
            .collect::<Vec<_>>()
    });
    for notice in handlers {
        notice(result.clone());
    }
}

pub(crate) fn clear_cached_update_notice() {
    update_status::clear();
    publish_update_notice(None);
}

/// Whether a check's result -- issued under `result_generation` -- has been
/// superseded by a newer check, whose generation is `current_generation`.
pub(super) fn is_stale_check(result_generation: u64, current_generation: u64) -> bool {
    result_generation != current_generation
}

/// Whether the check issued under `generation` has been superseded process-wide.
pub(super) fn is_superseded(generation: u64) -> bool {
    is_stale_check(generation, CHECK_GENERATION.get())
}
