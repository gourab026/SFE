// SPDX-License-Identifier: MIT

//! The selected problem: what it is, how to fix it and where it is.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use super::{
    super::{
        ask,
        trouble::{BILLING, Trouble},
        widgets,
    },
    files, parts,
    parts::Parts,
    rows::{Place, Problem},
    table::severity_mark,
    wording::{self, Advisory},
};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::sentrint::{FinishedScan, Id},
    ui::{
        browser::WeakBrowserView,
        copy_button::{COPIED, copy_button},
        notice::show_notice,
        paged::PagedList,
        projects::NOTICE_TIME,
    },
};

const WIDTH: i32 = 400;
/// One height for every problem, so that choosing another moves nothing. A longer text
/// scrolls.
const HEIGHT: i32 = 500;
const PLACES_SHOWN: usize = 5;
/// A problem can be in hundreds of files.
const PLACES_CHECKED: usize = 20;
/// How much of a name fits in a notice.
const NAME_LENGTH: usize = 48;

pub(super) struct Detail {
    pub(super) widget: gtk::Box,
    scroll: gtk::ScrolledWindow,
    view: WeakBrowserView,
    top: Option<PathBuf>,
    finished: i64,
    content: gtk::Box,
    /// The parts about the problem that shows.
    parts: RefCell<Option<Parts>>,
    /// By the finding's id; kept, so going back to a problem asks nothing.
    fixes: RefCell<HashMap<Id, Fix>>,
    question: Cell<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Fix {
    Text(String),
    /// The service has none.
    None,
    /// The account's plan leaves it out.
    Locked,
}

impl Detail {
    pub(super) fn new(view: WeakBrowserView, scan: &FinishedScan) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("security-problem");
        widget.set_size_request(WIDTH, HEIGHT);
        // The text takes the height of the card; the page around it does not.
        widget.set_vexpand(false);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&content)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        widget.append(&scroll);
        Rc::new(Self {
            widget,
            scroll,
            view,
            top: scan.of.top(),
            finished: scan.finished,
            content,
            parts: RefCell::default(),
            fixes: RefCell::default(),
            question: Cell::default(),
        })
    }

    pub(super) fn show(self: &Rc<Self>, problem: Option<&Problem>) {
        let question = self.question.get() + 1;
        self.question.set(question);
        widgets::clear(&self.content);
        self.widget.set_visible(problem.is_some());
        let Some(problem) = problem else {
            return;
        };
        self.scroll.vadjustment().set_value(0.0);
        let parts = Parts::new(&self.content);
        self.parts.replace(Some(parts.clone()));
        self.append_summary(problem, &parts.summary);
        parts.summary.append(&parts.why);
        self.append_places(problem, &parts.places, question);
        self.show_fix(problem, &parts, question);
    }

    fn append_summary(&self, problem: &Problem, summary: &gtk::Box) {
        let package = problem.package();
        let head = severity_mark(problem);
        if let Some(advisory) = package.and_then(|package| package.advisory) {
            head.append(&advisory_link(advisory));
        }
        summary.append(&head);
        summary.append(&parts::paragraph(problem.title(), "security-title"));
        if let Some(versions) = package.and_then(|package| parts::versions(&package)) {
            summary.append(&versions);
        }
        if !problem.explanation().is_empty() {
            summary.append(&parts::paragraph(problem.explanation(), "security-body"));
        }
    }

    fn append_places(self: &Rc<Self>, problem: &Problem, part: &gtk::Box, question: u64) {
        part.append(&widgets::text(&tr("Where"), "security-term"));
        let list = PagedList::new(PLACES_SHOWN, 2);
        let places = problem.places.iter();
        let rows: Vec<gtk::Widget> = places.map(|place| self.place_row(place).upcast()).collect();
        list.show(&rows);
        list.append_to(part);
        list.keep_with(part);
        let changed = widgets::text(
            &tr("You changed this file after the scan, so the line may have moved."),
            "security-detail",
        );
        changed.set_visible(false);
        part.append(&changed);
        self.look_for_changes(problem, changed, question);
    }

    fn place_row(self: &Rc<Self>, place: &Place) -> gtk::Button {
        let button = parts::place_button(place);
        let weak = Rc::downgrade(self);
        let file = place.file.clone();
        button.connect_clicked(move |_| {
            if let Some(detail) = weak.upgrade() {
                detail.reveal(file.clone());
            }
        });
        button
    }

    /// Selects the file in its folder. It is never opened from here.
    fn reveal(&self, file: String) {
        let view = self.view.clone();
        let top = self.top.clone();
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || files::find(&top?, &file)).await;
            let Some(view) = view.upgrade() else {
                return;
            };
            match found {
                Ok(Some(path)) => view.reveal_location(Location::local(path)),
                _ => show_notice(
                    &view.overlay(),
                    None,
                    &tr("This file is not in the repository on this computer"),
                    NOTICE_TIME,
                ),
            }
        });
    }

    fn look_for_changes(self: &Rc<Self>, problem: &Problem, note: gtk::Label, question: u64) {
        let Some(top) = self.top.clone() else {
            return;
        };
        let places = problem.places.iter().take(PLACES_CHECKED);
        let names: Vec<String> = places.map(|place| place.file.clone()).collect();
        let (weak, finished) = (Rc::downgrade(self), self.finished);
        glib::spawn_future_local(async move {
            let changed =
                gio::spawn_blocking(move || files::changed_since(&top, &names, finished)).await;
            if let Some(detail) = weak.upgrade()
                && detail.question.get() == question
            {
                note.set_visible(changed.unwrap_or(false));
            }
        });
    }

    fn show_fix(self: &Rc<Self>, problem: &Problem, parts: &Parts, question: u64) {
        let id = &problem.id;
        if let Some(fix) = self.fixes.borrow().get(id) {
            return self.draw_fix(problem, parts, fix);
        }
        parts
            .fix
            .append(&widgets::text(&tr("Loading…"), "security-detail"));
        let (weak, asked, parts) = (Rc::downgrade(self), problem.clone(), parts.clone());
        glib::spawn_future_local(async move {
            let finding = asked.id.clone();
            let answer = ask(false, move |client| client.finding(&finding)).await;
            let Some(detail) = weak.upgrade() else {
                return;
            };
            if let Ok(found) = &answer {
                let fix = match &found.suggestion {
                    Some(text) if !text.trim().is_empty() => Fix::Text(text.trim().to_owned()),
                    _ if found.guidance_locked => Fix::Locked,
                    _ => Fix::None,
                };
                detail.fixes.borrow_mut().insert(asked.id.clone(), fix);
            }
            if detail.question.get() != question {
                return;
            }
            widgets::clear(&parts.fix);
            match (answer, detail.fixes.borrow().get(&asked.id)) {
                (Ok(_), Some(fix)) => detail.draw_fix(&asked, &parts, fix),
                (Err(trouble), _) => detail.offer_retry(&asked, &parts, trouble, question),
                (Ok(_), None) => {}
            }
        });
    }

    fn offer_retry(
        self: &Rc<Self>,
        problem: &Problem,
        parts: &Parts,
        trouble: Trouble,
        question: u64,
    ) {
        let title = tr(trouble.explanation().title);
        parts.fix.append(&widgets::text(&title, "security-detail"));
        let again = widgets::link("Try again");
        let (weak, problem) = (Rc::downgrade(self), problem.clone());
        again.connect_clicked(move |_| {
            let Some(detail) = weak.upgrade().filter(|it| it.question.get() == question) else {
                return;
            };
            let parts = detail.parts.borrow().clone();
            if let Some(parts) = parts {
                widgets::clear(&parts.fix);
                detail.show_fix(&problem, &parts, question);
            }
        });
        parts.fix.append(&again);
    }

    fn draw_fix(&self, problem: &Problem, parts: &Parts, fix: &Fix) {
        let explain = |text: &str| {
            parts
                .fix
                .append(&widgets::text(&tr(text), "security-detail"))
        };
        match fix {
            Fix::Text(text) => {
                let (why, fix) = wording::why_and_fix(text);
                if !why.is_empty() && why != problem.explanation() {
                    parts.why.append(&parts::paragraph(why, "security-body"));
                }
                parts::append_steps(&parts.fix, &wording::steps(fix));
                parts.fix_head.append(&self.copy_fix(problem, parts, fix));
            }
            Fix::None => explain("Sentrint has no advice for this problem."),
            Fix::Locked => {
                explain("Your Sentrint plan does not include this.");
                let plan = widgets::link("View plan");
                plan.connect_clicked(|link| widgets::open_website(link, BILLING));
                parts.fix.append(&plan);
            }
        }
    }

    /// Copies `fix` alone, lights up the part it is from and says what was copied.
    fn copy_fix(&self, problem: &Problem, parts: &Parts, fix: &str) -> gtk::Button {
        let text = fix.to_owned();
        let copy = copy_button("Copy fix", "settings-action-button", move || text.clone());
        copy.set_valign(gtk::Align::Center);
        let part = parts.fix_part.downgrade();
        copy.connect_css_classes_notify(move |copy| {
            if let Some(part) = part.upgrade() {
                if copy.has_css_class(COPIED) {
                    part.add_css_class(COPIED);
                } else {
                    part.remove_css_class(COPIED);
                }
            }
        });
        let view = self.view.clone();
        let copied = rust_i18n::t!(
            "Copied the fix for %{name}",
            name = shortened(problem.title())
        );
        copy.connect_clicked(move |_| {
            if let Some(view) = view.upgrade() {
                show_notice(&view.overlay(), None, &copied, NOTICE_TIME);
            }
        });
        copy
    }
}

fn shortened(name: &str) -> String {
    if name.chars().count() <= NAME_LENGTH {
        return name.to_owned();
    }
    let start: String = name.chars().take(NAME_LENGTH - 1).collect();
    format!("{}…", start.trim_end())
}

fn advisory_link(advisory: Advisory<'_>) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&gtk::Label::new(Some(advisory.id)));
    content.append(&crate::assets::primary_icon(icons::EXTERNAL_LINK, 13));
    let link = gtk::Button::builder()
        .child(&content)
        .has_frame(false)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    link.add_css_class("security-link");
    crate::ui::accessibility::set_label(&link, advisory.id);
    let address = advisory.address.to_owned();
    link.connect_clicked(move |link| widgets::open_website(link, &address));
    link
}
