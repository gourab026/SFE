// SPDX-License-Identifier: MIT

//! The background thread that keeps the stored text current while SFE runs.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use strata_preview::sandbox::picture_text::{ReadFailure, read_text};

use super::{PassEnd, PictureTextStore, Progress, Reading, store};

/// New and changed pictures are picked up this often while SFE runs.
const PASS_INTERVAL: Duration = Duration::from_secs(30 * 60);
const PAUSE_BETWEEN_PICTURES: Duration = Duration::from_millis(200);
const STOP_POLL: Duration = Duration::from_millis(20);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum ReaderStatus {
    #[default]
    Off,
    Starting,
    Reading(Progress),
    Done {
        pictures: usize,
    },
    Paused,
    NeedsModels,
    /// The sandbox cannot run; the text says why.
    Unavailable(String),
}

enum Command {
    Configure {
        enabled: bool,
        folders: Vec<PathBuf>,
    },
    Pause,
    Resume,
}

/// Recognition models and how to tell they are installed.
#[derive(Clone)]
pub struct Models {
    pub directory: PathBuf,
    pub installed: fn(&Path) -> bool,
}

/// Commands set `stop` before they are sent, so a running pass ends between
/// pictures, and the thread clears it once it takes the command.
pub struct PictureTextReader {
    commands: Sender<Command>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<ReaderStatus>>,
}

impl PictureTextReader {
    pub fn start(models: Models) -> Self {
        let (commands, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(ReaderStatus::Off));
        let worker = Worker {
            store: store(),
            models,
            stop: stop.clone(),
            status: status.clone(),
        };
        let spawned = std::thread::Builder::new()
            .name("sfe-picture-text".into())
            .spawn(move || {
                let _priority = rustix::process::setpriority_process(None, 19);
                worker.run(&receiver);
            });
        if let Err(error) = spawned {
            tracing::error!(%error, "the picture text reader failed to start");
        }
        Self {
            commands,
            stop,
            status,
        }
    }

    /// Turning reading off deletes the stored text.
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

struct Worker {
    store: &'static PictureTextStore,
    models: Models,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<ReaderStatus>>,
}

impl Worker {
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
                    self.pass(&folders);
                    due = Some(Instant::now() + PASS_INTERVAL);
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn configure(&self, enabled: bool, folders: &[PathBuf], paused: bool) {
        if !enabled {
            if let Err(error) = self.store.disable_and_clear() {
                tracing::warn!(%error, "unable to delete the text read from pictures");
            }
            self.set_status(ReaderStatus::Off);
            return;
        }
        self.store.enable();
        if let Err(error) = self.store.retain_folders(folders) {
            tracing::warn!(%error, "unable to save the text read from pictures");
        }
        self.set_status(if paused {
            ReaderStatus::Paused
        } else {
            ReaderStatus::Starting
        });
    }

    fn pass(&self, folders: &[PathBuf]) {
        if !(self.models.installed)(&self.models.directory) {
            self.set_status(ReaderStatus::NeedsModels);
            return;
        }
        let _reading = match self.store.try_lock_reading() {
            Ok(Some(lock)) => lock,
            // Another SFE process is reading the same pictures.
            Ok(None) => {
                self.set_status(ReaderStatus::Done {
                    pictures: self.store.picture_count(),
                });
                return;
            }
            Err(error) => {
                self.set_status(ReaderStatus::Unavailable(error.to_string()));
                return;
            }
        };
        let mut stopped_because = None;
        let end = self.store.run_pass(
            folders,
            &self.stop,
            |picture| self.read(picture, &mut stopped_because),
            |progress| self.set_status(ReaderStatus::Reading(progress)),
        );
        match (end, stopped_because) {
            (PassEnd::Finished, _) => self.set_status(ReaderStatus::Done {
                pictures: self.store.picture_count(),
            }),
            (PassEnd::Stopped, Some(status)) => self.set_status(status),
            // A command stopped the pass and sets the status itself.
            (PassEnd::Stopped, None) => {}
        }
    }

    fn read(&self, picture: &Path, stopped_because: &mut Option<ReaderStatus>) -> Reading {
        if !(self.models.installed)(&self.models.directory) {
            *stopped_because = Some(ReaderStatus::NeedsModels);
            return Reading::Stop;
        }
        let reading = match read_text(&self.models.directory, picture, &self.stop) {
            Ok(text) => Reading::Text(text),
            Err(ReadFailure::Picture(detail)) => {
                tracing::debug!(%detail, "a picture's text could not be read");
                Reading::Unreadable
            }
            Err(ReadFailure::Cancelled) => return Reading::Stop,
            Err(ReadFailure::Unavailable(reason)) => {
                *stopped_because = Some(ReaderStatus::Unavailable(reason));
                return Reading::Stop;
            }
        };
        self.rest();
        reading
    }

    /// Leaves the processor to other work between pictures.
    fn rest(&self) {
        let until = Instant::now() + PAUSE_BETWEEN_PICTURES;
        while Instant::now() < until && !self.stop.load(Ordering::Relaxed) {
            std::thread::sleep(STOP_POLL);
        }
    }
}
