// SPDX-License-Identifier: MIT

//! Lets copies be paused, and take turns across every window and tab when the person wants
//! one at a time. A paused copy keeps its turn.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use crate::model::PauseGate;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CopyState {
    Running,
    Paused,
    /// Its turn comes when the copies before it end.
    Waiting,
}

thread_local! {
    static COPIES: RefCell<Vec<Weak<CopyControl>>> = const { RefCell::new(Vec::new()) };
    static ONE_AT_A_TIME: Cell<bool> = const { Cell::new(false) };
}

/// One running copy. Its operation owns it, so dropping it ends its turn.
pub struct CopyControl {
    state: Cell<CopyState>,
    gate: RefCell<Option<PauseGate>>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
}

impl CopyControl {
    pub(super) fn new() -> Rc<Self> {
        let waits = one_at_a_time() && live().iter().any(|copy| copy.has_turn());
        let control = Rc::new(Self {
            state: Cell::new(if waits {
                CopyState::Waiting
            } else {
                CopyState::Running
            }),
            gate: RefCell::new(None),
            changed: RefCell::new(None),
        });
        COPIES.with_borrow_mut(|copies| copies.push(Rc::downgrade(&control)));
        control
    }

    pub(super) fn attach(&self, gate: Option<&PauseGate>) {
        self.gate.replace(gate.cloned());
        self.apply();
    }

    pub fn state(&self) -> CopyState {
        self.state.get()
    }

    pub fn pause(&self) {
        self.set(CopyState::Paused);
    }

    /// Goes on now, even where it was still waiting for its turn.
    pub fn resume(&self) {
        self.set(CopyState::Running);
    }

    pub fn connect_changed(&self, changed: impl Fn() + 'static) {
        self.changed.replace(Some(Rc::new(changed)));
    }

    fn has_turn(&self) -> bool {
        self.state.get() != CopyState::Waiting
    }

    fn set(&self, state: CopyState) {
        if self.state.replace(state) == state {
            return;
        }
        self.apply();
        let changed = self.changed.borrow().clone();
        if let Some(changed) = changed {
            changed();
        }
    }

    fn apply(&self) {
        if let Some(gate) = self.gate.borrow().as_ref() {
            match self.state.get() {
                CopyState::Running => gate.open(),
                CopyState::Paused | CopyState::Waiting => gate.hold(),
            }
        }
    }
}

impl Drop for CopyControl {
    fn drop(&mut self) {
        start_waiting();
    }
}

fn live() -> Vec<Rc<CopyControl>> {
    COPIES
        .try_with(|copies| {
            let mut copies = copies.borrow_mut();
            copies.retain(|copy| copy.strong_count() > 0);
            copies.iter().filter_map(Weak::upgrade).collect()
        })
        .unwrap_or_default()
}

pub fn one_at_a_time() -> bool {
    ONE_AT_A_TIME.try_with(Cell::get).unwrap_or(false)
}

/// Waiting copies start at once when this is turned off.
pub fn set_one_at_a_time(enabled: bool) {
    ONE_AT_A_TIME.set(enabled);
    start_waiting();
}

fn start_waiting() {
    let copies = live();
    let mut waiting = copies.iter().filter(|copy| !copy.has_turn());
    if !one_at_a_time() {
        waiting.for_each(|copy| copy.resume());
    } else if !copies.iter().any(|copy| copy.has_turn())
        && let Some(next) = waiting.next()
    {
        next.resume();
    }
}
