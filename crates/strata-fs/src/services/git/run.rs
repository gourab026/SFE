// SPDX-License-Identifier: MIT

//! Runs Git to change a repository or to contact its server.
//!
//! Unlike the reading runner above, it waits as long as Git needs, keeps what Git
//! said, and lets the user's own login and signing work. Callers decide through
//! `settings` which commands of the repository may run; see [`super::trust`].

use std::{
    ffi::{OsStr, OsString},
    io::{Read, Write},
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process_group};
use strata_core::trusted_command;

use super::progress::{self, Progress};

const POLL: Duration = Duration::from_millis(20);
const MAX_OUTPUT: usize = 32 * 1024 * 1024;
/// How long Git may tidy up after a cancel before it is ended by force.
const GRACE: Duration = Duration::from_secs(5);
/// A hook can leave a program behind that keeps the output open.
const LAST_OUTPUT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reach {
    /// Stays on this computer. Runs to its end, since stopping a change halfway
    /// could leave a lock file or half a checkout behind.
    Local,
    /// Contacts a server, and can be cancelled.
    Server,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Failure {
    /// Git, or the helper that starts it, is not installed.
    Missing,
    Cancelled,
    /// Another program holds one of the repository's lock files.
    Locked,
    TooMuchOutput,
    Refused(Refusal),
}

/// What Git answered when it did not do what was asked, in English.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Refusal {
    pub code: Option<i32>,
    pub output: Vec<u8>,
    pub message: String,
}

pub(super) struct Run<'a> {
    pub(super) program: &'a Path,
    pub(super) top: &'a Path,
    pub(super) settings: &'a [(OsString, OsString)],
    pub(super) reach: Reach,
    pub(super) protocols: &'a str,
    pub(super) cancel: &'a AtomicBool,
    pub(super) progress: &'a dyn Fn(Progress),
}

impl Run<'_> {
    /// Returns what Git printed. `input` is what it reads, such as a message or paths.
    pub(super) fn run(
        &self,
        arguments: &[impl AsRef<OsStr>],
        input: Vec<u8>,
    ) -> Result<Vec<u8>, Failure> {
        let mut child = self
            .command(arguments)?
            .spawn()
            .map_err(|_| Failure::Missing)?;
        if let Some(mut stdin) = child.stdin.take() {
            // Git may answer before it has read everything.
            std::thread::spawn(move || stdin.write_all(&input));
        }
        let output = child.stdout.take().map(Stream::of);
        let message = child.stderr.take().map(Stream::of);
        let status = self.wait(&mut child, message.as_ref())?;
        let output = output.map(Stream::finish).unwrap_or_default();
        let message = message.map(Stream::finish).unwrap_or_default();
        if !status.success() {
            return Err(refusal(status, output.bytes, &message.bytes));
        }
        if output.cut {
            return Err(Failure::TooMuchOutput);
        }
        Ok(output.bytes)
    }

    fn command(&self, arguments: &[impl AsRef<OsStr>]) -> Result<Command, Failure> {
        // Without a terminal, neither Git nor ssh can wait for an answer nobody sees. Outside
        // a Flatpak a program has none anyway, and `setsid` would hide how it ended.
        let mut command = if crate::host::is_flatpak() {
            Command::new("env")
        } else {
            Command::new(trusted_command::resolve("setsid").map_err(|_| Failure::Missing)?)
        };
        crate::child_environment::restore_command(&mut command);
        for (name, _) in crate::host::variables() {
            if name.as_bytes().starts_with(b"GIT_") {
                command.env_remove(name);
            }
        }
        command
            .arg(self.program)
            .args(["--literal-pathspecs", "-C"])
            .arg(self.top)
            .args(arguments)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "/bin/false")
            .env("GIT_SEQUENCE_EDITOR", "/bin/false")
            .env("GIT_MERGE_AUTOEDIT", "no")
            .env("GIT_ALLOW_PROTOCOL", self.protocols)
            // Hooks inherit this, so it keeps UTF-8 while Git answers in English.
            .env("LC_ALL", "C.UTF-8")
            .env_remove("LANGUAGE")
            .env("GIT_CONFIG_COUNT", self.settings.len().to_string());
        if self.reach == Reach::Local {
            command.env("GIT_NO_LAZY_FETCH", "1");
        }
        for (index, (key, value)) in self.settings.iter().enumerate() {
            command
                .env(format!("GIT_CONFIG_KEY_{index}"), key)
                .env(format!("GIT_CONFIG_VALUE_{index}"), value);
        }
        command.current_dir("/");
        let mut command = crate::host::attached(command);
        if crate::host::is_flatpak() {
            command.process_group(0);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Ok(command)
    }

    fn wait(&self, child: &mut Child, message: Option<&Stream>) -> Result<ExitStatus, Failure> {
        let mut reported = None;
        // Most commands are done within a few milliseconds.
        let mut pause = Duration::from_millis(1);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Ok(status),
                Ok(None) if self.is_cancelled() => {
                    end(child);
                    return Err(Failure::Cancelled);
                }
                Ok(None) => {
                    let latest = message.and_then(Stream::progress);
                    if let Some(progress) = latest.filter(|_| latest != reported) {
                        (self.progress)(progress);
                        reported = latest;
                    }
                    std::thread::sleep(pause);
                    pause = (pause * 2).min(POLL);
                }
                Err(_) => return Err(Failure::Refused(Refusal::default())),
            }
        }
    }

    fn is_cancelled(&self) -> bool {
        self.reach == Reach::Server && self.cancel.load(Ordering::Relaxed)
    }
}

/// Asks the run and everything it started to stop, so Git removes its own lock files.
fn end(child: &mut Child) {
    // `setsid`, or the new group in a Flatpak, made the child the leader of its own group.
    let group = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    let signal = |signal| group.is_some_and(|group| kill_process_group(group, signal).is_ok());
    let mut asked = false;
    let deadline = Instant::now() + GRACE;
    while Instant::now() < deadline {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        // Until `setsid` has run there is no such group yet.
        asked = asked || signal(crate::host::stop_signal());
        std::thread::sleep(POLL);
    }
    signal(Signal::KILL);
    let _ = child.wait();
}

fn refusal(status: ExitStatus, output: Vec<u8>, message: &[u8]) -> Failure {
    let message = progress::without(message);
    if message.contains(".lock': File exists") {
        return Failure::Locked;
    }
    Failure::Refused(Refusal {
        code: status.code(),
        output,
        message,
    })
}

#[derive(Default)]
struct Text {
    bytes: Vec<u8>,
    /// More came than is kept.
    cut: bool,
}

/// Collects one output of a run while it goes on.
struct Stream {
    text: Arc<Mutex<Text>>,
    ended: mpsc::Receiver<()>,
}

impl Stream {
    fn of(mut source: impl Read + Send + 'static) -> Self {
        let text = Arc::new(Mutex::new(Text::default()));
        let (sender, ended) = mpsc::channel();
        let kept = text.clone();
        std::thread::spawn(move || {
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(count @ 1..) = source.read(&mut buffer) {
                let mut text = kept.lock().unwrap_or_else(PoisonError::into_inner);
                // Reads on past the limit: a full pipe would stop a change halfway.
                let room = MAX_OUTPUT.saturating_sub(text.bytes.len()).min(count);
                text.bytes.extend_from_slice(&buffer[..room]);
                text.cut |= room < count;
            }
            let _ = sender.send(());
        });
        Self { text, ended }
    }

    fn progress(&self) -> Option<Progress> {
        let text = self.text.lock().unwrap_or_else(PoisonError::into_inner);
        progress::latest(&text.bytes)
    }

    fn finish(self) -> Text {
        let _ = self.ended.recv_timeout(LAST_OUTPUT);
        std::mem::take(&mut *self.text.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
