// SPDX-License-Identifier: MIT

//! The "Security scan" section of a project's page.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use gtk::{gio, glib, prelude::*};

use super::{
    Standing, Step, Watch, connect_changed, new_scan,
    repositories::{self, Repository},
    standing,
    trouble::{Remedy, Trouble},
    watch, widgets,
};
use crate::{
    assets::icons,
    i18n::tr,
    model::ScanPage,
    services::sentrint::{Code, Problems, Refusal},
    ui::{
        accessibility,
        browser::{BrowserView, WeakBrowserView},
        latest::Latest,
        projects,
    },
    util::{DateDisplay, modified_date_for_seconds},
};

const ICON_SIZE: i32 = 20;

pub(crate) struct Panel {
    project: String,
    view: WeakBrowserView,
    frame: gtk::Box,
    card: gtk::Box,
    /// `None` until they were looked up.
    repositories: RefCell<Option<Vec<Repository>>>,
    reading: Latest,
    shown: RefCell<Option<Contents>>,
    watch: RefCell<Option<Watch>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Contents {
    state: State,
    repository: String,
    branch: Option<String>,
    last_scan: LastScan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    NotConnected,
    Ready,
    Scanning(Step),
    Found(Problems),
    Clean,
    NotPushed,
    Attention { trouble: Trouble, results: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LastScan {
    Never,
    InProgress,
    /// In seconds since 1970.
    At(i64),
}

impl Panel {
    /// `section` adds a heading and returns the box under it.
    pub(crate) fn new(
        section: impl Fn(&gtk::Box, &str) -> gtk::Box,
        body: &gtk::Box,
        view: &BrowserView,
        project: &str,
    ) -> Rc<Self> {
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.set_visible(false);
        body.append(&frame);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("security-panel");
        section(&frame, "Security scan").append(&card);
        let panel = Rc::new(Self {
            project: project.to_owned(),
            view: view.downgrade(),
            frame,
            card,
            repositories: RefCell::default(),
            reading: Latest::default(),
            shown: RefCell::default(),
            watch: RefCell::default(),
        });
        let weak = Rc::downgrade(&panel);
        panel.watch.replace(Some(connect_changed(move || {
            if let Some(panel) = weak.upgrade() {
                panel.show();
            }
        })));
        panel
    }

    /// Looks the repositories up again, unless scans are off.
    pub(crate) fn refresh(self: &Rc<Self>) {
        if standing(&self.project).is_none() {
            return self.hide();
        }
        let Some(project) = projects::find(&self.project) else {
            return;
        };
        let folders = repositories::local_folders(&project);
        let cancel = self.reading.start();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || repositories::find(&folders, &cancel)).await;
            if let (Some(panel), Ok(Some(found))) = (weak.upgrade(), found) {
                panel.repositories.replace(Some(found));
                panel.show();
            }
        });
    }

    /// Stops what still runs once the page is out of sight.
    pub(crate) fn pause(&self) {
        self.reading.cancel();
    }

    fn hide(&self) {
        self.reading.cancel();
        self.repositories.take();
        self.shown.take();
        self.frame.set_visible(false);
        widgets::clear(&self.card);
    }

    fn show(self: &Rc<Self>) {
        let Some(standing) = standing(&self.project) else {
            return self.hide();
        };
        if self.repositories.borrow().is_none() {
            // Scans were turned on while the page was open.
            if self.frame.parent().is_some_and(|page| page.is_mapped()) {
                self.refresh();
            }
            return;
        }
        let contents = contents(
            &standing,
            self.repositories.borrow().as_deref().unwrap_or(&[]),
        );
        self.frame.set_visible(contents.is_some());
        if *self.shown.borrow() == contents {
            return;
        }
        if let Some(contents) = &contents {
            self.draw(contents);
        }
        self.shown.replace(contents);
    }

    fn draw(self: &Rc<Self>, contents: &Contents) {
        let focused = self.card.focus_child().is_some();
        widgets::clear(&self.card);
        self.card.append(&self.header(contents.state));
        match contents.state {
            State::Scanning(step) => self.card.append(&steps(step)),
            State::Found(problems) => self.card.append(&severities(problems)),
            _ => {}
        }
        self.card.append(&footer(contents));
        // The button that had the focus is gone.
        if focused {
            self.card.child_focus(gtk::DirectionType::TabForward);
        }
    }

    fn header(self: &Rc<Self>, state: State) -> gtk::Box {
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        header.add_css_class("security-panel-header");
        let (icon, class) = mark(state);
        header.append(&widgets::status_icon(icon, ICON_SIZE, class));
        let words = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        let (title, detail) = wording(state);
        words.append(&widgets::text(&title, "security-title"));
        if let Some(detail) = detail {
            words.append(&widgets::text(&detail, "security-detail"));
        }
        header.append(&words);
        if matches!(state, State::Attention { results: true, .. }) {
            let link = widgets::link("Last results");
            self.on_click(&link, |panel, _| panel.show_results());
            header.append(&link);
        }
        if let Some(button) = self.action(state) {
            header.append(&button);
        }
        header
    }

    fn action(self: &Rc<Self>, state: State) -> Option<gtk::Button> {
        let button = match state {
            State::NotConnected => {
                let button = widgets::button("Learn more");
                self.on_click(&button, |panel, _| panel.show_connect());
                button
            }
            State::Ready | State::Clean => {
                let button = widgets::button(if state == State::Ready {
                    "Scan…"
                } else {
                    "New scan…"
                });
                self.on_click(&button, |panel, _| panel.show_new_scan());
                button
            }
            State::Scanning(_) => {
                let button = widgets::button("Stop waiting");
                self.on_click(&button, |panel, _| watch::stop(&panel.project));
                button
            }
            State::Found(_) => {
                let button = widgets::button("Show problems");
                button.add_css_class("primary");
                self.on_click(&button, |panel, _| panel.show_results());
                button
            }
            State::NotPushed => return None,
            State::Attention { trouble, .. } => {
                let remedy = trouble.explanation().remedy?;
                let button = widgets::button(remedy.label());
                self.on_click(&button, move |panel, button| panel.remedy(remedy, button));
                button
            }
        };
        Some(button)
    }

    fn remedy(&self, remedy: Remedy, button: &gtk::Button) {
        match remedy {
            Remedy::Connect => self.show_connect(),
            Remedy::TryAgain => watch::try_again(&self.project),
            Remedy::NewScan => self.show_new_scan(),
            Remedy::Browse { address, .. } => {
                widgets::open_website(button, address);
                watch::dismiss(&self.project);
            }
        }
    }

    fn show_new_scan(&self) {
        if let Some(view) = self.view.upgrade() {
            new_scan::show(&view, &self.project);
        }
    }

    fn show_connect(&self) {
        if let Some(view) = self.view.upgrade() {
            widgets::go_to(&view, ScanPage::Connect(Some(&self.project)));
        }
    }

    fn show_results(&self) {
        if let Some(view) = self.view.upgrade() {
            widgets::go_to(&view, ScanPage::Results(&self.project));
        }
    }

    fn on_click(
        self: &Rc<Self>,
        button: &gtk::Button,
        run: impl Fn(&Rc<Self>, &gtk::Button) + 'static,
    ) {
        let panel: Weak<Self> = Rc::downgrade(self);
        button.connect_clicked(move |button| {
            if let Some(panel) = panel.upgrade() {
                run(&panel, button);
            }
        });
    }
}

/// `None` when the project has nothing on GitHub to scan.
fn contents(standing: &Standing, repositories: &[Repository]) -> Option<Contents> {
    let of = standing
        .running
        .as_ref()
        .or(standing.last.as_ref().map(|last| &last.of));
    let current = match of {
        Some(of) => repositories
            .iter()
            .find(|repository| repository.on_github == of.repository),
        None => repositories.first(),
    };
    let (repository, branch) = match (of, current) {
        (Some(of), _) => (of.repository.to_string(), Some(of.branch.clone())),
        (None, Some(current)) => (
            current.on_github.to_string(),
            current.pushed_branch().map(str::to_owned),
        ),
        (None, None) => return None,
    };
    Some(Contents {
        state: state(standing, current),
        repository,
        branch,
        last_scan: match (standing.step, &standing.last) {
            (Some(_), _) => LastScan::InProgress,
            (None, Some(last)) => LastScan::At(last.finished),
            (None, None) => LastScan::Never,
        },
    })
}

fn state(standing: &Standing, repository: Option<&Repository>) -> State {
    if !standing.connected {
        return State::NotConnected;
    }
    // A service that is only busy does not end a scan, and it is asked again anyway.
    let trouble = standing
        .trouble
        .filter(|trouble| standing.step.is_none() || !is_short_pause(*trouble));
    if let Some(trouble) = trouble {
        return State::Attention {
            trouble,
            results: standing.last.is_some(),
        };
    }
    if let Some(step) = standing.step {
        return State::Scanning(step);
    }
    match &standing.last {
        Some(last) if last.problems.total() == 0 => State::Clean,
        Some(last) => State::Found(last.problems),
        None if repository.is_some_and(|found| found.pushed_branch().is_none()) => State::NotPushed,
        None => State::Ready,
    }
}

fn is_short_pause(trouble: Trouble) -> bool {
    matches!(
        trouble,
        Trouble::Refused(Refusal {
            code: Code::ScanSetupBusy | Code::RateLimitExceeded | Code::RateLimitUnavailable,
            ..
        })
    )
}

fn mark(state: State) -> (&'static str, &'static str) {
    match state {
        State::NotConnected => (icons::SCAN_WAITING, "scan-dim"),
        State::Ready => (icons::SCAN_WAITING, "scan-accent"),
        State::Scanning(_) => (icons::SCAN_RUNNING, "scan-accent"),
        State::Found(_) => (icons::SCAN_PROBLEM, "scan-critical"),
        State::Clean => (icons::SCAN_CLEAN, "scan-ok"),
        State::NotPushed | State::Attention { .. } => (icons::SCAN_ATTENTION, "scan-medium"),
    }
}

fn wording(state: State) -> (String, Option<String>) {
    let (title, detail) = match state {
        State::NotConnected => ("Security scan", "See what it checks before you connect."),
        State::Ready => ("Ready to scan", "Checks what you have pushed to GitHub."),
        State::Scanning(_) => ("Scanning", "You can leave this page."),
        State::Found(problems) => return (found(problems), None),
        State::Clean => ("No problems found", "Nothing was found in this commit."),
        State::NotPushed => (
            "This branch is not on GitHub yet",
            "Push it first, then scan.",
        ),
        State::Attention { trouble, .. } => {
            let explanation = trouble.explanation();
            (explanation.title, explanation.detail)
        }
    };
    (tr(title), Some(tr(detail)))
}

pub(super) fn found(problems: Problems) -> String {
    crate::i18n::count_u64("security_problems_found", problems.total().into())
}

fn steps(current: Step) -> gtk::Box {
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .homogeneous(true)
        .build();
    row.add_css_class("security-panel-steps");
    for (step, label) in [
        (Step::Sending, "Sent"),
        (Step::Checking, "Checking"),
        (Step::Results, "Results"),
    ] {
        let part = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("security-step");
        if step as u8 <= current as u8 {
            bar.add_css_class("reached");
        }
        part.append(&bar);
        part.append(&widgets::text(&tr(label), "security-detail"));
        row.append(&part);
    }
    accessibility::set_description(
        &row,
        Some(&rust_i18n::t!("Step %{step} of 3", step = current as u8)),
    );
    row
}

fn severities(problems: Problems) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.add_css_class("security-panel-problems");
    let parts = problems
        .by_severity()
        .map(|(severity, count)| (widgets::severity_class(severity), count));
    content.append(&super::meter::meter(&parts));
    let legend = crate::ui::settings::WrapRow::new(16);
    for (severity, count) in problems.by_severity() {
        if count == 0 {
            continue;
        }
        let entry = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let swatch = gtk::Box::builder().valign(gtk::Align::Center).build();
        swatch.add_css_class("security-swatch");
        swatch.add_css_class(widgets::severity_class(severity));
        entry.append(&swatch);
        entry.append(&widgets::text(
            &rust_i18n::t!(
                "%{label}: %{value}",
                label = widgets::severity_name(severity),
                value = count
            ),
            "security-detail",
        ));
        legend.append(&entry);
    }
    content.append(&legend);
    content
}

fn footer(contents: &Contents) -> gtk::Widget {
    let footer = crate::ui::settings::WrapRow::new(20);
    footer.add_css_class("security-panel-footer");
    let last_scan = match contents.last_scan {
        LastScan::Never => tr("Never"),
        LastScan::InProgress => tr("In progress"),
        LastScan::At(time) => modified_date_for_seconds(time, DateDisplay::Preferred),
    };
    let facts = [
        ("Repository", Some(contents.repository.clone())),
        ("Branch", contents.branch.clone()),
        ("Last scan", Some(last_scan)),
    ];
    for (name, value) in facts {
        let Some(value) = value else {
            continue;
        };
        let fact = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        fact.append(&widgets::text(&tr(name), "security-fact-name"));
        let value = gtk::Label::new(Some(&value));
        value.add_css_class("security-fact");
        value.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        fact.append(&value);
        footer.append(&fact);
    }
    footer.upcast()
}

#[cfg(test)]
mod tests;
