// SPDX-License-Identifier: MIT

use std::time::{Duration, Instant};

use super::{HISTORY, TransferProgressSnapshot, TransferRate};

const MB: u64 = 1_000_000;

fn progress(bytes: u64, files: usize, total: (u64, usize)) -> TransferProgressSnapshot {
    TransferProgressSnapshot {
        completed_items: 0,
        completed_files: files,
        total_files: Some(total.1),
        transferred_bytes: bytes,
        total_bytes: Some(total.0),
    }
}

#[test]
fn a_steady_transfer_reports_its_speed_and_time_left() {
    let mut rate = TransferRate::default();
    let start = Instant::now();
    for second in 0..=10 {
        let now = start + Duration::from_secs(second);
        rate.sample(now, &progress(second * 10 * MB, 0, (200 * MB, 1)));
    }
    assert_eq!(rate.bytes_per_second(), Some(10_000_000.0));
    let left = rate.seconds_left(&progress(100 * MB, 0, (200 * MB, 1)));
    assert_eq!(left, Some(10.0));
}

#[test]
fn tiny_files_after_large_ones_do_not_promise_days() {
    let mut rate = TransferRate::default();
    let start = Instant::now();
    let total = (1_000 * MB, 2_000);
    for second in 0..=10 {
        let now = start + Duration::from_secs(second);
        rate.sample(now, &progress(second * 86 * MB, 0, total));
    }
    let mut now = progress(0, 0, total);
    for second in 1..=30 {
        now = progress(860 * MB + second * 8_000, second as usize * 10, total);
        rate.sample(start + Duration::from_secs(10 + second), &now);
    }
    let by_bytes_alone = 140_000_000.0 / 8_000.0;
    let left = rate.seconds_left(&now).expect("time left");
    assert!(left < by_bytes_alone / 50.0, "{left}s left");
    assert!(left > 170.0, "1,700 files at 10 a second, not {left}s");
}

#[test]
fn close_or_unchanged_progress_is_not_measured() {
    let mut rate = TransferRate::default();
    let start = Instant::now();
    let total = (10 * MB, 10);
    assert!(!rate.sample(start, &progress(MB, 1, total)));
    assert!(!rate.sample(
        start + Duration::from_millis(100),
        &progress(2 * MB, 2, total)
    ));
    assert!(!rate.sample(start + Duration::from_secs(1), &progress(MB, 1, total)));
    assert_eq!(rate.bytes_per_second(), None);
    assert_eq!(rate.seconds_left(&progress(MB, 1, total)), None);
    assert!(rate.sample(start + Duration::from_secs(1), &progress(2 * MB, 2, total)));
}

#[test]
fn history_keeps_the_latest_speeds_until_reset() {
    let mut rate = TransferRate::default();
    let history = rate.history();
    let start = Instant::now();
    let samples = HISTORY as u64 + 20;
    for second in 0..=samples {
        let now = start + Duration::from_secs(second);
        rate.sample(now, &progress(second * MB, 0, (samples * MB, 1)));
    }
    assert_eq!(history.speeds().len(), HISTORY);
    rate.reset();
    assert!(history.speeds().is_empty());
    assert_eq!(rate.bytes_per_second(), None);
}
