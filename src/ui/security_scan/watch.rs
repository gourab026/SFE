// SPDX-License-Identifier: MIT

//! Starting scans and following them until they end.

use std::time::Duration;

use gtk::glib;

use super::{
    Activity, account, ask, change_activity, change_saved, era, hub, notify_changed,
    set_scans_left, trouble::Trouble, work,
};
use crate::services::sentrint::{
    FinishedScan, Id, Pushed, Report, Scan, ScanStatus, ScannedCommit,
};

const LONGEST_PAUSE: Duration = Duration::from_secs(30);
/// The pause grows by one step after each this many checks.
const CHECKS_PER_STEP: u32 = 12;

/// Sends a commit to be scanned. `force` uses up a scan even when the commit has a
/// result, so it is only for a user who asked for exactly that.
pub(super) fn start(project: &str, pushed: Pushed, force: bool) {
    let Some(attempt) = begin(project) else {
        return;
    };
    notify_changed();
    let project = project.to_owned();
    glib::spawn_future_local(async move {
        let asked = pushed.clone();
        let answer = ask(true, move |client| work::submit(client, &asked, force)).await;
        let awaited = change_activity(&project, |activity| {
            let awaited = activity.starting == Some(attempt);
            if awaited {
                activity.starting = None;
            }
            awaited
        });
        if !awaited {
            return;
        }
        match answer {
            Ok(sent) => accept(&project, pushed, sent),
            Err(trouble) => fail(&project, trouble, (!force).then_some(pushed)),
        }
    });
}

/// Takes a scan the service has already done as the project's, without using one up.
pub(super) fn adopt(project: &str, pushed: Pushed, workspace: Id, scan: Id) {
    if era().is_none() || running_scan(project).is_some() {
        return;
    }
    let Some(commit) = ScannedCommit::new(pushed, workspace, scan) else {
        return;
    };
    hub(|hub| hub.activities.borrow_mut().remove(project));
    change_saved(|saved| {
        let scans = saved.projects.entry(project.to_owned()).or_default();
        scans.running = Some(commit);
    });
    check_now();
}

/// The number of a new attempt, or `None` while the project already has a scan going.
fn begin(project: &str) -> Option<u64> {
    era()?;
    if running_scan(project).is_some() {
        return None;
    }
    let attempt = hub(|hub| {
        hub.attempts.set(hub.attempts.get() + 1);
        hub.attempts.get()
    });
    change_activity(project, |activity| {
        activity.starting.is_none().then(|| {
            *activity = Activity {
                starting: Some(attempt),
                ..Activity::default()
            };
            attempt
        })
    })
}

fn accept(project: &str, pushed: Pushed, sent: work::Sent) {
    let Some(commit) = ScannedCommit::new(pushed, sent.workspace, sent.scan) else {
        return fail(project, Trouble::Unreadable, None);
    };
    change_saved(|saved| {
        let scans = saved.projects.entry(project.to_owned()).or_default();
        scans.running = Some(commit);
        if let (Some(account), Some(left)) = (saved.account.as_mut(), sent.scans_left) {
            account.scans_left = left;
        }
    });
    check_now();
}

/// The key's troubles are reported for every project, so they are not kept here.
fn fail(project: &str, trouble: Trouble, again: Option<Pushed>) {
    if trouble == Trouble::Outdated {
        return;
    }
    change_activity(project, |activity| {
        activity.trouble = (!trouble.is_about_key()).then_some(trouble);
        activity.again = again;
    });
    notify_changed();
}

/// Stops following a scan. The service has no way to cancel one, and scanning the same
/// commit later finds its result without using up another scan.
pub(super) fn stop(project: &str) {
    hub(|hub| hub.activities.borrow_mut().remove(project));
    if running_scan(project).is_some() {
        change_saved(|saved| {
            if let Some(scans) = saved.projects.get_mut(project) {
                scans.running = None;
            }
        });
    } else {
        notify_changed();
    }
}

/// Repeats what failed. The keyring may ask the user, who clicked for this.
pub(super) fn try_again(project: &str) {
    let again = change_activity(project, |activity| {
        activity.trouble = None;
        activity.again.take()
    });
    if let Some(pushed) = again {
        return start(project, pushed, false);
    }
    notify_changed();
    glib::spawn_future_local(async {
        if account::client(true).await.is_ok() {
            notify_changed();
            check_now();
        }
    });
}

/// Forgets a trouble the user has gone to solve in the browser.
pub(super) fn dismiss(project: &str) {
    change_activity(project, |activity| {
        activity.trouble = None;
        activity.again = None;
    });
    notify_changed();
    resume();
}

fn running_scan(project: &str) -> Option<Id> {
    hub(|hub| {
        let saved = hub.saved.borrow();
        let running = saved.projects.get(project)?.running.as_ref()?;
        Some(running.scan.clone())
    })
}

fn is_running(project: &str, scan: &Id) -> bool {
    running_scan(project).as_ref() == Some(scan)
}

/// The scans to ask about: all that run, except those that need the user first.
fn followed() -> Vec<(String, Id)> {
    hub(|hub| {
        if hub.key_trouble.get().is_some() {
            return Vec::new();
        }
        let activities = hub.activities.borrow();
        let waits_for_user = |project: &String| {
            let trouble = activities.get(project).and_then(|found| found.trouble);
            trouble.is_some_and(|trouble| !trouble.passes_by_itself())
        };
        let saved = hub.saved.borrow();
        saved
            .projects
            .iter()
            .filter(|(project, _)| !waits_for_user(project))
            .filter_map(|(project, scans)| {
                Some((project.clone(), scans.running.as_ref()?.scan.clone()))
            })
            .collect()
    })
}

/// Goes on asking about the scans that run, if nothing does so already.
pub(super) fn resume() {
    if hub(|hub| hub.timer.borrow().is_none()) {
        check_now();
    }
}

fn check_now() {
    // A check that is under way sets the next one itself.
    if !hub(|hub| hub.checking.get()) && !followed().is_empty() {
        check_after(Duration::ZERO);
    }
}

fn check_after(pause: Duration) {
    let timer = glib::timeout_add_local_once(pause, || {
        hub(|hub| hub.timer.take());
        // Without a window nobody waits. The next one that opens goes on.
        if !hub(|hub| hub.listeners.is_empty()) {
            glib::spawn_future_local(check());
        }
    });
    if let Some(earlier) = hub(|hub| hub.timer.replace(Some(timer))) {
        earlier.remove();
    }
}

async fn check() {
    if hub(|hub| hub.checking.replace(true)) {
        return;
    }
    let mut pause = LONGEST_PAUSE;
    for (project, scan) in followed() {
        pause = pause.min(look_at(&project, scan).await);
    }
    hub(|hub| hub.checking.set(false));
    if !followed().is_empty() {
        check_after(pause);
    }
}

/// Asks about one scan, and returns how long to wait before asking again.
async fn look_at(project: &str, scan: Id) -> Duration {
    let asked = scan.clone();
    let answer = ask(false, move |client| client.scan(&asked)).await;
    if !is_running(project, &scan) {
        return LONGEST_PAUSE;
    }
    match answer {
        Ok(found) => match found.status {
            ScanStatus::Done | ScanStatus::Archived => collect(project, found).await,
            ScanStatus::Failed | ScanStatus::Cancelled => end(project, Trouble::DidNotFinish),
            ScanStatus::Pending | ScanStatus::Running | ScanStatus::Unknown => wait_on(project),
        },
        Err(trouble) => miss(project, trouble),
    }
}

fn wait_on(project: &str) -> Duration {
    let (checks, recovered) = change_activity(project, |activity| {
        activity.checks += 1;
        (activity.checks, activity.trouble.take().is_some())
    });
    if recovered {
        notify_changed();
    }
    let first = hub(|hub| hub.first_pause.get());
    (first * (1 + checks / CHECKS_PER_STEP)).min(LONGEST_PAUSE)
}

async fn collect(project: &str, scan: Scan) -> Duration {
    change_activity(project, |activity| {
        activity.collecting = true;
        activity.trouble = None;
    });
    notify_changed();
    let asked = scan.id.clone();
    let answer = ask(false, move |client| {
        let report = client.report(&asked)?;
        Ok((report, client.account().ok()))
    })
    .await;
    change_activity(project, |activity| activity.collecting = false);
    if !is_running(project, &scan.id) {
        return LONGEST_PAUSE;
    }
    match answer {
        Ok((report, account)) => {
            finish(project, &scan, &report);
            if let Some(account) = account {
                set_scans_left(account.scans_left());
            }
            LONGEST_PAUSE
        }
        Err(trouble) => miss(project, trouble),
    }
}

fn finish(project: &str, scan: &Scan, report: &Report) {
    hub(|hub| hub.activities.borrow_mut().remove(project));
    change_saved(|saved| {
        let scans = saved.projects.entry(project.to_owned()).or_default();
        if let Some(of) = scans.running.take() {
            scans.last = Some(FinishedScan {
                of,
                finished: scan.updated_at,
                problems: report.into(),
            });
        }
    });
}

fn miss(project: &str, trouble: Trouble) -> Duration {
    if trouble.ends_scan() {
        return end(project, Trouble::DidNotFinish);
    }
    fail(project, trouble, None);
    trouble.pause().unwrap_or(LONGEST_PAUSE)
}

fn end(project: &str, trouble: Trouble) -> Duration {
    stop(project);
    fail(project, trouble, None);
    LONGEST_PAUSE
}
