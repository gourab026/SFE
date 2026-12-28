// SPDX-License-Identifier: MIT

//! Reads how far a transfer is from what Git prints for people.

/// Enough for Git's last few updates.
const TAIL: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Progress {
    pub percent: u8,
    /// Sent or received so far; Git does not know the total.
    pub bytes: Option<u64>,
}

/// The newest progress in what Git has printed so far.
pub(super) fn latest(printed: &[u8]) -> Option<Progress> {
    let tail = &printed[printed.len().saturating_sub(TAIL)..];
    let tail = String::from_utf8_lossy(tail);
    tail.rsplit(['\r', '\n']).find_map(read)
}

/// Reads `Writing objects:  45% (9/20), 1.40 MiB | 2.00 MiB/s`.
fn read(line: &str) -> Option<Progress> {
    let (step, rest) = line.split_once(" objects:")?;
    if !["Writing", "Receiving"].contains(&step) {
        return None;
    }
    let (percent, rest) = rest.split_once('%')?;
    let percent: u8 = percent.trim().parse().ok()?;
    let amount = rest.split_once("), ").map(|(_, amount)| amount);
    (percent <= 100).then(|| Progress {
        percent,
        bytes: amount.and_then(read_bytes),
    })
}

fn read_bytes(amount: &str) -> Option<u64> {
    let mut words = amount.split_whitespace();
    let number: f64 = words.next()?.parse().ok()?;
    let unit = match words.next()?.trim_end_matches(',') {
        "bytes" => 1.0,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((number * unit) as u64)
}

/// What is left for a person to read once the counting is taken out.
pub(super) fn without(printed: &[u8]) -> String {
    let printed = String::from_utf8_lossy(printed);
    let lines = printed.lines().filter(|line| {
        let counting = line.contains(" objects:") || line.contains(" deltas:");
        !(counting && line.contains('%'))
    });
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}
