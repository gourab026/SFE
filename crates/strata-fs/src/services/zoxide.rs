// SPDX-License-Identifier: MIT

//! Reads the folders zoxide ranks, so jump to folder knows the terminal's history too.

use std::{
    io::{self, Read},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const FOLDER_LIMIT: usize = 2_000;
const OUTPUT_LIMIT: u64 = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(3);

/// zoxide's folders with their scores, best first. `NotFound` when zoxide is not
/// installed in a trusted system location.
pub fn folders() -> io::Result<Vec<(PathBuf, f64)>> {
    let program = strata_core::trusted_command::resolve("zoxide")
        .map_err(|error| io::Error::new(io::ErrorKind::NotFound, error))?;
    let mut command = Command::new(program);
    command.args(["query", "--list", "--score"]);
    let mut child = crate::host::attached(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        stdout
            .take(OUTPUT_LIMIT)
            .read_to_end(&mut text)
            .map(|_| text)
    });
    let deadline = Instant::now() + TIMEOUT;
    while child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let text = reader
        .join()
        .map_err(|_| io::Error::other("zoxide reader stopped"))??;
    Ok(parse(&String::from_utf8_lossy(&text)))
}

/// Parses `zoxide query --list --score` lines: a score, then an absolute path.
pub fn parse(text: &str) -> Vec<(PathBuf, f64)> {
    text.lines()
        .filter_map(|line| {
            let (score, path) = line.trim_start().split_once(' ')?;
            let score: f64 = score.parse().ok().filter(|score: &f64| score.is_finite())?;
            let path = PathBuf::from(path);
            (path.is_absolute() && score > 0.0).then_some((path, score))
        })
        .take(FOLDER_LIMIT)
        .collect()
}

#[cfg(test)]
mod tests;
