// SPDX-License-Identifier: MIT

//! What the scan service does, and the two steps that connect it.

use std::{cell::RefCell, rc::Rc};

use gtk::{glib, prelude::*};

use super::{
    Watch, account, connect_changed, era, is_connected, key_trouble,
    trouble::{SITE, Trouble},
    widgets,
};
use crate::{
    assets::{self, icons},
    i18n::{self, tr},
    model::{Location, ScanPage},
    services::sentrint::Severity,
    ui::{
        accessibility,
        browser::{BrowserView, WeakBrowserView},
        controls::{form_error_label, form_password_entry},
        settings::WrapRow,
    },
};

const LOGO_SIZE: i32 = 44;
const KEYS: &str = "/dashboard/developer/api#keys";
/// How many characters a line of text holds before it wraps.
const LINE: i32 = 54;

struct Page {
    view: WeakBrowserView,
    project: Option<String>,
    location: Location,
    steps: gtk::Box,
    connected: gtk::Label,
    create: gtk::Button,
    key: gtk::PasswordEntry,
    connect: gtk::Button,
    error: gtk::Label,
    watch: RefCell<Option<Watch>>,
}

pub(super) fn build(view: &BrowserView, project: Option<&str>) -> gtk::Widget {
    let (scroll, content) = widgets::page(&tr("Connect Sentrint"));
    let columns = WrapRow::new(32);
    let main = gtk::Box::new(gtk::Orientation::Vertical, 16);
    append_introduction(&main);
    let page = Page::new(view, project, &main);
    columns.append(&main);
    columns.append(&example());
    content.append(&columns);
    // The widget keeps its page; everything inside refers back weakly.
    scroll.connect_map(move |_| page.sync());
    scroll.upcast()
}

impl Page {
    fn new(view: &BrowserView, project: Option<&str>, main: &gtk::Box) -> Rc<Self> {
        let connected = widgets::text("", "security-title");
        let steps = gtk::Box::new(gtk::Orientation::Vertical, 16);
        let create = widgets::button("Create a key");
        let key = form_password_entry();
        let connect = widgets::button("Connect");
        let error = form_error_label();
        append_steps(&steps, (&create, &key, &connect, &error));
        main.append(&connected);
        main.append(&steps);
        let page = Rc::new(Self {
            view: view.downgrade(),
            project: project.map(str::to_owned),
            location: Location::for_scan_page(ScanPage::Connect(project))
                .unwrap_or_else(Location::overview),
            steps,
            connected,
            create,
            key,
            connect,
            error,
            watch: RefCell::default(),
        });
        page.follow_input();
        let weak = Rc::downgrade(&page);
        page.watch.replace(Some(connect_changed(move || {
            if let Some(page) = weak.upgrade() {
                page.sync();
            }
        })));
        page
    }

    fn follow_input(self: &Rc<Self>) {
        self.create.connect_clicked(|button| {
            widgets::open_website(button, &format!("{SITE}{KEYS}"));
        });
        let weak = Rc::downgrade(self);
        self.key.connect_changed(move |_| {
            if let Some(page) = weak.upgrade() {
                page.error.set_visible(false);
                page.show_next_step();
            }
        });
        let connect = self.connect.downgrade();
        self.key.connect_activate(move |_| {
            if let Some(connect) = connect.upgrade().filter(WidgetExt::is_sensitive) {
                connect.emit_clicked();
            }
        });
        let weak = Rc::downgrade(self);
        self.connect.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                page.submit();
            }
        });
    }

    fn sync(&self) {
        widgets::leave_when_off(&self.view, &self.location);
        let works = is_connected() && key_trouble().is_none();
        self.steps.set_visible(!works);
        self.connected.set_visible(works);
        if works {
            self.connected.set_text(&widgets::account_status());
        }
        self.show_next_step();
    }

    /// Only the button for the step at hand stands out.
    fn show_next_step(&self) {
        let pasted = !self.key.text().trim().is_empty();
        self.connect.set_sensitive(pasted && era().is_some());
        let (next, other) = if pasted {
            (&self.connect, &self.create)
        } else {
            (&self.create, &self.connect)
        };
        next.add_css_class("primary");
        other.remove_css_class("primary");
    }

    fn submit(self: &Rc<Self>) {
        self.connect.set_sensitive(false);
        self.key.set_sensitive(false);
        self.error.set_visible(false);
        let text = self.key.text();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let answer = account::connect(text.trim()).await;
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.key.set_sensitive(true);
            match answer {
                Ok(()) => page.finish(),
                Err(trouble) => page.fail(trouble),
            }
        });
    }

    fn finish(&self) {
        self.key.set_text("");
        if let (Some(view), Some(project)) = (self.view.upgrade(), &self.project)
            && view.browser().active_location().as_ref() == Some(&self.location)
            && let Some(location) = Location::project(project)
        {
            view.navigate_location(location);
        }
    }

    fn fail(&self, trouble: Trouble) {
        self.show_next_step();
        self.key.grab_focus();
        if trouble == Trouble::Outdated {
            return;
        }
        let (title, detail) = if trouble == Trouble::KeyStopped {
            (
                "Sentrint does not accept this key",
                "It expired or was removed.",
            )
        } else {
            let explanation = trouble.explanation();
            (explanation.title, explanation.detail)
        };
        self.error.set_text(&rust_i18n::t!(
            "%{title}. %{detail}",
            title = tr(title),
            detail = tr(detail)
        ));
        self.error.set_visible(true);
    }
}

fn append_introduction(main: &gtk::Box) {
    let logo = assets::blank_icon(LOGO_SIZE);
    logo.set_icon_name(Some(icons::SENTRINT));
    logo.set_halign(gtk::Align::Start);
    main.append(&logo);
    main.append(&line(
        "Find security problems in your projects",
        "security-headline",
    ));
    main.append(&line(
        "Sentrint checks a project on GitHub. SFE shows you what to fix.",
        "security-body",
    ));
    for (name, explanation) in [
        (
            "What it finds",
            "Leaked passwords and keys, unsafe code, and packages with known flaws.",
        ),
        (
            "What it reads",
            "Only the GitHub repository you scan, with its history. A private one needs read-only access on GitHub first. Changes you have not pushed stay on this computer.",
        ),
        (
            "What it keeps",
            "Your results. For 30 days, also up to ten lines of code either side of critical and high problems. The rest of your code is deleted after the scan.",
        ),
        (
            "What it costs",
            "One scan a month is free, with no card. Your GitHub account must be at least 30 days old.",
        ),
    ] {
        let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
        row.append(&line(name, "security-term"));
        row.append(&line(explanation, "security-detail"));
        main.append(&row);
    }
    let links = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    links.append(&widgets::website_link("Privacy", "/privacy"));
    links.append(&widgets::website_link("Plans", "/pricing"));
    main.append(&links);
}

fn line(message: &str, class: &str) -> gtk::Label {
    let label = widgets::text(&tr(message), class);
    label.set_max_width_chars(LINE);
    label
}

type StepControls<'a> = (
    &'a gtk::Button,
    &'a gtk::PasswordEntry,
    &'a gtk::Button,
    &'a gtk::Label,
);

fn append_steps(steps: &gtk::Box, (create, key, connect, error): StepControls<'_>) {
    let first = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    words.set_hexpand(true);
    words.append(&line("1. Create a key", "security-term"));
    words.append(&line(
        "Opens sentrint.com in your browser",
        "security-detail",
    ));
    first.append(&words);
    first.append(create);
    steps.append(&first);

    let second = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let label = line("2. Paste it here", "security-term");
    second.append(&label);
    let field = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    key.set_hexpand(true);
    accessibility::set_labelled_by(key, &[label.upcast_ref()]);
    field.append(key);
    field.append(connect);
    second.append(&field);
    error.set_wrap(true);
    error.set_max_width_chars(LINE);
    second.append(error);
    second.append(&line(
        "Kept in your system keyring. Disconnect at any time.",
        "security-detail",
    ));
    steps.append(&second);
}

/// A made-up result, so the user sees what a scan brings.
fn example() -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
    card.add_css_class("security-card");
    card.set_valign(gtk::Align::Start);
    card.append(&line("Example result", "security-term"));
    let grade = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    grade.append(&widgets::text("C", "security-grade"));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    words.set_valign(gtk::Align::Center);
    words.append(&line("Moderate risk", "security-title"));
    words.append(&widgets::text(
        &i18n::count("security_problems_found", 12),
        "security-detail",
    ));
    grade.append(&words);
    card.append(&grade);
    let bars = [
        (Severity::Critical, 1),
        (Severity::High, 3),
        (Severity::Medium, 5),
        (Severity::Low, 3),
    ];
    for (severity, count) in bars {
        card.append(&widgets::severity_bar(severity, count, 5));
    }
    let problem = gtk::Box::new(gtk::Orientation::Vertical, 2);
    problem.append(&line("Secret key written in the code", "security-term"));
    problem.append(&widgets::text(
        &widgets::place("settings.py", Some(18)),
        "security-detail",
    ));
    card.append(&problem);
    let fix = line(
        "Make a new key, load it from the environment, and stop using the old one.",
        "security-detail",
    );
    fix.set_max_width_chars(34);
    card.append(&fix);
    card
}

#[cfg(test)]
mod tests;
