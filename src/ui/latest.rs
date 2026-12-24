// SPDX-License-Identifier: MIT

use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Keeps only the newest of a kind of background work going.
#[derive(Default)]
pub(super) struct Latest(RefCell<Arc<AtomicBool>>);

impl Latest {
    pub(super) fn start(&self) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.0
            .replace(cancel.clone())
            .store(true, Ordering::Relaxed);
        cancel
    }

    pub(super) fn cancel(&self) {
        self.0.borrow().store(true, Ordering::Relaxed);
    }
}

impl Drop for Latest {
    fn drop(&mut self) {
        self.cancel();
    }
}
