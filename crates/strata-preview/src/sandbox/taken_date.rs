// SPDX-License-Identifier: MIT

//! When a picture or video was taken, as its own file says.

use serde::{Deserialize, Serialize};

pub const MAX_BYTES: u64 = 256;

/// A clock reading without a time zone, in calendar order.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct WallTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl WallTime {
    /// Cameras that lost their clock write zeros, spaces or impossible dates.
    pub fn is_plausible(self) -> bool {
        (1826..=2200).contains(&self.year)
            && (1..=12).contains(&self.month)
            && (1..=31).contains(&self.day)
            && self.hour < 24
            && self.minute < 60
            && self.second <= 60
    }
}

/// Photos carry the camera's wall clock, videos a point in time. Both absent: the file
/// says nothing.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct TakenDate {
    pub clock: Option<WallTime>,
    pub unix_seconds: Option<i64>,
}

impl TakenDate {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Date taken exceeds the size limit".into());
        }
        let taken: Self = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        Ok(Self {
            clock: taken.clock.filter(|clock| clock.is_plausible()),
            unix_seconds: taken
                .unix_seconds
                .filter(|seconds| (0..=7_258_118_400).contains(seconds)),
        })
    }
}

#[cfg(test)]
mod tests;
