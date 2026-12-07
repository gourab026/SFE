// SPDX-License-Identifier: MIT

//! The comparison's body: a summary and, for text, the unified diff.

use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gtk::{gio, glib, prelude::*};
use sourceview5::prelude::*;

use crate::services::compare::{self, Comparison};

/// One side of the comparison: the file and the name its diff header shows.
pub(super) struct Side {
    pub(super) path: PathBuf,
    pub(super) name: String,
}

pub(super) struct CompareView {
    pub(super) widget: gtk::Box,
    summary: gtk::Label,
    scroll: gtk::ScrolledWindow,
    buffer: sourceview5::Buffer,
    cancel: Arc<AtomicBool>,
}

impl CompareView {
    pub(super) fn new() -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("compare-body");
        let summary = gtk::Label::new(Some(&crate::i18n::tr("Comparing…")));
        summary.add_css_class("compare-summary");
        summary.set_xalign(0.0);
        summary.set_wrap(true);
        summary.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        let buffer = crate::ui::theme::new_source_buffer();
        buffer.set_language(
            crate::ui::theme::source_languages()
                .language("diff")
                .as_ref(),
        );
        buffer.set_highlight_matching_brackets(false);
        let view = sourceview5::View::builder()
            .buffer(&buffer)
            .monospace(true)
            .editable(false)
            .cursor_visible(false)
            .left_margin(12)
            .right_margin(12)
            .top_margin(10)
            .bottom_margin(10)
            .wrap_mode(gtk::WrapMode::None)
            .build();
        view.add_css_class("preview-text");
        crate::ui::accessibility::set_label(&view, &crate::i18n::tr("Differences"));
        let scroll = gtk::ScrolledWindow::builder()
            .child(&view)
            .min_content_height(420)
            .vexpand(true)
            .visible(false)
            .build();
        scroll.add_css_class("compare-diff");
        widget.append(&summary);
        widget.append(&scroll);
        Rc::new(Self {
            widget,
            summary,
            scroll,
            buffer,
            cancel: Arc::default(),
        })
    }

    pub(super) fn start(self: &Rc<Self>, left: Side, right: Side) {
        let cancel = self.cancel.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                compare::compare(
                    (&left.path, &left.name),
                    (&right.path, &right.name),
                    &cancel,
                )
            })
            .await
            .unwrap_or_else(|_| Err(std::io::Error::other("comparison stopped")));
            if let Some(view) = weak.upgrade() {
                match result {
                    Ok(Some(comparison)) => view.show(comparison),
                    Ok(None) => {}
                    Err(error) => view.summary.set_text(&rust_i18n::t!(
                        "Could not compare the files: %{error}",
                        error = error.to_string()
                    )),
                }
            }
        });
    }

    pub(super) fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn show(&self, comparison: Comparison) {
        let summary = match comparison {
            Comparison::Identical => crate::i18n::tr("The files are identical."),
            Comparison::Binary => crate::i18n::tr(
                "The files differ. One of them is not text, so there are no lines to compare.",
            ),
            Comparison::TooLarge => crate::i18n::tr(
                "The files differ. One of them is larger than 2 MB, so their lines are not compared.",
            ),
            Comparison::Text {
                patch,
                added,
                removed,
                truncated,
            } => {
                self.buffer.set_text(&patch);
                self.scroll.set_visible(true);
                text_summary(added, removed, truncated)
            }
        };
        self.summary.set_text(&summary);
    }
}

fn text_summary(added: usize, removed: usize, truncated: bool) -> String {
    let mut text = rust_i18n::t!(
        "%{added}, %{removed}.",
        added = strata_core::i18n::count("lines_added", added),
        removed = strata_core::i18n::count("lines_removed", removed)
    )
    .into_owned();
    if truncated {
        text.push(' ');
        text.push_str(&crate::i18n::tr(
            "Only the first 20,000 lines of the comparison are shown.",
        ));
    }
    text
}

#[cfg(test)]
mod tests;
