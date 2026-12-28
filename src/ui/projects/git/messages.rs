// SPDX-License-Identifier: MIT

//! Says in plain words why Git did not do something, and what helps.

use std::path::{Path, PathBuf};

use crate::{
    i18n::{self, tr},
    services::git::{Denied, Failure, Programs, Trouble, Unfinished},
};

/// Names in a message; the rest is counted.
const NAMED: usize = 3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Tone {
    Working,
    Done,
    Warning,
    Error,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Message {
    pub(super) tone: Tone,
    pub(super) title: String,
    pub(super) text: String,
}

/// What the user can do about it from here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Remedy {
    Retry,
    Terminal,
    Merge,
    AddRemote,
    ChooseRemote(Vec<String>),
    Commands(Programs),
    /// Git's own words.
    Details(String),
}

impl Message {
    pub(super) fn new(tone: Tone, title: &str, text: &str) -> Self {
        let text = if text.is_empty() {
            String::new()
        } else {
            tr(text)
        };
        Self {
            tone,
            title: tr(title),
            text,
        }
    }

    fn with(mut self, remedy: Remedy) -> (Self, Option<Remedy>) {
        if let Remedy::Details(words) = &remedy
            && words.is_empty()
        {
            self.text = tr("Try it in a terminal to see why");
            return (self, Some(Remedy::Terminal));
        }
        (self, Some(remedy))
    }

    fn alone(self) -> (Self, Option<Remedy>) {
        (self, None)
    }
}

pub(super) fn explain(denied: &Denied) -> (Message, Option<Remedy>) {
    use Tone::{Error, Warning};
    let say = Message::new;
    match denied {
        Denied::Unreadable => say(
            Error,
            "Git cannot read this repository",
            "Try it in a terminal to see why",
        )
        .with(Remedy::Terminal),
        Denied::Ask(programs) => say(
            Warning,
            "This repository brings its own commands or settings",
            "None of them has been used",
        )
        .with(Remedy::Commands(programs.clone())),
        Denied::Moved => say(
            Warning,
            "Something changed in the meantime",
            "Nothing was done. Check what is shown now and try again.",
        )
        .alone(),
        Denied::WholeFileOnly => say(
            Warning,
            "This file has no lines to choose from",
            "Select the whole file instead",
        )
        .alone(),
        Denied::Conflict => say(
            Warning,
            "Another commit changed the same lines",
            "Nothing was changed",
        )
        .alone(),
        Denied::OtherRepository => say(
            Warning,
            "This folder is a repository of its own",
            "Nothing was changed",
        )
        .alone(),
        Denied::BadName => say(
            Warning,
            "Git does not allow this branch name",
            "Nothing was changed",
        )
        .alone(),
        Denied::NotInTrash(path) => named(
            "“%{name}” could not be moved to the Trash",
            path,
            "It stays as it is, and so do the files after it.",
        ),
        Denied::NotWritten(path, _) => named(
            "“%{name}” could not be written",
            path,
            "The file as it was is in the Trash",
        ),
        Denied::WouldOverwrite(paths) => in_the_way(paths),
        Denied::Unfinished(unfinished) => started_elsewhere(*unfinished),
        Denied::NoBranch => say(
            Warning,
            "No branch is checked out",
            "Switch to a branch first",
        )
        .alone(),
        Denied::MergeCommit => say(
            Warning,
            "This commit joins two branches",
            "It can only be undone in a terminal",
        )
        .with(Remedy::Terminal),
        Denied::Sent => say(
            Warning,
            "This commit is already on the server",
            "Nothing was changed",
        )
        .alone(),
        Denied::NoUpstream => say(
            Warning,
            "This branch is not on a server yet",
            "Push it first",
        )
        .alone(),
        Denied::NoRemote => say(
            Warning,
            "This repository has no remote",
            "Add one to push your commits",
        )
        .with(Remedy::AddRemote),
        Denied::WhichRemote(remotes) => say(
            Warning,
            "This repository has several remotes",
            "Choose where this branch goes",
        )
        .with(Remedy::ChooseRemote(remotes.clone())),
        Denied::BothChanged(commits) => (
            Message {
                tone: Warning,
                title: tr("You and the server both have new commits"),
                text: i18n::count("commits_to_pull", *commits),
            },
            Some(Remedy::Merge),
        ),
        Denied::ServerAhead => say(Warning, "Push rejected", "").with(Remedy::Merge),
        Denied::Server(trouble) => with_server(trouble),
        Denied::Failed(failure) => failed(failure),
    }
}

fn with_server(trouble: &Trouble) -> (Message, Option<Remedy>) {
    use Tone::{Error, Warning};
    let say = Message::new;
    match trouble {
        Trouble::Offline => say(
            Warning,
            "Cannot reach the server",
            "Your commits are safe on this computer",
        )
        .with(Remedy::Retry),
        Trouble::SignIn => say(
            Error,
            "Sign-in to the server failed",
            "Sign in once in a terminal, then try again",
        )
        .with(Remedy::Terminal),
        Trouble::UnknownServer => say(
            Error,
            "This server’s identity is not known yet",
            "Connect once in a terminal to check it",
        )
        .with(Remedy::Terminal),
        Trouble::NoSuchRepository => say(
            Error,
            "The server does not have this repository",
            "Check its address and your access",
        )
        .alone(),
        Trouble::Address => say(
            Warning,
            "This address cannot be used",
            "Only https and ssh addresses work here",
        )
        .alone(),
        Trouble::Refused(words) => (
            Message {
                tone: Error,
                title: tr("The server refused"),
                text: words.lines().next().unwrap_or_default().to_owned(),
            },
            Some(Remedy::Details(words.clone())),
        ),
    }
}

fn failed(failure: &Failure) -> (Message, Option<Remedy>) {
    use Tone::{Error, Warning};
    let say = Message::new;
    match failure {
        Failure::Missing => say(
            Error,
            "Git is not installed",
            "Install it, then open this page again",
        )
        .alone(),
        Failure::Cancelled => say(Warning, "Cancelled", "").alone(),
        Failure::Locked => say(
            Warning,
            "Another Git program is using this repository",
            "Nothing was changed",
        )
        .with(Remedy::Retry),
        Failure::TooMuchOutput => say(
            Warning,
            "This is too much to show here",
            "Use a terminal for it",
        )
        .with(Remedy::Terminal),
        Failure::Refused(refusal) => {
            let mut words = refusal.message.trim().to_owned();
            if words.is_empty() {
                words = String::from_utf8_lossy(&refusal.output).trim().to_owned();
            }
            let first = words.lines().next().unwrap_or_default().to_owned();
            Message {
                tone: Error,
                title: tr("Git stopped with an error"),
                text: first,
            }
            .with(Remedy::Details(words))
        }
    }
}

pub(super) fn started_elsewhere(unfinished: Unfinished) -> (Message, Option<Remedy>) {
    let title = match unfinished {
        Unfinished::Merge => "A merge is in progress",
        Unfinished::Rebase => "A rebase is in progress",
        Unfinished::CherryPick => "A cherry-pick is in progress",
        Unfinished::Revert => "A revert is in progress",
    };
    Message::new(Tone::Warning, title, "Finish it in a terminal").with(Remedy::Terminal)
}

fn named(title: &str, path: &Path, text: &str) -> (Message, Option<Remedy>) {
    let name = path.to_string_lossy();
    let message = Message {
        tone: Tone::Error,
        title: tr(title).replace("%{name}", &name),
        text: tr(text),
    };
    message.alone()
}

fn in_the_way(paths: &[PathBuf]) -> (Message, Option<Remedy>) {
    let names = paths.iter().map(|path| path.to_string_lossy().into_owned());
    let message = Message {
        tone: Tone::Warning,
        title: tr("Commit or discard your changes in these files first"),
        text: name_some(names),
    };
    message.alone()
}

/// The first few of `names`, and how many more there are.
pub(super) fn name_some(names: impl ExactSizeIterator<Item = String>) -> String {
    let more = names.len().saturating_sub(NAMED);
    let mut named: Vec<String> = names.take(NAMED).collect();
    if more > 0 {
        named.push(i18n::count("more_items", more));
    }
    i18n::list(named)
}

#[cfg(test)]
mod tests;
