// SPDX-License-Identifier: MIT

//! The dialog's body: what happened, and the recognized text, editable before copying.

use std::{path::PathBuf, rc::Rc};

use gtk::{gio, glib, prelude::*};

use crate::services::text_recognition::{self, RecognitionError};

pub(super) struct RecognitionView {
    pub(super) widget: gtk::Box,
    summary: gtk::Label,
    scroll: gtk::ScrolledWindow,
    buffer: gtk::TextBuffer,
}

impl RecognitionView {
    pub(super) fn new() -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("recognition-body");
        let summary = gtk::Label::new(Some(&crate::i18n::tr("Recognizing text…")));
        summary.set_xalign(0.0);
        summary.set_wrap(true);
        summary.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        let buffer = gtk::TextBuffer::new(None);
        let view = gtk::TextView::builder()
            .buffer(&buffer)
            .wrap_mode(gtk::WrapMode::WordChar)
            .left_margin(12)
            .right_margin(12)
            .top_margin(10)
            .bottom_margin(10)
            .build();
        view.add_css_class("preview-text");
        crate::ui::accessibility::set_label(&view, &crate::i18n::tr("Recognized text"));
        let scroll = gtk::ScrolledWindow::builder()
            .child(&view)
            .min_content_height(320)
            .vexpand(true)
            .visible(false)
            .build();
        scroll.add_css_class("recognition-text");
        widget.append(&summary);
        widget.append(&scroll);
        Rc::new(Self {
            widget,
            summary,
            scroll,
            buffer,
        })
    }

    pub(super) fn text(&self) -> String {
        self.buffer
            .text(&self.buffer.start_iter(), &self.buffer.end_iter(), false)
            .to_string()
    }

    /// Recognizes the picture off the main thread; `found` says whether there is text.
    pub(super) fn start(
        self: &Rc<Self>,
        models: PathBuf,
        picture: PathBuf,
        found: impl Fn(bool) + 'static,
    ) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result =
                gio::spawn_blocking(move || text_recognition::recognize(&models, &picture))
                    .await
                    .unwrap_or_else(|_| {
                        Err(RecognitionError::Failed("recognition stopped".into()))
                    });
            if let Some(view) = weak.upgrade() {
                found(view.show(result));
            }
        });
    }

    fn show(&self, result: Result<String, RecognitionError>) -> bool {
        let summary = match &result {
            Ok(text) if text.is_empty() => crate::i18n::tr("No text was found in this picture."),
            Ok(_) => crate::i18n::tr(
                "Check the text before you rely on it: recognition can misread characters. You can correct it here before copying.",
            ),
            Err(RecognitionError::NotInstalled) => crate::i18n::tr(
                "The text recognition models are not downloaded. Download them in Settings → General → Optional features.",
            ),
            Err(RecognitionError::Unreadable(error)) => rust_i18n::t!(
                "Could not read the picture: %{error}",
                error = error.as_str()
            )
            .into_owned(),
            Err(RecognitionError::Failed(error)) => rust_i18n::t!(
                "Could not recognize the text: %{error}",
                error = error.as_str()
            )
            .into_owned(),
        };
        self.summary.set_text(&summary);
        let text = result.ok().filter(|text| !text.is_empty());
        if let Some(text) = &text {
            self.buffer.set_text(text);
        }
        self.scroll.set_visible(text.is_some());
        text.is_some()
    }
}

#[cfg(test)]
mod tests;
