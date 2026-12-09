// SPDX-License-Identifier: MIT

//! The Send to phone dialog body: the QR code and link, what is being sent,
//! how long the link lasts, and the warning that the transfer is unencrypted.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use gtk::{gio, glib, prelude::*};

use crate::{
    i18n::tr,
    services::lan_share::{EndReason, Event, Share, ShareError},
};

const QR_SIZE: i32 = 232;
const POLL: Duration = Duration::from_millis(250);

pub(super) struct SendToPhoneView {
    pub(super) widget: gtk::Box,
    code: gtk::DrawingArea,
    link: gtk::Box,
    files: gtk::Label,
    pub(super) status: gtk::Label,
    share: RefCell<Option<Share>>,
    last_sent: RefCell<Option<String>>,
    /// Set once the dialog is gone, so a share that finishes starting
    /// afterwards is ended at once instead of running unseen.
    closed: Cell<bool>,
    /// Tells a folder still being packed to give up.
    cancel: Arc<AtomicBool>,
}

impl SendToPhoneView {
    pub(super) fn new() -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 12);
        widget.add_css_class("send-to-phone");
        let code = gtk::DrawingArea::builder()
            .content_width(QR_SIZE)
            .content_height(QR_SIZE)
            .halign(gtk::Align::Center)
            .visible(false)
            .build();
        code.add_css_class("send-to-phone-code");
        crate::ui::accessibility::set_label(&code, &tr("QR code with the link"));
        let link = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let files = wrapping_label("send-to-phone-files");
        let status = wrapping_label("send-to-phone-status");
        status.set_text(&tr("Starting…"));
        let warning = wrapping_label("send-to-phone-warning");
        warning.set_text(&tr(
            "Anyone on this network who has the link can download these files until sharing stops. The transfer is not encrypted. If your phone cannot open the link, a firewall on this computer may be blocking it.",
        ));
        for child in [
            code.upcast_ref::<gtk::Widget>(),
            link.upcast_ref(),
            files.upcast_ref(),
        ] {
            widget.append(child);
        }
        widget.append(&status);
        widget.append(&warning);
        Rc::new(Self {
            widget,
            code,
            link,
            files,
            status,
            share: RefCell::new(None),
            last_sent: RefCell::new(None),
            closed: Cell::new(false),
            cancel: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Stops sharing when the dialog leaves its window, however it goes.
    pub(super) fn stop_when_removed(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.widget.connect_unrealize(move |_| {
            if let Some(view) = weak.upgrade() {
                view.stop();
            }
        });
    }

    /// Opens the share off the interface thread, then shows its code and link.
    pub(super) fn start(self: &Rc<Self>, paths: Vec<PathBuf>) {
        let weak = Rc::downgrade(self);
        let cancel = self.cancel.clone();
        glib::spawn_future_local(async move {
            let started = gio::spawn_blocking(move || Share::start(&paths, &cancel))
                .await
                .unwrap_or_else(|_| Err(ShareError::Network(String::new())));
            let Some(view) = weak.upgrade() else {
                return;
            };
            match started {
                Ok(share) if view.closed.get() => drop(share),
                _ if view.closed.get() => {}
                Ok(share) => view.show(share),
                Err(error) => view.status.set_text(&error_text(&error)),
            }
        });
    }

    pub(super) fn show(self: &Rc<Self>, share: Share) {
        if self.closed.get() {
            return;
        }
        if let Some(code) = qr_code(share.url()) {
            draw_code(&self.code, code);
            self.code.set_visible(true);
        }
        self.link.append(&crate::ui::controls::copyable_text(
            share.url(),
            "Copy link",
            "Link copied",
        ));
        self.files.set_text(&rust_i18n::t!(
            "Sending: %{names}",
            names = share.file_names().join(", ")
        ));
        self.share.replace(Some(share));
        self.tick();
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(POLL, move || match weak.upgrade() {
            Some(view) if view.tick() => glib::ControlFlow::Continue,
            _ => glib::ControlFlow::Break,
        });
    }

    /// Takes in what happened since the last look; false once the share ended.
    fn tick(&self) -> bool {
        let (events, expires) = {
            let share = self.share.borrow();
            let Some(share) = share.as_ref() else {
                return false;
            };
            (
                std::iter::from_fn(|| share.next_event()).collect::<Vec<_>>(),
                share.expires(),
            )
        };
        for event in events {
            match event {
                Event::Sent(name) => {
                    self.last_sent.replace(Some(name));
                }
                Event::Ended(reason) => {
                    self.ended(reason);
                    return false;
                }
            }
        }
        let left = remaining(expires.saturating_duration_since(Instant::now()));
        let text = match self.last_sent.borrow().as_deref() {
            Some(name) => {
                rust_i18n::t!("Sent %{name} · stops in %{time}", name = name, time = left)
            }
            None => rust_i18n::t!("Waiting for your phone · stops in %{time}", time = left),
        };
        self.status.set_text(&text);
        true
    }

    fn ended(&self, reason: EndReason) {
        self.code.set_visible(false);
        self.link.set_visible(false);
        self.status.set_text(&tr(match reason {
            EndReason::Stopped => "Sharing stopped.",
            EndReason::Expired => "The link expired. Send the files again to share them.",
        }));
    }

    /// Ends the share at once; its link stops working.
    pub(super) fn stop(&self) {
        self.closed.set(true);
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(mut share) = self.share.take() {
            share.stop();
        }
    }
}

pub(super) fn error_text(error: &ShareError) -> String {
    match error {
        ShareError::NoNetwork => {
            tr("Connect to Wi-Fi or a wired network first. Your phone must be on the same network.")
        }
        ShareError::NothingToSend => tr("Choose files or folders to send."),
        ShareError::FolderTooLarge => tr(
            "This folder is too big to send as one zip: over 3 GB or 10,000 items. Send a smaller folder, or some of its files.",
        ),
        ShareError::NoSpace => tr("There is not enough free space to pack the folder."),
        ShareError::Cancelled => tr("Sharing stopped."),
        ShareError::Folder(reason) => {
            rust_i18n::t!("The folder could not be packed: %{reason}", reason = reason).into_owned()
        }
        ShareError::Network(reason) => {
            rust_i18n::t!("Sharing could not start: %{reason}", reason = reason).into_owned()
        }
    }
}

fn remaining(left: Duration) -> String {
    let seconds = left.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn qr_code(url: &str) -> Option<qrcodegen::QrCode> {
    qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium).ok()
}

/// Drawn in fixed black on white, not theme colours: phone cameras need dark
/// modules on a light background, with a four-module quiet zone around them.
fn draw_code(area: &gtk::DrawingArea, code: qrcodegen::QrCode) {
    area.set_draw_func(move |_, cairo, width, height| {
        let side = f64::from(width.min(height));
        let modules = code.size() + 8;
        let unit = (side / f64::from(modules)).floor().max(1.0);
        let origin_x = (f64::from(width) - unit * f64::from(modules)) / 2.0;
        let origin_y = (f64::from(height) - unit * f64::from(modules)) / 2.0;
        cairo.set_source_rgb(1.0, 1.0, 1.0);
        cairo.rectangle(
            origin_x,
            origin_y,
            unit * f64::from(modules),
            unit * f64::from(modules),
        );
        let _ = cairo.fill();
        cairo.set_source_rgb(0.0, 0.0, 0.0);
        for y in 0..code.size() {
            for x in 0..code.size() {
                if code.get_module(x, y) {
                    cairo.rectangle(
                        origin_x + unit * f64::from(x + 4),
                        origin_y + unit * f64::from(y + 4),
                        unit,
                        unit,
                    );
                }
            }
        }
        let _ = cairo.fill();
    });
}

fn wrapping_label(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class(class);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_xalign(0.0);
    label
}

#[cfg(test)]
mod tests;
