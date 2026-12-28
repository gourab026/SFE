// SPDX-License-Identifier: MIT

use std::{cell::RefCell, rc::Rc};

use super::*;
use crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT;

const FILE_DATE: i64 = 1_700_000_000;

/// A TIFF file whose Exif part has one `DateTimeOriginal` field, as a camera writes it.
fn photo(taken: &str) -> Vec<u8> {
    const LONG: u16 = 4;
    const ASCII: u16 = 2;
    let directory = |tag: u16, kind: u16, count: u32, value: u32| {
        let mut bytes = 1_u16.to_le_bytes().to_vec();
        bytes.extend(tag.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend(count.to_le_bytes());
        bytes.extend(value.to_le_bytes());
        bytes.extend(0_u32.to_le_bytes());
        bytes
    };
    let mut bytes = b"II\x2a\0\x08\0\0\0".to_vec();
    bytes.extend(directory(0x8769, LONG, 1, 26));
    bytes.extend(directory(0x9003, ASCII, 20, 44));
    bytes.extend(taken.as_bytes());
    bytes.push(0);
    bytes
}

fn write(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).expect("fixture");
    let modified = std::time::UNIX_EPOCH + Duration::from_secs(FILE_DATE as u64);
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(modified))
        .expect("a known file date");
}

/// Waits until a reading let go of `answers`, which its callback holds: one that outlives
/// its test would answer on the thread of the next one.
fn wait_for_reading<T>(answers: &Rc<T>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Rc::strong_count(answers) > 1 && Instant::now() < deadline {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(Rc::strong_count(answers), 1, "the reading ended");
}

/// Every answer about each path, in order.
fn dates(paths: &[PathBuf], answers: usize) -> HashMap<PathBuf, Vec<(i32, u8)>> {
    let arrived = Rc::new(RefCell::new(Vec::new()));
    let slot = arrived.clone();
    let _reading = read(paths.to_vec(), move |dates| slot.borrow_mut().extend(dates));
    wait_for_reading(&arrived);
    assert!(arrived.borrow().len() >= answers, "every answer arrived");
    let mut dates: HashMap<_, Vec<_>> = HashMap::new();
    for (path, taken) in arrived.take() {
        dates
            .entry(path)
            .or_default()
            .push((taken.year, taken.month));
    }
    dates
}

#[test]
fn the_file_date_answers_first_and_the_camera_corrects_it() {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock().expect("async test lock");
    let folder = tempfile::tempdir().expect("folder");
    let [camera, plain, gone] =
        ["camera.tif", "plain.txt", "gone.jpg"].map(|name| folder.path().join(name));
    write(&camera, &photo("2019:07:20 21:17:40"));
    write(&plain, b"not a photo");
    let paths = [camera.clone(), plain.clone(), gone];

    let first = dates(&paths, 3);
    assert_eq!(first[&camera], [(2023, 11), (2019, 7)]);
    assert_eq!(first[&plain], [(2023, 11)]);
    assert_eq!(first.len(), 2);

    // Known now, so there is no jump the second time.
    assert_eq!(dates(&paths, 2)[&camera], [(2019, 7)]);

    write(&camera, &photo("2020:01:02 03:04:05\0 edited"));
    assert_eq!(dates(&paths, 3)[&camera], [(2023, 11), (2020, 1)]);
}

#[test]
fn a_dropped_reading_answers_nothing() {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock().expect("async test lock");
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("photo.tif");
    write(&path, &photo("2019:07:20 21:17:40"));
    let answered = Rc::new(RefCell::new(0));
    let count = answered.clone();
    drop(read(vec![path], move |_| *count.borrow_mut() += 1));
    wait_for_reading(&answered);
    assert_eq!(*answered.borrow(), 0);
}
