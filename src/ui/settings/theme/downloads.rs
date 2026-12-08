// SPDX-License-Identifier: MIT

//! Rows of things SFE downloads on request: the background download and the row's buttons.

use std::{cell::RefCell, rc::Rc, sync::mpsc, time::Duration};

use gtk::{glib, prelude::*};

use crate::assets::icons;

use crate::services::pinned_download::{DownloadCancel, DownloadError};

enum Message<P> {
    Progress(P),
    Done(Result<(), DownloadError>),
}

/// The download a row has running, if any.
#[derive(Clone, Default)]
pub(in crate::ui::settings) struct Running(Rc<RefCell<Option<DownloadCancel>>>);

impl Running {
    pub(in crate::ui::settings) fn is_running(&self) -> bool {
        self.0.borrow().is_some()
    }

    pub(in crate::ui::settings) fn cancel(&self) {
        if let Some(cancel) = self.0.borrow().as_ref() {
            cancel.cancel();
        }
    }

    /// Starts `work` with a fresh cancel; `progress` sees only the latest report per poll.
    pub(in crate::ui::settings) fn start<P: Send + 'static>(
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
pub(in crate::ui::settings) fn failure_text(
    error: DownloadError,
    failed: fn(&str) -> String,
) -> String {
    match error {
        DownloadError::Cancelled => crate::i18n::tr("Download cancelled."),
        DownloadError::Mismatch => {
            crate::i18n::tr("The download did not match its fingerprint and was deleted.")
        }
        DownloadError::Network(detail) => failed(&detail),
        DownloadError::Io(error) => failed(&crate::services::io_error_detail(&error)),
    }
}

pub(in crate::ui::settings) fn percent_text(done: u64, total: u64) -> String {
    let percent = done.saturating_mul(100) / total.max(1);
    rust_i18n::t!("Downloading… %{percent}%", percent = percent).into_owned()
}

/// An icon-only button that removes `name`.
pub(in crate::ui::settings) fn remove_button(name: &str) -> gtk::Button {
    let remove = gtk::Button::new();
    for class in [
        "settings-action-button",
        "settings-action-icon-button",
        "danger",
    ] {
        remove.add_css_class(class);
    }
    remove.set_valign(gtk::Align::Center);
    remove.set_tooltip_text(Some(&crate::i18n::tr("Remove")));
    remove.set_child(Some(&crate::assets::danger_icon(
        icons::TRASH,
        crate::assets::CHROME_ICON_PX,
    )));
    crate::ui::accessibility::set_label(&remove, &rust_i18n::t!("Remove %{name}", name = name));
    remove
}

/// The end of a download row: a remove button in a slot that keeps its width when empty,
/// then one main button or a status, as wide as every other row's.
#[derive(Clone)]
pub(in crate::ui::settings) struct RowActions {
    pub(in crate::ui::settings) remove: gtk::Button,
    pub(in crate::ui::settings) main: gtk::Button,
    status: gtk::Label,
    remove_slot: gtk::Stack,
    main_slot: gtk::Stack,
    /// A row on its own hides the empty remove slot instead of keeping its width.
    standalone: bool,
}

impl RowActions {
    pub(in crate::ui::settings) fn new(name: &str, widths: &gtk::SizeGroup) -> Self {
        let remove = remove_button(name);
        let remove_slot = gtk::Stack::new();
        remove_slot.add_named(&remove, Some("remove"));
        remove_slot.add_named(
            &gtk::Box::new(gtk::Orientation::Horizontal, 0),
            Some("empty"),
        );

        let main = gtk::Button::new();
        main.add_css_class("settings-action-button");
        main.add_css_class("download-row-main");
        let status = gtk::Label::new(None);
        status.add_css_class("settings-control-label");
        let status_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        status_box.add_css_class("download-row-status");
        status_box.set_halign(gtk::Align::Center);
        status_box.set_valign(gtk::Align::Center);
        status_box.append(&crate::assets::primary_icon(
            icons::CHECK,
            crate::assets::STATUS_ICON_PX,
        ));
        status_box.append(&status);
        let main_slot = gtk::Stack::new();
        main_slot.add_named(&main, Some("main"));
        main_slot.add_named(&status_box, Some("status"));
        widths.add_widget(&main_slot);
        for slot in [&remove_slot, &main_slot] {
            slot.set_valign(gtk::Align::Center);
        }
        Self {
            remove,
            main,
            status,
            remove_slot,
            main_slot,
            standalone: false,
        }
    }

    /// Actions for a row with no neighbours to line up with.
    pub(in crate::ui::settings) fn standalone(name: &str) -> Self {
        Self {
            standalone: true,
            ..Self::new(name, &gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal))
        }
    }

    pub(in crate::ui::settings) fn widget(&self) -> gtk::Box {
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        actions.append(&self.remove_slot);
        actions.append(&self.main_slot);
        actions
    }

    /// A standalone row's Download is its primary button; in long lists it stays
    /// secondary so a column of filled buttons does not compete.
    pub(in crate::ui::settings) fn show_button(&self, label: &str) {
        if self.standalone && label == "Download" {
            self.main.add_css_class("primary");
        } else {
            self.main.remove_css_class("primary");
        }
        self.main.set_label(&crate::i18n::tr(label));
        self.main_slot.set_visible_child_name("main");
    }

    pub(in crate::ui::settings) fn show_status(&self, label: &str) {
        self.status.set_text(&crate::i18n::tr(label));
        self.main_slot.set_visible_child_name("status");
    }

    pub(in crate::ui::settings) fn set_removable(&self, removable: bool) {
        self.remove_slot
            .set_visible_child_name(if removable { "remove" } else { "empty" });
        if self.standalone {
            self.remove_slot.set_visible(removable);
        }
    }

    #[cfg(test)]
    pub(in crate::ui::settings) fn shown(&self) -> String {
        if self.main_slot.visible_child_name().as_deref() == Some("status") {
            self.status.text().to_string()
        } else {
            self.main.label().unwrap_or_default().to_string()
        }
    }
}
