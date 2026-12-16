// SPDX-License-Identifier: MIT

use std::{
    cell::{Ref, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

use super::TransferProgressSnapshot;

const SAMPLE_INTERVAL: Duration = Duration::from_millis(250);
const HISTORY: usize = 120;

#[derive(Clone, Copy)]
struct Sample {
    at: Instant,
    bytes: u64,
    files: usize,
}

/// The latest smoothed speeds in bytes per second, oldest first.
#[derive(Clone, Default)]
pub(super) struct SpeedHistory(Rc<RefCell<VecDeque<f64>>>);

impl SpeedHistory {
    pub(super) fn speeds(&self) -> Ref<'_, VecDeque<f64>> {
        self.0.borrow()
    }

    fn push(&self, speed: f64) {
        let mut speeds = self.0.borrow_mut();
        if speeds.len() == HISTORY {
            speeds.pop_front();
        }
        speeds.push_back(speed);
    }
}

/// How fast a transfer runs, measured only as its progress arrives.
#[derive(Default)]
pub(in crate::ui::browser) struct TransferRate {
    first: Option<Sample>,
    last: Option<Sample>,
    bytes_per_second: Option<f64>,
    files_per_second: Option<f64>,
    history: SpeedHistory,
}

impl TransferRate {
    pub(super) fn history(&self) -> SpeedHistory {
        self.history.clone()
    }

    pub(super) fn reset(&mut self) {
        self.history.0.borrow_mut().clear();
        *self = Self {
            history: self.history.clone(),
            ..Self::default()
        };
    }

    pub(super) fn bytes_per_second(&self) -> Option<f64> {
        self.bytes_per_second
            .filter(|rate| rate.is_finite() && *rate > 0.0)
    }

    /// Whether the progress was far enough from the last to measure a new speed.
    pub(super) fn sample(&mut self, now: Instant, progress: &TransferProgressSnapshot) -> bool {
        let sample = Sample {
            at: now,
            bytes: progress.transferred_bytes,
            files: progress.completed_files,
        };
        let Some(last) = self.last else {
            self.first = Some(sample);
            self.last = Some(sample);
            return false;
        };
        let elapsed = now.duration_since(last.at);
        let advanced = sample.bytes > last.bytes || sample.files > last.files;
        if !advanced || elapsed < SAMPLE_INTERVAL {
            return false;
        }
        let seconds = elapsed.as_secs_f64();
        let bytes = sample.bytes.saturating_sub(last.bytes) as f64 / seconds;
        let files = sample.files.saturating_sub(last.files) as f64 / seconds;
        let speed = smoothed(self.bytes_per_second, bytes);
        self.bytes_per_second = Some(speed);
        self.files_per_second = Some(smoothed(self.files_per_second, files));
        self.history.push(speed);
        self.last = Some(sample);
        true
    }

    /// Leaves `paused` out of the speed and the time left.
    pub(super) fn skip(&mut self, paused: Duration) {
        for sample in [&mut self.first, &mut self.last].into_iter().flatten() {
            sample.at += paused;
        }
    }

    /// Many small files move few bytes a second, so the recent speed alone would promise days for
    /// the rest. The whole transfer's average speed plus the time those files take bounds it.
    pub(super) fn seconds_left(&self, progress: &TransferProgressSnapshot) -> Option<f64> {
        let bytes = progress
            .total_bytes?
            .checked_sub(progress.transferred_bytes)
            .filter(|left| *left > 0)? as f64;
        let recent = bytes / self.bytes_per_second()?;
        let files = progress
            .total_files
            .map(|total| total.saturating_sub(progress.completed_files) as f64);
        let paced = self
            .average_bytes_per_second()
            .zip(self.files_per_second.filter(|rate| *rate > 0.0))
            .zip(files)
            .map(|((average, files_per_second), files)| bytes / average + files / files_per_second);
        Some(paced.map_or(recent, |paced| recent.min(paced)))
    }

    fn average_bytes_per_second(&self) -> Option<f64> {
        let (first, last) = (self.first?, self.last?);
        let seconds = last.at.duration_since(first.at).as_secs_f64();
        let average = last.bytes.saturating_sub(first.bytes) as f64 / seconds;
        (average.is_finite() && average > 0.0).then_some(average)
    }

    #[cfg(test)]
    pub(super) fn set_for_test(&mut self, bytes_per_second: f64) {
        self.bytes_per_second = Some(bytes_per_second);
    }
}

/// Keeps the time left from jumping between samples.
fn smoothed(previous: Option<f64>, measured: f64) -> f64 {
    previous.map_or(measured, |previous| previous * 0.6 + measured * 0.4)
}

#[cfg(test)]
mod tests;
