// SPDX-License-Identifier: MIT

use super::*;
use crate::adapters::local_operations::copy_engine::SharedProgress;
use strata_core::model::PauseGate;

const SIZE: usize = 8 * 1024 * 1024;

struct Held {
    _root: tempfile::TempDir,
    copied: PathBuf,
    events: Rc<RefCell<Vec<OperationEvent>>>,
    load: LoadHandle,
}

/// A copy told to wait before it looked at any file.
fn held_copy() -> Result<Held, Box<dyn Error>> {
    let root = tempfile::tempdir()?;
    let destination = root.path().join("destination");
    fs::create_dir(&destination)?;
    let source = root.path().join("video.bin");
    fs::write(&source, vec![7; SIZE])?;
    let events = Rc::new(RefCell::new(Vec::new()));
    let emitted = events.clone();
    let load = LocalOperationProvider.paste(
        PasteRequest {
            id: OperationRequestId(4100),
            destination: Location::local(&destination),
            items: vec![PasteItem {
                source: Location::local(source),
                conflict: TransferConflict::FailIfExists,
                target_name: None,
            }],
            move_sources: false,
            verify: false,
        },
        Rc::new(move |event| emitted.borrow_mut().push(event)),
    );
    load.pause_gate().expect("copies can pause").hold();
    Ok(Held {
        copied: destination.join("video.bin"),
        _root: root,
        events,
        load,
    })
}

fn pump_for(duration: Duration) {
    let context = glib::MainContext::default();
    context.block_on(glib::timeout_future(duration));
}

#[test]
fn a_held_copy_changes_nothing_until_it_goes_on() -> Result<(), Box<dyn Error>> {
    let _serial = serial()?;
    let held = held_copy()?;
    pump_for(Duration::from_millis(100));
    assert!(held.events.borrow().is_empty());
    assert!(!held.copied.exists());

    held.load.pause_gate().expect("gate").open();
    pump_until_transfer(&held.events);

    assert_eq!(fs::read(&held.copied)?, vec![7; SIZE]);
    Ok(())
}

#[test]
fn cancelling_a_held_copy_ends_it_without_copying() -> Result<(), Box<dyn Error>> {
    let _serial = serial()?;
    let Held {
        _root: root,
        copied,
        events,
        load,
    } = held_copy()?;
    drop(load);
    pump_until_transfer(&events);

    assert!(matches!(
        terminal_transfer(&events.borrow()),
        Some(OperationEvent::Cancelled { .. })
    ));
    assert!(!copied.exists());
    drop(root);
    Ok(())
}

#[test]
fn a_worker_waits_where_it_reports_progress() {
    let shared = std::sync::Arc::new(SharedProgress::default());
    let gate = PauseGate::default();
    gate.hold();
    shared.pause_with(gate.clone());
    let (reported, report) = std::sync::mpsc::channel();
    let worker = std::thread::spawn({
        let shared = shared.clone();
        move || {
            shared.add_bytes(1);
            reported.send(()).expect("report");
        }
    });
    assert!(report.recv_timeout(Duration::from_millis(50)).is_err());
    gate.open();
    report
        .recv_timeout(Duration::from_secs(5))
        .expect("the worker goes on");
    worker.join().expect("worker");
}
