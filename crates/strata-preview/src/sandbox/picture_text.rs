// SPDX-License-Identifier: MIT

//! Reads the text in one picture in a read-only bubblewrap child, so a bad
//! picture or a runaway decode ends with that picture alone.

use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use super::*;

const CPU_TIME_LIMIT_SECS: u64 = 60;
const READ_INACTIVITY_TIMEOUT: Duration = Duration::from_secs(30);
const EXIT_WAIT: Duration = Duration::from_secs(2);
/// More text than a picture holds; anything past it is dropped.
const MAX_TEXT_BYTES: u64 = 256 * 1024;
const SANDBOX_MODELS: &str = "/models";

#[derive(Debug, Eq, PartialEq)]
pub enum ReadFailure {
    Cancelled,
    /// The sandbox cannot run, so no picture can be read.
    Unavailable(String),
    /// This picture could not be read.
    Picture(String),
}

/// The text in `picture`, read with the recognition models in `models`.
pub fn read_text(
    models: &Path,
    picture: &Path,
    cancelled: &AtomicBool,
) -> Result<String, ReadFailure> {
    let output = PrivateOutput::create()
        .map_err(|error| ReadFailure::Unavailable(crate::error_text::io_error_message(&error)))?;
    let mut child = spawn(models, picture, output.path())?;
    let stdout = child
        .stdout()
        .ok_or_else(|| ReadFailure::Unavailable("Missing text recognition pipe".to_owned()))?;
    let reader = TimedPipeReader {
        fd: stdout,
        timeout: READ_INACTIVITY_TIMEOUT,
        cancelled,
    };
    let mut bytes = Vec::new();
    let read = reader.take(MAX_TEXT_BYTES).read_to_end(&mut bytes);
    if cancelled.load(Ordering::Relaxed) {
        terminate(&mut child);
        return Err(ReadFailure::Cancelled);
    }
    if let Err(error) = read {
        terminate(&mut child);
        return Err(ReadFailure::Picture(error.to_string()));
    }
    if bytes.len() as u64 == MAX_TEXT_BYTES {
        terminate(&mut child);
    } else {
        finish(&mut child, cancelled)?;
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn finish(child: &mut Renderer, cancelled: &AtomicBool) -> Result<(), ReadFailure> {
    let deadline = Instant::now() + EXIT_WAIT;
    loop {
        if cancelled.load(Ordering::Relaxed) {
            terminate(child);
            return Err(ReadFailure::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err(ReadFailure::Picture("The text reader failed".to_owned())),
            Ok(None) if Instant::now() >= deadline => {
                terminate(child);
                return Err(ReadFailure::Picture(
                    "The text reader did not exit".to_owned(),
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) => {
                terminate(child);
                return Err(ReadFailure::Picture(error.to_string()));
            }
        }
    }
}

fn spawn(models: &Path, picture: &Path, private_output: &Path) -> Result<Renderer, ReadFailure> {
    let picture = picture
        .canonicalize()
        .map_err(|error| ReadFailure::Picture(error.to_string()))?;
    let unavailable = ReadFailure::Unavailable;
    let models = models
        .canonicalize()
        .map_err(|error| unavailable(crate::error_text::io_error_message(&error)))?;
    let current_executable = std::env::current_exe()
        .map_err(|error| unavailable(format!("Unable to locate the Strata executable: {error}")))?;
    let running_executable = PathBuf::from(format!("/proc/{}/exe", std::process::id()));
    let executable =
        resolve_renderer_executable(&current_executable, &running_executable, private_output)
            .map_err(unavailable)?;
    let bwrap = crate::trusted_command::resolve_unprivileged("bwrap")
        .map_err(|error| unavailable(super::sandbox_unavailable(&error)))?;
    let mut command = text_command(&bwrap, &executable, &models, &picture);
    spawn_renderer(&mut command).map_err(|error| unavailable(super::sandbox_start_failed(&error)))
}

/// One recognition thread at the helper's own lowest priority, no network, no
/// writes, and only the executable, the models and the picture in view.
fn text_command(bwrap: &Path, executable: &Path, models: &Path, picture: &Path) -> Command {
    let input = sandbox_input_path(picture);
    let mut command = runtime_command(bwrap, false);
    command.arg("--ro-bind").arg(executable).arg("/app/strata");
    command.arg("--ro-bind").arg(models).arg(SANDBOX_MODELS);
    command.arg("--ro-bind").arg(picture).arg(&input);
    command.args(["--setenv", "MALLOC_ARENA_MAX", "1"]);
    command.args(["--setenv", "RTEN_NUM_THREADS", "1"]);
    command.arg("--");
    command
        .arg(&super::runtime::current().prlimit)
        .arg(format!("--as={ADDRESS_SPACE_LIMIT_BYTES}"))
        .arg(format!("--cpu={CPU_TIME_LIMIT_SECS}"))
        .arg("--fsize=0")
        .arg("--");
    command
        .args([
            "/app/strata",
            "--preview-helper",
            "read-text",
            SANDBOX_MODELS,
        ])
        .arg(&input);
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests;
