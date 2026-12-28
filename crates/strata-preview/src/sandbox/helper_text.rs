// SPDX-License-Identifier: MIT

//! Text that a read-only bubblewrap child gives for one file: the text in a
//! picture, or the text of a PDF. A bad file or a runaway decode ends with
//! that file alone.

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
const MAX_PICTURE_TEXT_BYTES: u64 = 256 * 1024;
/// Enough of a document's start to tell what it is about.
const MAX_DOCUMENT_TEXT_BYTES: u64 = 64 * 1024;
const SANDBOX_MODELS: &str = "/models";

#[derive(Debug, Eq, PartialEq)]
pub enum ReadFailure {
    Cancelled,
    /// The sandbox cannot run, so no file can be read.
    Unavailable(String),
    /// This file could not be read.
    Unreadable(String),
}

/// What the helper is asked to do with one file.
struct TextJob<'a> {
    operation: &'static str,
    models: Option<&'a Path>,
    input: &'a Path,
    max_bytes: u64,
}

/// The text in `picture`, read with the recognition models in `models`.
pub fn read_picture_text(
    models: &Path,
    picture: &Path,
    cancelled: &AtomicBool,
) -> Result<String, ReadFailure> {
    let job = TextJob {
        operation: "read-text",
        models: Some(models),
        input: picture,
        max_bytes: MAX_PICTURE_TEXT_BYTES,
    };
    read(&job, cancelled)
}

/// The text of the first pages of the PDF at `document`.
pub fn read_pdf_text(document: &Path, cancelled: &AtomicBool) -> Result<String, ReadFailure> {
    let job = TextJob {
        operation: "pdf-text",
        models: None,
        input: document,
        max_bytes: MAX_DOCUMENT_TEXT_BYTES,
    };
    read(&job, cancelled)
}

fn read(job: &TextJob<'_>, cancelled: &AtomicBool) -> Result<String, ReadFailure> {
    let output = PrivateOutput::create()
        .map_err(|error| ReadFailure::Unavailable(crate::error_text::io_error_message(&error)))?;
    let mut child = spawn(job, output.path())?;
    let stdout = child
        .stdout()
        .ok_or_else(|| ReadFailure::Unavailable("Missing text helper pipe".to_owned()))?;
    let reader = TimedPipeReader {
        fd: stdout,
        timeout: READ_INACTIVITY_TIMEOUT,
        cancelled,
    };
    let mut bytes = Vec::new();
    let read = reader.take(job.max_bytes).read_to_end(&mut bytes);
    if cancelled.load(Ordering::Relaxed) {
        terminate(&mut child);
        return Err(ReadFailure::Cancelled);
    }
    if let Err(error) = read {
        terminate(&mut child);
        return Err(ReadFailure::Unreadable(error.to_string()));
    }
    if bytes.len() as u64 == job.max_bytes {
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
            Ok(Some(_)) => {
                return Err(ReadFailure::Unreadable("The text reader failed".to_owned()));
            }
            Ok(None) if Instant::now() >= deadline => {
                terminate(child);
                return Err(ReadFailure::Unreadable(
                    "The text reader did not exit".to_owned(),
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) => {
                terminate(child);
                return Err(ReadFailure::Unreadable(error.to_string()));
            }
        }
    }
}

fn spawn(job: &TextJob<'_>, private_output: &Path) -> Result<Renderer, ReadFailure> {
    let input = job
        .input
        .canonicalize()
        .map_err(|error| ReadFailure::Unreadable(error.to_string()))?;
    let unavailable = ReadFailure::Unavailable;
    let models = job
        .models
        .map(Path::canonicalize)
        .transpose()
        .map_err(|error| unavailable(crate::error_text::io_error_message(&error)))?;
    let current_executable = std::env::current_exe()
        .map_err(|error| unavailable(format!("Unable to locate the Strata executable: {error}")))?;
    let running_executable = PathBuf::from(format!("/proc/{}/exe", std::process::id()));
    let executable =
        resolve_renderer_executable(&current_executable, &running_executable, private_output)
            .map_err(unavailable)?;
    let bwrap = crate::trusted_command::resolve_unprivileged("bwrap")
        .map_err(|error| unavailable(super::sandbox_unavailable(&error)))?;
    let job = TextJob {
        models: models.as_deref(),
        input: &input,
        ..*job
    };
    let mut command = text_command(&bwrap, &executable, &job);
    spawn_renderer(&mut command).map_err(|error| unavailable(super::sandbox_start_failed(&error)))
}

/// One thread at the helper's own lowest priority, no network, no writes, and
/// only the executable, the models if any and the file in view.
fn text_command(bwrap: &Path, executable: &Path, job: &TextJob<'_>) -> Command {
    let input = sandbox_input_path(job.input);
    let mut command = runtime_command(bwrap, false);
    command.arg("--ro-bind").arg(executable).arg("/app/strata");
    if let Some(models) = job.models {
        command.arg("--ro-bind").arg(models).arg(SANDBOX_MODELS);
    }
    command.arg("--ro-bind").arg(job.input).arg(&input);
    command.args(["--setenv", "MALLOC_ARENA_MAX", "1"]);
    command.args(["--setenv", "RTEN_NUM_THREADS", "1"]);
    command.arg("--");
    command
        .arg(&super::runtime::current().prlimit)
        .arg(format!("--as={ADDRESS_SPACE_LIMIT_BYTES}"))
        .arg(format!("--cpu={CPU_TIME_LIMIT_SECS}"))
        .arg("--fsize=0")
        .arg("--");
    command.args(["/app/strata", "--preview-helper", job.operation]);
    if job.models.is_some() {
        command.arg(SANDBOX_MODELS);
    }
    command.arg(&input);
    let mut command = super::flatpak::boxed(command);
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests;
