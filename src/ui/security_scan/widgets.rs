// SPDX-License-Identifier: MIT

//! Small parts that several of the scan surfaces share.

use gtk::{gio, glib, prelude::*};

use super::{is_enabled, trouble::SITE};
use crate::{
    assets,
    i18n::{self, tr},
    model::{Location, ScanPage},
    services::sentrint::Severity,
    ui::{
        accessibility,
        browser::{BrowserView, WeakBrowserView},
    },
};

/// The width of a meter in columns.
const METER_PARTS: u32 = 100;

/// A line of text that wraps. The text is shown as it is, never as markup.
pub(super) fn text(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

pub(super) fn button(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&tr(label));
    button.add_css_class("settings-action-button");
    button.set_valign(gtk::Align::Center);
    button
}

pub(super) fn link(label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(tr(label))
        .has_frame(false)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("security-link");
    button
}

/// Takes its colour from the style sheet, by `class`.
pub(super) fn status_icon(name: &str, size: i32, class: &str) -> gtk::Image {
    let icon = assets::blank_icon(size);
    show_status(&icon, name, class);
    icon.set_valign(gtk::Align::Center);
    icon
}

pub(super) fn show_status(icon: &gtk::Image, name: &str, class: &str) {
    icon.set_icon_name(Some(name));
    icon.set_css_classes(&["security-mark", class]);
}

pub(super) fn clear(content: &gtk::Box) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
}

pub(super) fn severity_name(severity: Severity) -> String {
    tr(match severity {
        Severity::Critical => "Critical",
        Severity::High => "High",
        Severity::Medium => "Medium",
        Severity::Low => "Low",
        Severity::Unknown => "Unknown",
    })
}

pub(super) fn severity_class(severity: Severity) -> &'static str {
    match severity {
        Severity::Critical => "scan-critical",
        Severity::High => "scan-high",
        Severity::Medium => "scan-medium",
        Severity::Low | Severity::Unknown => "scan-low",
    }
}

pub(super) fn problems(count: u32) -> String {
    i18n::count_u64("security_problems", count.into())
}

/// A bar split by `parts`, each with its colour class. The text beside it says the same.
pub(super) fn meter(parts: &[(&str, u32)]) -> gtk::Grid {
    let bar = gtk::Grid::builder()
        .column_homogeneous(true)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    bar.add_css_class("security-meter");
    let total: u32 = parts.iter().map(|(_, amount)| amount).sum();
    let mut column = 0;
    for (class, amount) in parts.iter().filter(|(_, amount)| *amount > 0) {
        // Even the smallest part stays visible.
        let width = (amount * METER_PARTS / total.max(1)).max(2) as i32;
        let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        part.add_css_class("security-meter-part");
        part.add_css_class(class);
        bar.attach(&part, column, 0, width, 1);
        column += width;
    }
    bar
}

pub(super) fn open_website(anchor: &impl IsA<gtk::Widget>, address: &str) {
    let context = crate::ui::launch_context::for_display(&anchor.display());
    if let Err(error) = gio::AppInfo::launch_default_for_uri(address, Some(&context)) {
        crate::ui::modal::show_error_dialog(anchor, &tr("Can’t open the browser"), error.message());
    }
}

pub(super) fn website_link(label: &str, path: &'static str) -> gtk::Button {
    let link = link(label);
    link.connect_clicked(move |link| open_website(link, &format!("{SITE}{path}")));
    link
}

/// What the account has left, or that its key needs attention.
pub(super) fn account_status() -> String {
    if let Some(trouble) = super::key_trouble() {
        return tr(trouble.explanation().title);
    }
    super::scans_left().map_or_else(
        || tr("Not connected"),
        |left| i18n::count_u64("security_connected", left.into()),
    )
}

pub(super) fn go_to(view: &BrowserView, page: ScanPage<'_>) {
    if let Some(location) = Location::for_scan_page(page) {
        view.navigate_location(location);
    }
}

/// The frame of a page below a project or the Overview.
pub(super) fn page(name: &str) -> (gtk::ScrolledWindow, gtk::Box) {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("overview-page");
    content.add_css_class("security-page");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&content)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .build();
    accessibility::set_label(&scroll, name);
    (scroll, content)
}

/// Goes back to where `page` was opened from if scans are off.
pub(super) fn leave_when_off(view: &WeakBrowserView, page: &Location) {
    if is_enabled() {
        return;
    }
    let (view, page) = (view.clone(), page.clone());
    // The page may still be on its way in.
    glib::idle_add_local_once(move || {
        let Some(view) = view.upgrade().filter(|_| !is_enabled()) else {
            return;
        };
        if view.browser().active_location().as_ref() == Some(&page)
            && let Some(parent) = page.parent()
        {
            view.navigate_location(parent);
        }
    });
}

/// A severity, its bar compared with `most`, and its number.
pub(super) fn severity_bar(severity: Severity, count: u32, most: u32) -> gtk::Box {
    labelled_bar(
        &severity_name(severity),
        severity_class(severity),
        (count, most),
    )
}

pub(super) fn labelled_bar(name: &str, class: &str, (count, most): (u32, u32)) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let label = gtk::Label::new(Some(name));
    label.add_css_class("security-bar-name");
    label.set_xalign(0.0);
    label.set_width_chars(10);
    label.set_max_width_chars(10);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    row.append(&label);
    row.append(&meter(&[
        (class, count),
        ("security-track", most.saturating_sub(count)),
    ]));
    let number = gtk::Label::new(Some(&count.to_string()));
    number.add_css_class("security-bar-count");
    number.set_width_chars(3);
    number.set_xalign(1.0);
    row.append(&number);
    row
}

/// A file from the service, and the line in it.
pub(super) fn place(file: &str, line: Option<u32>) -> String {
    match line {
        Some(line) => rust_i18n::t!("%{file}, line %{line}", file = file, line = line).into_owned(),
        None => file.to_owned(),
    }
}
