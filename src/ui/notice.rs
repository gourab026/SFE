// SPDX-License-Identifier: MIT
use gtk::{glib, prelude::*};
use std::time::Duration;

const NOTICE_CLASS: &str = "overlay-notice";
const OFFER_TIME: Duration = Duration::from_secs(20);

/// Shows a brief non-interactive notice in the window's progress dock, or in
/// `overlay` when it is not in a window, replacing any notice still visible.
pub(super) fn show_notice(
    overlay: &gtk::Overlay,
    heading: Option<&str>,
    text: &str,
    duration: Duration,
) {
    show(overlay, true, true, heading, text, duration);
}

pub(super) fn add_notice(
    overlay: &gtk::Overlay,
    heading: Option<&str>,
    text: &str,
    duration: Duration,
) {
    show(overlay, true, false, heading, text, duration);
}

/// A notice without the success check, for reporting a value as it changes.
pub(super) fn show_status(overlay: &gtk::Overlay, text: &str, duration: Duration) {
    show(overlay, false, true, None, text, duration);
}

/// A notice with one button, which goes away by itself when it is ignored.
pub(super) fn show_offer(
    overlay: &gtk::Overlay,
    text: &str,
    action: &str,
    accept: impl Fn() + 'static,
) {
    let overlay = &super::modal::window_overlay(overlay).unwrap_or_else(|| overlay.clone());
    let (dock, list) = super::progress_dock::dock(overlay);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.add_css_class("overlay-offer");
    let label = notice_label(text);
    label.set_hexpand(true);
    let button = gtk::Button::with_label(action);
    button.add_css_class("action-dialog-cancel");
    button.set_valign(gtk::Align::Center);
    row.append(&label);
    row.append(&button);
    list.append(&row);
    let weak = row.downgrade();
    button.connect_clicked(move |_| {
        if let Some(row) = weak.upgrade() {
            row.set_visible(false);
        }
        accept();
    });
    remove_after(OFFER_TIME, (overlay, &dock, &list, &row));
}

type Answer<'a> = (&'a str, Box<dyn Fn()>);

pub(super) struct Answers<'a> {
    pub(super) first: Answer<'a>,
    pub(super) main: Answer<'a>,
    /// For the button that closes the question.
    pub(super) later: Box<dyn Fn()>,
}

/// A question that stays until it is answered or closed.
pub(super) fn show_question(overlay: &gtk::Overlay, text: &str, answers: Answers<'_>) {
    let overlay = &super::modal::window_overlay(overlay).unwrap_or_else(|| overlay.clone());
    let (_, list) = super::progress_dock::dock(overlay);
    let row = gtk::Box::new(gtk::Orientation::Vertical, 12);
    row.add_css_class("overlay-offer");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let label = notice_label(text);
    label.set_hexpand(true);
    top.append(&label);
    let close = gtk::Button::builder()
        .child(&crate::assets::primary_icon(crate::assets::icons::X, 14))
        .has_frame(false)
        .build();
    close.add_css_class("shelf-remove");
    super::accessibility::set_tooltip_and_label(&close, &crate::i18n::tr("Not now"));
    close.set_valign(gtk::Align::Start);
    top.append(&close);
    row.append(&top);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let first = gtk::Button::with_label(answers.first.0);
    first.add_css_class("action-dialog-cancel");
    let main = gtk::Button::with_label(answers.main.0);
    main.add_css_class("action-dialog-confirm");
    buttons.append(&first);
    buttons.append(&main);
    row.append(&buttons);
    list.append(&row);
    let answer = |button: &gtk::Button, answer: Box<dyn Fn()>| {
        let (row, overlay) = (row.downgrade(), overlay.downgrade());
        button.connect_clicked(move |_| {
            if let (Some(row), Some(overlay)) = (row.upgrade(), overlay.upgrade()) {
                close_question(&overlay, &row);
                answer();
            }
        });
    };
    answer(&first, answers.first.1);
    answer(&main, answers.main.1);
    answer(&close, answers.later);
}

fn close_question(overlay: &gtk::Overlay, row: &gtk::Box) {
    let (dock, list) = super::progress_dock::dock(overlay);
    if row.parent().as_ref() == Some(list.upcast_ref()) {
        list.remove(row);
    }
    if list.first_child().is_none() && dock.parent().is_some() {
        overlay.remove_overlay(&dock);
    }
}

fn notice_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(60);
    label.set_lines(3);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label
}

fn show(
    overlay: &gtk::Overlay,
    check: bool,
    replace: bool,
    heading: Option<&str>,
    text: &str,
    duration: Duration,
) {
    let overlay = &super::modal::window_overlay(overlay).unwrap_or_else(|| overlay.clone());
    let (dock, list) = super::progress_dock::dock(overlay);
    if replace {
        let mut child = list.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            if widget.has_css_class(NOTICE_CLASS) {
                list.remove(&widget);
            }
        }
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.add_css_class(NOTICE_CLASS);
    row.set_can_target(false);
    if check {
        let icon = crate::assets::primary_icon(crate::assets::icons::CHECK, 16);
        icon.set_valign(gtk::Align::Start);
        icon.set_can_target(false);
        row.append(&icon);
    } else {
        row.add_css_class("status");
    }
    let column = gtk::Box::new(gtk::Orientation::Vertical, 2);
    if let Some(heading) = heading {
        let heading = gtk::Label::new(Some(heading));
        heading.add_css_class("overlay-notice-heading");
        heading.set_xalign(0.0);
        column.append(&heading);
    }
    let label = notice_label(text);
    column.append(&label);
    column.set_can_target(false);
    row.append(&column);
    list.append(&row);
    remove_after(duration, (overlay, &dock, &list, &row));
}

fn remove_after(
    duration: Duration,
    (overlay, dock, list, row): (&gtk::Overlay, &gtk::ScrolledWindow, &gtk::Box, &gtk::Box),
) {
    let weak_overlay = overlay.downgrade();
    let (weak_dock, weak_list, weak_row) = (dock.downgrade(), list.downgrade(), row.downgrade());
    glib::timeout_add_local_once(duration, move || {
        let (Some(overlay), Some(dock), Some(list), Some(row)) = (
            weak_overlay.upgrade(),
            weak_dock.upgrade(),
            weak_list.upgrade(),
            weak_row.upgrade(),
        ) else {
            return;
        };
        if row.parent().as_ref() == Some(list.upcast_ref()) {
            list.remove(&row);
        }
        if list.first_child().is_none() && dock.parent().is_some() {
            overlay.remove_overlay(&dock);
        }
    });
}
