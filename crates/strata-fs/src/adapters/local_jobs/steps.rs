// SPDX-License-Identifier: MIT

//! Runs a macro: each action works on the files the one before it made.

use std::{collections::HashSet, sync::PoisonError};

use super::*;
use crate::model::{ActionInput, InputKind};
use crate::services::BoundedLog;

/// One bar covers every step, however many files each of them has.
const PROGRESS_UNITS: usize = 100;

struct Macro<'a> {
    actions: &'a [ActionHandle],
    parent: PathBuf,
    source: InvocationSource,
    runtime_root: &'a Path,
    sink: &'a ActionEventSink,
    cancellation: &'a Cancellation,
    log: BoundedLog,
    /// What the last step that reported any files made.
    created: Vec<PathBuf>,
}

#[derive(Default)]
struct Reported {
    made: Vec<PathBuf>,
    /// What was made and what was left as it is, in the order it was reported.
    next: Vec<PathBuf>,
}

/// Why a macro ended before its last step finished.
enum Stop {
    Cancelled,
    Failed(String),
}

pub(super) fn run(
    actions: &[ActionHandle],
    run: Invocation,
    runtime_root: &Path,
    sink: &ActionEventSink,
    cancellation: &Cancellation,
) -> io::Result<ActionRunEvent> {
    let mut chain = Macro {
        actions,
        parent: run.parent,
        source: run.source,
        runtime_root,
        sink,
        cancellation,
        log: BoundedLog::default(),
        created: Vec::new(),
    };
    let result = chain.run_all(run.inputs);
    for path in std::mem::take(&mut chain.created) {
        sink(ActionRunEvent::Created(path));
    }
    let (code, signal) = match result {
        Ok(()) => (Some(0), None),
        Err(Stop::Cancelled) => (None, Some(Signal::TERM.as_raw())),
        Err(Stop::Failed(reason)) => {
            sink(ActionRunEvent::LogTail(chain.log.text().to_owned()));
            return Ok(ActionRunEvent::Failed(reason));
        }
    };
    Ok(ActionRunEvent::Exited {
        code,
        signal,
        log: chain.log.text().to_owned(),
    })
}

impl Macro<'_> {
    fn run_all(&mut self, mut files: Vec<PathBuf>) -> Result<(), Stop> {
        for (index, action) in self.actions.iter().enumerate() {
            self.log.push(&format!("{}\n", self.heading(index)));
            check_inputs(index, action, &files)?;
            files = self.run_step(index, action, files)?;
        }
        Ok(())
    }

    fn heading(&self, index: usize) -> String {
        rust_i18n::t!(
            "Step %{number} of %{total}: %{name}",
            number = index + 1,
            total = self.actions.len(),
            name = self.actions[index].name()
        )
        .into_owned()
    }

    /// The files the next step works on: what this one made, or the same files if it made none.
    fn run_step(
        &mut self,
        index: usize,
        action: &ActionHandle,
        files: Vec<PathBuf>,
    ) -> Result<Vec<PathBuf>, Stop> {
        let batches: Vec<Vec<PathBuf>> = match action.definition.run.mode {
            ExecutionMode::WholeSelection => vec![files],
            ExecutionMode::PerItem => files.into_iter().map(|file| vec![file]).collect(),
        };
        let per_item = action.definition.run.mode == ExecutionMode::PerItem;
        let total = batches.len();
        let mut next = Vec::new();
        let mut known = HashSet::new();
        let mut reported = Vec::new();
        for (batch, inputs) in batches.into_iter().enumerate() {
            let batch_reported = self.run_batch(
                Batch {
                    step: index,
                    number: batch,
                    total,
                },
                action,
                inputs.clone(),
                per_item.then_some((batch + 1, total)),
            )?;
            let result = if batch_reported.next.is_empty() {
                &inputs
            } else {
                &batch_reported.next
            };
            for path in result {
                if fs::symlink_metadata(path).is_ok() && known.insert(path.clone()) {
                    next.push(path.clone());
                }
            }
            reported.extend(batch_reported.made);
        }
        if !reported.is_empty() {
            self.created = reported;
        }
        Ok(next)
    }

    fn run_batch(
        &mut self,
        batch: Batch,
        action: &ActionHandle,
        inputs: Vec<PathBuf>,
        position: Option<(usize, usize)>,
    ) -> Result<Reported, Stop> {
        if self.cancellation.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let heading = self.heading(batch.step);
        let steps = self.actions.len();
        (self.sink)(batch.progress(steps, 0.0, &heading));
        let reported = Arc::new(Mutex::new(Reported::default()));
        let invocation = Invocation {
            inputs,
            parent: self.parent.clone(),
            source: self.source,
            position,
        };
        let watcher = {
            let (sink, reported) = (self.sink.clone(), reported.clone());
            let earlier = self.log.text().to_owned();
            let watched: ActionEventSink = Arc::new(move |event| match event {
                ActionRunEvent::Created(path) => {
                    let mut reported = reported.lock().unwrap_or_else(PoisonError::into_inner);
                    reported.next.push(path.clone());
                    reported.made.push(path);
                }
                ActionRunEvent::Unchanged(path) => {
                    let mut reported = reported.lock().unwrap_or_else(PoisonError::into_inner);
                    reported.next.push(path);
                }
                ActionRunEvent::Progress(script) => {
                    sink(batch.progress(steps, script_fraction(&script), &heading));
                }
                ActionRunEvent::LogTail(tail) => {
                    sink(ActionRunEvent::LogTail(format!("{earlier}{tail}")));
                }
                ended => sink(ended),
            });
            watched
        };
        let ended = run_once(
            action,
            invocation,
            self.runtime_root,
            &watcher,
            self.cancellation,
        );
        let reported =
            std::mem::take(&mut *reported.lock().unwrap_or_else(PoisonError::into_inner));
        if let Err(stop) = self.outcome(batch.step, ended) {
            self.created.extend(reported.made);
            return Err(stop);
        }
        Ok(reported)
    }

    fn outcome(&mut self, index: usize, ended: io::Result<ActionRunEvent>) -> Result<(), Stop> {
        let detail = match ended {
            Ok(ActionRunEvent::Exited { code, signal, log }) => {
                self.log.push(&log);
                if !log.is_empty() && !log.ends_with('\n') {
                    self.log.push("\n");
                }
                if self.cancellation.is_cancelled() {
                    return Err(Stop::Cancelled);
                }
                if code == Some(0) && signal.is_none() {
                    return Ok(());
                }
                None
            }
            Ok(_) => None,
            Err(error) => Some(error.to_string()),
        };
        if self.cancellation.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        if let Some(detail) = detail {
            self.log.push(&format!("{detail}\n"));
        }
        Err(Stop::Failed(
            rust_i18n::t!(
                "Step %{number}, “%{name}”, failed, so the macro stopped there",
                number = index + 1,
                name = self.actions[index].name()
            )
            .into_owned(),
        ))
    }
}

/// Where in a macro one process runs.
#[derive(Clone, Copy)]
struct Batch {
    step: usize,
    number: usize,
    total: usize,
}

impl Batch {
    fn progress(self, steps: usize, within: f64, heading: &str) -> ActionRunEvent {
        let step = (self.number as f64 + within) / self.total.max(1) as f64;
        let done = (self.step as f64 + step) / steps.max(1) as f64;
        ActionRunEvent::Progress(ScriptProgress {
            completed: (done * PROGRESS_UNITS as f64) as usize,
            total: Some(PROGRESS_UNITS),
            message: Some(heading.to_owned()),
        })
    }
}

fn script_fraction(script: &ScriptProgress) -> f64 {
    match script.total {
        Some(total) if total > 0 => (script.completed as f64 / total as f64).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

/// A step only ever gets files its own rules accept, as from the menu.
fn check_inputs(index: usize, action: &ActionHandle, files: &[PathBuf]) -> Result<(), Stop> {
    let inputs: Vec<_> = files.iter().filter_map(|path| input(path)).collect();
    if inputs.len() == files.len() && action.definition.when.matches(&inputs) {
        return Ok(());
    }
    Err(Stop::Failed(
        rust_i18n::t!(
            "Step %{number}, “%{name}”, does not work with the files it was given, so the macro stopped there",
            number = index + 1,
            name = action.name()
        )
        .into_owned(),
    ))
}

fn input(path: &Path) -> Option<ActionInput> {
    let name = path.file_name()?;
    if fs::metadata(path).ok()?.is_dir() {
        return Some(ActionInput::folder(name));
    }
    let (guessed, _) = gio::content_type_guess(Some(Path::new(name)), None::<&[u8]>);
    Some(ActionInput {
        kind: InputKind::File,
        name: name.to_owned(),
        content_type: (!guessed.is_empty()).then(|| guessed.into()),
    })
}
