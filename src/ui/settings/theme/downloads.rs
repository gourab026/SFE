// SPDX-License-Identifier: MIT

//! Runs a pinned download on its own thread and reports back on the interface thread.

use std::{cell::RefCell, rc::Rc, sync::mpsc, time::Duration};

use gtk::glib;

use crate::services::pinned_download::{DownloadCancel, DownloadError};

enum Message<P> {
    Progress(P),
    Done(Result<(), DownloadError>),
}

/// The download a row has running, if any.
#[derive(Clone, Default)]
pub(super) struct Running(Rc<RefCell<Option<DownloadCancel>>>);

impl Running {
    pub(super) fn cancel(&self) {
        if let Some(cancel) = self.0.borrow().as_ref() {
            cancel.cancel();
        }
    }

    /// Starts `work` with a fresh cancel; `progress` sees only the latest report per poll.
    pub(super) fn start<P: Send + 'static>(
        &self,
        work: impl FnOnce(&DownloadCancel, &mut dyn FnMut(P)) -> Result<(), DownloadError>
        + Send
        + 'static,
        progress: impl Fn(P) + 'static,
        done: impl FnOnce(Result<(), DownloadError>) + 'static,
    ) {
        let cancel = DownloadCancel::default();
        self.0.replace(Some(cancel.clone()));
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let reports = sender.clone();
            let result = work(&cancel, &mut |report| {
                let _ = reports.send(Message::Progress(report));
            });
            let _ = sender.send(Message::Done(result));
        });
        let running = self.0.clone();
        let mut done = Some(done);
        glib::timeout_add_local(Duration::from_millis(100), move || {
            let mut latest = None;
            loop {
                match receiver.try_recv() {
                    Ok(Message::Progress(report)) => latest = Some(report),
                    Ok(Message::Done(result)) => {
                        running.take();
                        if let Some(done) = done.take() {
                            done(result);
                        }
                        return glib::ControlFlow::Break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        running.take();
                        return glib::ControlFlow::Break;
                    }
                }
            }
            if let Some(report) = latest {
                progress(report);
            }
            glib::ControlFlow::Continue
        });
    }
}

/// What to show for a finished download that did not succeed.
pub(super) fn failure_text(error: DownloadError, failed: fn(&str) -> String) -> String {
    match error {
        DownloadError::Cancelled => crate::i18n::tr("Download cancelled."),
        DownloadError::Mismatch => {
            crate::i18n::tr("The download did not match its fingerprint and was deleted.")
        }
        DownloadError::Network(detail) => failed(&detail),
        DownloadError::Io(error) => failed(&crate::services::io_error_detail(&error)),
    }
}

pub(super) fn percent_text(done: u64, total: u64) -> String {
    let percent = done.saturating_mul(100) / total.max(1);
    rust_i18n::t!("Downloading… %{percent}%", percent = percent).into_owned()
}
