// SPDX-License-Identifier: MIT

//! Optional security scans of a project's pushed code by Sentrint.
//!
//! Every window shares one state, kept here. While the setting is off nothing in this
//! module reads a file, asks the keyring, sends a request or starts a timer.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

use gtk::{gio, glib};

use crate::{
    model::ScanPage,
    services::{
        ListenerGuard, Listeners,
        sentrint::{self as service, Client, FinishedScan, Pushed, Saved, ScannedCommit},
    },
    ui::{browser::BrowserView, projects},
};

mod account;
mod chip;
mod connect_page;
mod meter;
mod new_scan;
mod panel;
mod problems_page;
mod repositories;
mod settings_row;
mod trouble;
mod watch;
mod widgets;
mod work;

pub(crate) use chip::Chip;
pub(crate) use panel::Panel;
pub(crate) use settings_row::account_row;

use trouble::Trouble;

const FIRST_PAUSE: Duration = Duration::from_secs(5);

type Changed = Rc<dyn Fn()>;
pub(crate) type Watch = ListenerGuard<Changed>;

struct Hub {
    enabled: Cell<bool>,
    /// The saved state was read, so it may be shown and changed.
    loaded: Cell<bool>,
    /// Moves on when the setting or the account changes. Answers to older questions are
    /// then ignored.
    era: Cell<u64>,
    saved: RefCell<Saved>,
    client: RefCell<Option<Client>>,
    /// What keeps the key from being used, for every project alike.
    key_trouble: Cell<Option<Trouble>>,
    activities: RefCell<HashMap<String, Activity>>,
    attempts: Cell<u64>,
    timer: RefCell<Option<glib::SourceId>>,
    checking: Cell<bool>,
    first_pause: Cell<Duration>,
    projects_watch: RefCell<Option<projects::Watch>>,
    listeners: Rc<Listeners<Changed>>,
}

impl Default for Hub {
    fn default() -> Self {
        Self {
            enabled: Cell::default(),
            loaded: Cell::default(),
            era: Cell::default(),
            saved: RefCell::default(),
            client: RefCell::default(),
            key_trouble: Cell::default(),
            activities: RefCell::default(),
            attempts: Cell::default(),
            timer: RefCell::default(),
            checking: Cell::default(),
            first_pause: Cell::new(FIRST_PAUSE),
            projects_watch: RefCell::default(),
            listeners: Rc::default(),
        }
    }
}

/// What happens to a project's scan at the moment. It is not saved.
#[derive(Clone, Default)]
struct Activity {
    /// The number of the request that is starting a scan.
    starting: Option<u64>,
    /// The service is done and its result is on the way.
    collecting: bool,
    /// How often the scan was asked about, which slows the asking down.
    checks: u32,
    trouble: Option<Trouble>,
    /// What "Try again" may send once more, because it cannot use up a second scan.
    again: Option<Pushed>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    Sending = 1,
    Checking,
    Results,
}

/// What a project's panel and the bottom bar show.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Standing {
    connected: bool,
    step: Option<Step>,
    trouble: Option<Trouble>,
    /// The commit being scanned.
    running: Option<ScannedCommit>,
    last: Option<FinishedScan>,
}

thread_local! {
    static HUB: Hub = Hub::default();
}

fn hub<T>(read: impl FnOnce(&Hub) -> T) -> T {
    HUB.with(read)
}

/// Calls `listener` after every change until the returned guard is dropped. Scans are
/// only followed while there is one.
pub(crate) fn connect_changed(listener: impl Fn() + 'static) -> Watch {
    hub(|hub| hub.listeners.add(Rc::new(listener)))
}

fn notify_changed() {
    let listeners = hub(|hub| hub.listeners.clone());
    listeners.notify(|listener| listener());
}

/// Every window passes the setting on, when it opens and after each change.
pub(crate) fn setting_changed(enabled: bool) {
    if hub(|hub| hub.enabled.replace(enabled)) == enabled {
        watch::resume();
        return;
    }
    start_era();
    hub(|hub| {
        hub.loaded.set(false);
        hub.saved.take();
        hub.projects_watch.take();
    });
    if enabled {
        load();
        let watch = projects::connect_changed(forget_deleted_projects);
        hub(|hub| hub.projects_watch.replace(Some(watch)));
    }
    notify_changed();
}

pub(crate) fn build_page(view: &BrowserView, page: ScanPage<'_>) -> gtk::Widget {
    match page {
        ScanPage::Connect(project) => connect_page::build(view, project),
        ScanPage::Results(project) => problems_page::build(view, project),
    }
}

/// The worst problems the project's last scan found, in a few words, when they are
/// critical or high.
pub(crate) fn worst_problems(project: &str) -> Option<String> {
    let found = standing(project)?.last?.problems;
    [
        ("critical_problems", found.critical),
        ("high_problems", found.high),
    ]
    .into_iter()
    .find(|(_, count)| *count > 0)
    .map(|(kind, count)| crate::i18n::count_u64(kind, count.into()))
}

/// The same as advice for the project's page.
pub(crate) fn problems_found(project: &str) -> Option<crate::services::projects::Problems> {
    let found = worst_problems(project)?;
    let scan = standing(project)?.last?.finished.to_string();
    Some(crate::services::projects::Problems { found, scan })
}

fn is_enabled() -> bool {
    hub(|hub| hub.enabled.get())
}

/// Ends everything that is under way and forgets the key.
fn start_era() {
    hub(|hub| {
        hub.era.set(hub.era.get() + 1);
        hub.client.take();
        hub.key_trouble.take();
        hub.activities.take();
        if let Some(timer) = hub.timer.take() {
            timer.remove();
        }
    });
    problems_page::forget_results();
}

/// The current era, or `None` while scans are off or the saved state is still being read.
fn era() -> Option<u64> {
    hub(|hub| (hub.enabled.get() && hub.loaded.get()).then(|| hub.era.get()))
}

fn load() {
    let asked = hub(|hub| hub.era.get());
    glib::spawn_future_local(async move {
        let saved = service::load().await.unwrap_or_else(|error| {
            tracing::warn!(%error, "unable to read the security scans");
            Saved::default()
        });
        if hub(|hub| hub.era.get()) != asked {
            return;
        }
        hub(|hub| {
            hub.saved.replace(saved);
            hub.loaded.set(true);
        });
        notify_changed();
        watch::resume();
    });
}

/// Changes the saved state, writes it and tells every window.
fn change_saved(change: impl FnOnce(&mut Saved)) {
    hub(|hub| {
        let mut saved = hub.saved.borrow_mut();
        change(&mut saved);
        service::save(&saved);
    });
    notify_changed();
}

fn change_activity<T>(project: &str, change: impl FnOnce(&mut Activity) -> T) -> T {
    hub(|hub| {
        let mut activities = hub.activities.borrow_mut();
        change(activities.entry(project.to_owned()).or_default())
    })
}

fn forget_deleted_projects() {
    let projects = projects::all();
    let is_deleted = |id: &String| !projects.iter().any(|project| project.id == *id);
    if hub(|hub| hub.saved.borrow().projects.keys().any(is_deleted)) {
        change_saved(|saved| saved.projects.retain(|id, _| !is_deleted(id)));
    }
}

fn is_connected() -> bool {
    hub(|hub| hub.saved.borrow().account.is_some())
}

/// Why the account's key cannot be used.
fn key_trouble() -> Option<Trouble> {
    hub(|hub| hub.key_trouble.get())
}

fn scans_left() -> Option<u32> {
    hub(|hub| Some(hub.saved.borrow().account.as_ref()?.scans_left))
}

fn set_scans_left(left: u32) {
    if scans_left().is_some_and(|before| before != left) {
        change_saved(|saved| {
            if let Some(account) = saved.account.as_mut() {
                account.scans_left = left;
            }
        });
    }
}

/// `None` while scans are off or the saved state is still being read.
fn standing(project: &str) -> Option<Standing> {
    era()?;
    let activity = hub(|hub| hub.activities.borrow().get(project).cloned()).unwrap_or_default();
    let scans = hub(|hub| hub.saved.borrow().projects.get(project).cloned()).unwrap_or_default();
    let step = if activity.starting.is_some() {
        Some(Step::Sending)
    } else if scans.running.is_none() {
        None
    } else if activity.collecting {
        Some(Step::Results)
    } else {
        Some(Step::Checking)
    };
    Some(Standing {
        connected: is_connected(),
        step,
        trouble: key_trouble().or(activity.trouble),
        running: scans.running,
        last: scans.last,
    })
}

/// Sends one question to the service without holding up the interface.
///
/// `may_ask` allows the keyring to ask the user, so only a click may set it.
async fn ask<T: Send + 'static>(
    may_ask: bool,
    question: impl FnOnce(&Client) -> Result<T, service::Error> + Send + 'static,
) -> Result<T, Trouble> {
    let asked = era().ok_or(Trouble::Outdated)?;
    let client = account::client(may_ask).await?;
    let answer = gio::spawn_blocking(move || question(&client)).await;
    if era() != Some(asked) {
        return Err(Trouble::Outdated);
    }
    let answer = match answer {
        Ok(answer) => answer.map_err(Trouble::from),
        Err(_) => Err(Trouble::Unreadable),
    };
    if let Err(trouble @ Trouble::KeyStopped) = answer {
        account::report(trouble);
    }
    answer
}

#[cfg(test)]
mod tests;
