// SPDX-License-Identifier: MIT

//! The background thread that keeps one opt-in index current while SFE runs.

use std::{
    fs, io,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use super::{PassEnd, Progress};

/// New and changed files are picked up this often while SFE runs.
const PASS_INTERVAL: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum ReaderStatus {
    #[default]
    Off,
    Starting,
    Reading(Progress),
    Done {
        items: usize,
    },
    Paused,
    NeedsModels,
    /// Reading cannot run; the text says why.
    Unavailable(String),
}

/// What one index does in a pass; the reader thread decides when.
pub trait IndexPass: Send + 'static {
    /// Starts accepting results, with what an earlier session stored.
    fn enable(&self);
    /// Stops accepting results and deletes what is stored.
    fn disable_and_clear(&self) -> io::Result<()>;
    /// Forgets what came from outside `folders`, at once.
    fn retain_folders(&self, folders: &[PathBuf]) -> io::Result<()>;
    fn try_lock_reading(&self) -> io::Result<Option<fs::File>>;
    fn count(&self) -> usize;
    /// `Err` with the status to show when a pass cannot start.
    fn ready(&self) -> Result<(), ReaderStatus>;
    /// Reads what is new or changed. Sets `stopped_because` when it stops for
    /// a reason the status should show.
    fn run(
        &self,
        folders: &[PathBuf],
        stop: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
        stopped_because: &mut Option<ReaderStatus>,
    ) -> PassEnd;
}

enum Command {
    Configure {
        enabled: bool,
        folders: Vec<PathBuf>,
    },
    Pause,
    Resume,
}

/// Commands set `stop` before they are sent, so a running pass ends between
/// files, and the thread clears it once it takes the command.
pub struct BackgroundReader {
    commands: Sender<Command>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<ReaderStatus>>,
}

impl BackgroundReader {
    /// Runs `pass` on a thread of its own at the lowest priority.
    pub fn start(name: &str, pass: impl IndexPass) -> Self {
        let (commands, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(ReaderStatus::Off));
        let worker = Worker {
            pass,
            stop: stop.clone(),
            status: status.clone(),
        };
        let spawned = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                // On Linux this lowers this thread only, not SFE.
                let _priority = rustix::process::setpriority_process(None, 19);
                worker.run(&receiver);
            });
        if let Err(error) = spawned {
            tracing::error!(%error, name, "a background reader failed to start");
        }
        Self {
            commands,
            stop,
            status,
        }
    }

    /// Turning reading off deletes what is stored.
    pub fn configure(&self, enabled: bool, folders: Vec<PathBuf>) {
        self.send(Command::Configure { enabled, folders });
    }

    pub fn pause(&self) {
        self.send(Command::Pause);
    }

    pub fn resume(&self) {
        self.send(Command::Resume);
    }

    pub fn status(&self) -> ReaderStatus {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn send(&self, command: Command) {
        self.stop.store(true, Ordering::Relaxed);
        let _sent = self.commands.send(command);
    }
}

struct Worker<P> {
    pass: P,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<ReaderStatus>>,
}

impl<P: IndexPass> Worker<P> {
    fn set_status(&self, status: ReaderStatus) {
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = status;
    }

    fn run(&self, commands: &Receiver<Command>) {
        let mut folders = Vec::new();
        let mut enabled = false;
        let mut paused = false;
        let mut due: Option<Instant> = None;
        loop {
            let command = match due {
                Some(at) => commands.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match command {
                Ok(command) => {
                    self.stop.store(false, Ordering::Relaxed);
                    match command {
                        Command::Configure {
                            enabled: on,
                            folders: chosen,
                        } => {
                            enabled = on;
                            folders = chosen;
                            self.configure(enabled, &folders, paused);
                        }
                        Command::Pause => {
                            paused = true;
                            if enabled {
                                self.set_status(ReaderStatus::Paused);
                            }
                        }
                        Command::Resume => paused = false,
                    }
                    due = (enabled && !paused).then(Instant::now);
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.read(&folders);
                    due = Some(Instant::now() + PASS_INTERVAL);
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn configure(&self, enabled: bool, folders: &[PathBuf], paused: bool) {
        if !enabled {
            if let Err(error) = self.pass.disable_and_clear() {
                tracing::warn!(%error, "unable to delete a background index");
            }
            self.set_status(ReaderStatus::Off);
            return;
        }
        self.pass.enable();
        if let Err(error) = self.pass.retain_folders(folders) {
            tracing::warn!(%error, "unable to save a background index");
        }
        self.set_status(if paused {
            ReaderStatus::Paused
        } else {
            ReaderStatus::Starting
        });
    }

    fn read(&self, folders: &[PathBuf]) {
        if let Err(status) = self.pass.ready() {
            self.set_status(status);
            return;
        }
        let _reading = match self.pass.try_lock_reading() {
            Ok(Some(lock)) => lock,
            // Another SFE process is reading the same files.
            Ok(None) => {
                self.set_status(ReaderStatus::Done {
                    items: self.pass.count(),
                });
                return;
            }
            Err(error) => {
                self.set_status(ReaderStatus::Unavailable(error.to_string()));
                return;
            }
        };
        let mut stopped_because = None;
        let end = self.pass.run(
            folders,
            &self.stop,
            &mut |progress| self.set_status(ReaderStatus::Reading(progress)),
            &mut stopped_because,
        );
        match (end, stopped_because) {
            (PassEnd::Finished, _) => self.set_status(ReaderStatus::Done {
                items: self.pass.count(),
            }),
            (PassEnd::Stopped, Some(status)) => self.set_status(status),
            // A command stopped the pass and sets the status itself.
            (PassEnd::Stopped, None) => {}
        }
    }
}
