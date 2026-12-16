// SPDX-License-Identifier: MIT

use std::{
    future::poll_fn,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    task::{Poll, Waker},
};

#[cfg(test)]
mod tests;

/// Holds work back, on worker threads and in futures, until it may go on.
#[derive(Clone, Default)]
pub struct PauseGate(Arc<Gate>);

#[derive(Default)]
struct Gate {
    held: AtomicBool,
    waiting: Mutex<Waiting>,
    opened: Condvar,
}

#[derive(Default)]
struct Waiting {
    released: bool,
    wakers: Vec<Waker>,
}

impl PauseGate {
    pub fn hold(&self) {
        let waiting = self.waiting();
        if !waiting.released {
            self.0.held.store(true, Ordering::Release);
        }
    }

    pub fn open(&self) {
        let mut waiting = self.waiting();
        self.0.held.store(false, Ordering::Release);
        let wakers = std::mem::take(&mut waiting.wakers);
        drop(waiting);
        self.0.opened.notify_all();
        for waker in wakers {
            waker.wake();
        }
    }

    /// Opens the gate for good, so work that was cancelled can end.
    pub fn release(&self) {
        self.waiting().released = true;
        self.open();
    }

    pub fn is_held(&self) -> bool {
        self.0.held.load(Ordering::Acquire)
    }

    /// Blocks a worker thread while the gate is held.
    pub fn wait(&self) {
        if !self.is_held() {
            return;
        }
        let mut waiting = self.waiting();
        while self.is_held() {
            waiting = self
                .0
                .opened
                .wait(waiting)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    pub async fn opened(&self) {
        poll_fn(|context| {
            let mut waiting = self.waiting();
            if !self.is_held() {
                return Poll::Ready(());
            }
            waiting.wakers.push(context.waker().clone());
            Poll::Pending
        })
        .await
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.0
            .waiting
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}
