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
    files,
    rows::{Place, Problem},
    table::severity_mark,
};
use crate::{
    i18n::tr,
    model::Location,
    services::sentrint::{FinishedScan, Id},
    ui::{browser::WeakBrowserView, notice::show_notice, projects::NOTICE_TIME},
};

const WIDTH: i32 = 360;
/// A problem can be in hundreds of files.
const PLACES_SHOWN: usize = 20;

pub(super) struct Detail {
    pub(super) widget: gtk::Box,
    view: WeakBrowserView,
    top: Option<PathBuf>,
    finished: i64,
    content: gtk::Box,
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
        widget.add_css_class("security-card");
        widget.set_size_request(WIDTH, -1);
        widget.set_valign(gtk::Align::Start);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        widget.append(&content);
        Rc::new(Self {
            widget,
            view,
            top: scan.of.top(),
            finished: scan.finished,
            content,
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
        self.content.append(&severity_mark(problem));
        self.append_text(problem.title(), "security-title");
        if !problem.explanation().is_empty() {
            self.append_text(problem.explanation(), "security-body");
        }
        self.append_text(&tr("How to fix it"), "security-term");
        let fix = gtk::Box::new(gtk::Orientation::Vertical, 8);
        self.content.append(&fix);
        self.append_places(problem, question);
        self.show_fix(&problem.id, &fix, question);
    }

    fn append_text(&self, text: &str, class: &str) {
        self.content.append(&paragraph(text, class));
    }

    fn append_places(self: &Rc<Self>, problem: &Problem, question: u64) {
        self.append_text(&tr("Where"), "security-term");
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for place in problem.places.iter().take(PLACES_SHOWN) {
            list.append(&self.place_link(place));
        }
        let more = problem.places.len().saturating_sub(PLACES_SHOWN);
        if more > 0 {
            list.append(&widgets::text(
                &crate::i18n::count("security_more_places", more),
                "security-detail",
            ));
        }
        self.content.append(&list);
        let changed = widgets::text(
            &tr("You changed this file after the scan, so the line may have moved."),
            "security-detail",
        );
        changed.set_visible(false);
        self.content.append(&changed);
        self.look_for_changes(problem, changed, question);
    }

    fn place_link(self: &Rc<Self>, place: &Place) -> gtk::Button {
        let label = gtk::Label::new(Some(&widgets::place(&place.file, place.line)));
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        let link = gtk::Button::builder()
            .child(&label)
            .has_frame(false)
            .halign(gtk::Align::Start)
            .build();
        link.add_css_class("security-link");
        let weak = Rc::downgrade(self);
        let file = place.file.clone();
        link.connect_clicked(move |_| {
            if let Some(detail) = weak.upgrade() {
                detail.reveal(file.clone());
            }
        });
        link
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
        let places = problem.places.iter().take(PLACES_SHOWN);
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

    fn show_fix(self: &Rc<Self>, id: &Id, place: &gtk::Box, question: u64) {
        if let Some(fix) = self.fixes.borrow().get(id) {
            return draw_fix(place, fix);
        }
        place.append(&widgets::text(&tr("Loading…"), "security-detail"));
        let (weak, asked, place) = (Rc::downgrade(self), id.clone(), place.clone());
        glib::spawn_future_local(async move {
            let finding = asked.clone();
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
                detail.fixes.borrow_mut().insert(asked.clone(), fix);
            }
            if detail.question.get() != question {
                return;
            }
            widgets::clear(&place);
            match (answer, detail.fixes.borrow().get(&asked)) {
                (Ok(_), Some(fix)) => draw_fix(&place, fix),
                (Err(trouble), _) => detail.offer_retry(&asked, &place, trouble, question),
                (Ok(_), None) => {}
            }
        });
    }

    fn offer_retry(self: &Rc<Self>, id: &Id, place: &gtk::Box, trouble: Trouble, question: u64) {
        let title = tr(trouble.explanation().title);
        place.append(&widgets::text(&title, "security-detail"));
        let again = widgets::link("Try again");
        let (weak, id, target) = (Rc::downgrade(self), id.clone(), place.downgrade());
        again.connect_clicked(move |_| {
            if let (Some(detail), Some(place)) = (weak.upgrade(), target.upgrade())
                && detail.question.get() == question
            {
                widgets::clear(&place);
                detail.show_fix(&id, &place, question);
            }
        });
        place.append(&again);
    }
}

fn paragraph(text: &str, class: &str) -> gtk::Label {
    let label = widgets::text(text, class);
    label.set_max_width_chars(40);
    label
}

fn draw_fix(place: &gtk::Box, fix: &Fix) {
    match fix {
        Fix::Text(text) => {
            place.append(&paragraph(text, "security-body"));
            let copy = widgets::button("Copy fix");
            copy.set_halign(gtk::Align::Start);
            let text = text.clone();
            copy.connect_clicked(move |button| button.clipboard().set_text(&text));
            place.append(&copy);
        }
        Fix::None => place.append(&widgets::text(
            &tr("Sentrint has no advice for this problem."),
            "security-detail",
        )),
        Fix::Locked => {
            place.append(&widgets::text(
                &tr("Your Sentrint plan does not include this."),
                "security-detail",
            ));
            let plan = widgets::link("View plan");
            plan.connect_clicked(|link| widgets::open_website(link, BILLING));
            place.append(&plan);
        }
    }
}
