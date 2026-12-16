// SPDX-License-Identifier: MIT

use super::pause_gate::PauseGate;

/// A cancellable directory load. Dropping it cancels any unfinished provider work.
pub struct LoadHandle {
    cancel: Option<Box<dyn FnOnce()>>,
    gate: Option<PauseGate>,
}

impl LoadHandle {
    pub fn new(cancel: impl FnOnce() + 'static) -> Self {
        Self {
            cancel: Some(Box::new(cancel)),
            gate: None,
        }
    }

    /// Work that waits whenever `gate` is held.
    pub fn pausable(gate: PauseGate, cancel: impl FnOnce() + 'static) -> Self {
        Self {
            cancel: Some(Box::new(cancel)),
            gate: Some(gate),
        }
    }

    pub fn pause_gate(&self) -> Option<&PauseGate> {
        self.gate.as_ref()
    }
}

impl Drop for LoadHandle {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        // After the cancel, so that held work sees it as soon as it goes on.
        if let Some(gate) = &self.gate {
            gate.release();
        }
    }
}
