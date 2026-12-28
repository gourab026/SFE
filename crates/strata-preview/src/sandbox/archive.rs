// SPDX-License-Identifier: MIT

//! Runs libarchive in a read-only bubblewrap child; the parent writes extracted members.

use std::{
    io::Read,
    path::Path,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use crate::{archive_stream as wire, model::ArchiveFormat};

use super::*;

// Enough for hundreds of gigabytes; the inactivity timeout is what stops a stuck decoder.
const CPU_TIME_LIMIT_SECS: u64 = 4 * 60 * 60;
// Limit stalls, not the total time spent extracting a large archive.
const READ_INACTIVITY_TIMEOUT: Duration = Duration::from_secs(30);

pub enum Member<'a> {
    Directory,
    File {
        size: Option<u64>,
        body: &'a mut dyn Read,
    },
    Symlink(&'a [u8]),
    HardLink(&'a [u8]),
}

/// Callback errors lose their kind; only decoder failures retain it across the wire.
pub fn stream_archive(
    archive_path: &Path,
    format: ArchiveFormat,
    cancelled: &AtomicBool,
    on_member: impl FnMut(&[u8], Member<'_>, wire::WireMetadata) -> Result<(), String>,
) -> Result<(), wire::Failure> {
    let mut child = spawn(archive_path, format)?;
    let stdout = child
        .stdout()
        .ok_or_else(|| "Missing archive extraction pipe".to_owned())?;
    let reader = TimedPipeReader {
        fd: stdout,
        timeout: READ_INACTIVITY_TIMEOUT,
        cancelled,
    };
    let result = drive(reader, on_member);
    if result.is_err() {
        terminate(&mut child);
    } else {
        reap(&mut child, cancelled)?;
    }
    result
}

fn drive(
    mut reader: impl Read,
    mut on_member: impl FnMut(&[u8], Member<'_>, wire::WireMetadata) -> Result<(), String>,
) -> Result<(), wire::Failure> {
    wire::read_magic(&mut reader).map_err(|error| error.to_string())?;
    loop {
        let record = wire::read_record(&mut reader).map_err(|error| error.to_string())?;
        match record {
            wire::Record::End => return Ok(()),
            wire::Record::Error(failure) => return Err(failure),
            wire::Record::Directory(name, metadata) => {
                on_member(&name, Member::Directory, metadata)?;
            }
            wire::Record::Link(link, metadata) => {
                let member = match link.kind {
                    wire::LinkKind::Symbolic => Member::Symlink(&link.target),
                    wire::LinkKind::Hard => Member::HardLink(&link.target),
                };
                on_member(&link.name, member, metadata)?;
            }
            wire::Record::File(name, size, metadata) => {
                let mut body = wire::FileBody::new(&mut reader, size);
                on_member(
                    &name,
                    Member::File {
                        size,
                        body: &mut body,
                    },
                    metadata,
                )?;
                std::io::copy(&mut body, &mut std::io::sink()).map_err(wire::Failure::from_io)?;
            }
        }
    }
}

fn reap(child: &mut Renderer, cancelled: &AtomicBool) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if cancelled.load(Ordering::Relaxed) {
            terminate(child);
            return Ok(());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(wire::HELPER_STOPPED.to_owned())
                };
            }
            Ok(None) if Instant::now() >= deadline => {
                terminate(child);
                return Ok(());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) => {
                terminate(child);
                return Err(format!("Unable to monitor the archive helper: {error}"));
            }
        }
    }
}

fn spawn(archive_path: &Path, format: ArchiveFormat) -> Result<Renderer, String> {
    let archive_path = archive_path
        .canonicalize()
        .map_err(|error| crate::error_text::io_error_message(&error))?;
    let output =
        PrivateOutput::create().map_err(|error| crate::error_text::io_error_message(&error))?;
    let current_executable = std::env::current_exe()
        .map_err(|error| format!("Unable to locate the Strata executable: {error}"))?;
    let running_executable = PathBuf::from(format!("/proc/{}/exe", std::process::id()));
    let executable =
        resolve_renderer_executable(&current_executable, &running_executable, output.path())?;
    let bwrap = crate::trusted_command::resolve_unprivileged("bwrap")
        .map_err(|error| super::sandbox_unavailable(&error))?;
    let mut command = extraction_command(&bwrap, &executable, &archive_path, format);
    spawn_renderer(&mut command).map_err(|error| super::sandbox_start_failed(&error))
}

fn extraction_command(
    bwrap: &Path,
    executable: &Path,
    archive_path: &Path,
    format: ArchiveFormat,
) -> Command {
    let sandbox_input = sandbox_input_path(archive_path);
    let mut command = runtime_command(bwrap, false);
    command.arg("--ro-bind").arg(executable).arg("/app/strata");
    command
        .arg("--ro-bind")
        .arg(archive_path)
        .arg(&sandbox_input);
    command.args(["--setenv", "MALLOC_ARENA_MAX", "1"]);
    command.arg("--");
    command
        .arg(&super::runtime::current().prlimit)
        .arg(format!("--as={ADDRESS_SPACE_LIMIT_BYTES}"))
        .arg(format!("--cpu={CPU_TIME_LIMIT_SECS}"))
        .arg("--fsize=0")
        .arg("--");
    command
        .args(["/app/strata", "--preview-helper", "extract-archive"])
        .arg(format.extension())
        .arg(&sandbox_input);
    let mut command = super::flatpak::boxed(command);
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests;
