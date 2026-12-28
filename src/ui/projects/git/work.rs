// SPDX-License-Identifier: MIT

//! Runs what changes a repository, one after the other. It goes on when its page is
//! left, and two windows share the same order.

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
};

use gtk::{gio, glib};

use crate::services::git::{Approvals, Changer, Denied};

type Step = Box<dyn FnOnce()>;

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Step>,
    when_idle: Vec<Step>,
}

thread_local! {
    /// Holds a repository only while something runs in it.
    static QUEUES: RefCell<HashMap<PathBuf, Queue>> = RefCell::default();
}

pub(super) fn is_busy(top: &Path) -> bool {
    QUEUES.with_borrow(|queues| queues.contains_key(top))
}

/// Calls `run` once nothing is left to do in `top`, at once if that is so now.
pub(super) fn when_idle(top: &Path, run: impl FnOnce() + 'static) {
    let run: Step = Box::new(run);
    let run = QUEUES.with_borrow_mut(|queues| match queues.get_mut(top) {
        Some(queue) => {
            queue.when_idle.push(run);
            None
        }
        None => Some(run),
    });
    if let Some(run) = run {
        run();
    }
}

/// Does `job` on another thread after everything queued before, then `done` here.
pub(super) fn run<T: Send + 'static>(
    top: &Path,
    job: impl FnOnce(&Changer) -> Result<T, Denied> + Send + 'static,
    done: impl FnOnce(Result<T, Denied>) + 'static,
) {
    let place = top.to_owned();
    let job = move || job(&Approvals::default().open(&place)?);
    queue(top, job, |result| {
        done(result.unwrap_or(Err(Denied::Unreadable)));
    });
}

/// `done` gets `None` when `job` panicked.
fn queue<T: Send + 'static>(
    top: &Path,
    job: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(Option<T>) + 'static,
) {
    let place = top.to_owned();
    let step: Step = Box::new(move || {
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(job).await.ok();
            let next = next_of(&place);
            done(result);
            for step in next {
                step();
            }
        });
    });
    let step = QUEUES.with_borrow_mut(|queues| {
        if let Some(queue) = queues.get_mut(top) {
            queue.waiting.push_back(step);
            return None;
        }
        queues.insert(top.to_owned(), Queue::default());
        Some(step)
    });
    if let Some(step) = step {
        step();
    }
}

fn next_of(top: &Path) -> Vec<Step> {
    QUEUES.with_borrow_mut(|queues| {
        let next = queues
            .get_mut(top)
            .and_then(|queue| queue.waiting.pop_front());
        next.map_or_else(
            || {
                let queue = queues.remove(top);
                queue.map(|queue| queue.when_idle).unwrap_or_default()
            },
            |next| vec![next],
        )
    })
}

#[cfg(test)]
mod tests;
