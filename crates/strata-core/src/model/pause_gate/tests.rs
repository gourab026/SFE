// SPDX-License-Identifier: MIT

use std::{
    future::Future,
    pin::pin,
    sync::mpsc,
    task::{Context, Wake},
    thread,
    time::Duration,
};

use super::*;

struct Woken(AtomicBool);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Release);
    }
}

#[test]
fn a_held_worker_goes_on_once_the_gate_opens() {
    let gate = PauseGate::default();
    gate.wait();
    gate.hold();
    let (passed, pass) = mpsc::channel();
    let worker = thread::spawn({
        let gate = gate.clone();
        move || {
            gate.wait();
            passed.send(()).expect("report");
        }
    });
    assert!(pass.recv_timeout(Duration::from_millis(50)).is_err());

    gate.open();

    pass.recv_timeout(Duration::from_secs(5)).expect("passed");
    worker.join().expect("worker");
}

#[test]
fn a_held_future_is_woken_when_the_gate_opens() {
    let gate = PauseGate::default();
    gate.hold();
    let woken = Arc::new(Woken(AtomicBool::new(false)));
    let waker = Waker::from(woken.clone());
    let mut context = Context::from_waker(&waker);
    let mut opened = pin!(gate.opened());
    assert!(opened.as_mut().poll(&mut context).is_pending());

    gate.open();

    assert!(woken.0.load(Ordering::Acquire));
    assert!(opened.as_mut().poll(&mut context).is_ready());
}

#[test]
fn a_released_gate_cannot_be_held_again() {
    let gate = PauseGate::default();
    gate.hold();
    gate.release();
    gate.hold();
    assert!(!gate.is_held());
}
