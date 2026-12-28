// SPDX-License-Identifier: MIT

//! Fetch, pull and push, which are the only things here that contact a server.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gtk::glib;

use super::{
    Git,
    messages::{Message, Tone, explain},
    notice::Run,
};
use crate::{
    i18n::{self, tr},
    services::git::{Changer, Denied, Failure, Look, Merged, Online, Progress, Pulled},
    ui::browser::format_file_size,
};

const UPDATED_EVERY: Duration = Duration::from_millis(150);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Request {
    Fetch,
    Pull,
    /// Joins what the server has with the commits only this computer has.
    Merge,
    /// To this remote, or the usual one.
    Push(Option<String>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outcome {
    Fetched,
    Pulled(Pulled),
    Merged(Merged),
    Pushed,
}

/// Shared with the thread that runs Git.
#[derive(Clone, Default)]
struct Watch {
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Option<Progress>>>,
    ended: Arc<AtomicBool>,
}

impl Watch {
    fn progress(&self) -> Option<Progress> {
        *self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Git {
    pub(super) fn go_online(&self, request: Request) {
        let (Some(look), Some(top)) = (self.seen(), self.top()) else {
            return;
        };
        let watch = Watch::default();
        self.bar.set_busy();
        self.show_running(&request, &look, &watch);
        self.follow(top, &watch);
        let (asked, seen) = (request.clone(), look.head.clone());
        let again = request.clone();
        let job = move |changer: &Changer| {
            let result = carry_out(changer, &asked, seen.as_deref(), &watch);
            watch.ended.store(true, Ordering::Relaxed);
            result
        };
        self.act_or(job, move |git, result| match result {
            Ok(outcome) => git.show_outcome(outcome, &request, &look),
            Err(denied) => git.show_refused(&denied, &look),
        });
        self.again.replace(Some(again));
    }

    fn show_running(&self, request: &Request, look: &Look, watch: &Watch) {
        let title = match request {
            Request::Fetch => tr("Fetching from the server"),
            Request::Pull => tr("Pulling from the server"),
            Request::Merge => tr("Merging"),
            Request::Push(remote) => rust_i18n::t!(
                "Pushing %{commits} to %{place}",
                commits = i18n::count("commits", look.to_push()),
                place = place_of(look, remote.as_deref())
            )
            .into_owned(),
        };
        let cancel = watch.cancel.clone();
        let stop: Run = Box::new(move || cancel.store(true, Ordering::Relaxed));
        let message = Message {
            tone: Tone::Working,
            title,
            text: String::new(),
        };
        self.notice.show(&message, Some(("Cancel", stop)));
    }

    /// Shows how far it is while the repository at `top` shows.
    fn follow(&self, top: PathBuf, watch: &Watch) {
        let (weak, watch) = (self.weak.clone(), watch.clone());
        glib::timeout_add_local(UPDATED_EVERY, move || {
            let git = weak
                .upgrade()
                .filter(|git| git.top().as_ref() == Some(&top));
            let Some(git) = git.filter(|_| !watch.ended.load(Ordering::Relaxed)) else {
                return glib::ControlFlow::Break;
            };
            if let Some(progress) = watch.progress() {
                git.notice.say(&amount(progress));
            }
            glib::ControlFlow::Continue
        });
    }

    fn show_outcome(&self, outcome: Outcome, request: &Request, look: &Look) {
        let done = |title: String| {
            let message = Message {
                tone: Tone::Done,
                title,
                text: String::new(),
            };
            self.notice.show(&message, None);
        };
        match outcome {
            Outcome::Fetched => self.notice.hide(),
            Outcome::Pulled(Pulled::Nothing) => done(tr("There is nothing new on the server")),
            Outcome::Pulled(Pulled::Commits(commits)) => done(
                rust_i18n::t!(
                    "Pulled %{commits}",
                    commits = i18n::count("commits", commits)
                )
                .into_owned(),
            ),
            Outcome::Merged(Merged::Complete) => done(tr("Merged")),
            // The page says so itself once it has looked again.
            Outcome::Merged(Merged::Conflicts) => self.notice.hide(),
            Outcome::Pushed => {
                let Request::Push(remote) = request else {
                    return;
                };
                done(
                    rust_i18n::t!(
                        "Pushed %{commits} to %{place}",
                        commits = i18n::count("commits", look.to_push()),
                        place = place_of(look, remote.as_deref())
                    )
                    .into_owned(),
                );
            }
        }
    }

    fn show_refused(&self, denied: &Denied, look: &Look) {
        if *denied == Denied::Failed(Failure::Cancelled) {
            self.notice.hide();
            return;
        }
        let (mut message, remedy) = explain(denied);
        if *denied == Denied::ServerAhead {
            message.text = rust_i18n::t!(
                "%{place} has commits you do not have yet",
                place = place_of(look, None)
            )
            .into_owned();
        }
        self.tell(&message, remedy);
    }
}

fn carry_out(
    changer: &Changer,
    request: &Request,
    seen: Option<&str>,
    watch: &Watch,
) -> Result<Outcome, Denied> {
    let progress = |progress: Progress| {
        *watch
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(progress);
    };
    let online = Online {
        cancel: &watch.cancel,
        progress: &progress,
    };
    let seen = seen.ok_or(Denied::Moved);
    match request {
        Request::Fetch => changer.fetch(online).map(|()| Outcome::Fetched),
        Request::Pull => changer.pull(seen?, online).map(Outcome::Pulled),
        Request::Merge => {
            changer.fetch(online)?;
            changer.merge_upstream(seen?).map(Outcome::Merged)
        }
        Request::Push(remote) => changer
            .push(seen?, remote.as_deref(), online)
            .map(|()| Outcome::Pushed),
    }
}

/// Where a push goes, such as `origin/main`.
fn place_of(look: &Look, remote: Option<&str>) -> String {
    let upstream = look.current().and_then(|branch| branch.upstream.as_ref());
    if let (None, Some(upstream)) = (remote, upstream) {
        return upstream.name.clone();
    }
    let remote = remote.or_else(|| look.remotes.first().map(String::as_str));
    let branch = look.branch.as_deref().unwrap_or_default();
    remote.map_or_else(|| branch.to_owned(), |remote| format!("{remote}/{branch}"))
}

fn amount(progress: Progress) -> String {
    let percent = format!("{} %", progress.percent);
    match progress.bytes {
        Some(bytes) => i18n::list([percent, format_file_size(bytes)]),
        None => percent,
    }
}

#[cfg(test)]
mod tests;
