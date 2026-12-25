// SPDX-License-Identifier: MIT

//! What the last scan of a project found, at `project:///<id>/scan`.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use super::{
    Watch, ask, connect_changed, new_scan, panel, standing,
    trouble::{Remedy, Trouble},
    watch, widgets,
    work::{self, Found, Point},
};
use crate::{
    i18n::tr,
    model::{Location, ScanPage},
    services::{
        git,
        sentrint::{FinishedScan, Id, ScannedCommit},
    },
    ui::{
        browser::{BrowserView, WeakBrowserView},
        latest::Latest,
        settings::WrapRow,
    },
    util::{DateDisplay, modified_date_for_seconds},
};

mod cards;
mod chart;
mod detail;
mod files;
mod filters;
mod rows;
mod table;

/// How far back earlier scans are looked for in the branch.
const COMMITS_READ: usize = 1000;
const SHORT_COMMIT: usize = 7;
const TABLE_WIDTH: i32 = 380;

thread_local! {
    /// By scan. Results never change, so going back to the page asks nothing.
    static RESULTS: RefCell<HashMap<Id, Rc<Found>>> = RefCell::default();
    static HISTORY: RefCell<HashMap<Id, Rc<Vec<Point>>>> = RefCell::default();
}

pub(super) fn forget_results() {
    RESULTS.with(|results| results.borrow_mut().clear());
    HISTORY.with(|history| history.borrow_mut().clear());
}

struct Page {
    project: String,
    view: WeakBrowserView,
    location: Location,
    title: gtk::Label,
    subtitle: gtk::Label,
    new_scan: gtk::Button,
    body: gtk::Box,
    shown: RefCell<Option<Shown>>,
    question: Cell<u64>,
    reading: Latest,
    watch: RefCell<Option<Watch>>,
}

/// What the page's body is about, so a change elsewhere does not redraw it.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Shown {
    Scan(Id),
    Message(&'static str),
}

pub(super) fn build(view: &BrowserView, project: &str) -> gtk::Widget {
    crate::ui::projects::load();
    let (scroll, content) = widgets::page(&tr("Security scan"));
    let page = Page::new(view, project, &content);
    // The widget keeps its page; everything inside refers back weakly.
    scroll.connect_map(move |_| page.sync());
    scroll.upcast()
}

impl Page {
    fn new(view: &BrowserView, project: &str, content: &gtk::Box) -> Rc<Self> {
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 4);
        words.set_hexpand(true);
        let title = widgets::text(&tr("Security scan"), "security-headline");
        let subtitle = widgets::text("", "security-detail");
        words.append(&title);
        words.append(&subtitle);
        header.append(&words);
        let new_scan = widgets::button("New scan…");
        header.append(&new_scan);
        content.append(&header);
        let body = gtk::Box::new(gtk::Orientation::Vertical, 16);
        content.append(&body);
        let page = Rc::new(Self {
            project: project.to_owned(),
            view: view.downgrade(),
            location: Location::for_scan_page(ScanPage::Results(project))
                .unwrap_or_else(Location::overview),
            title,
            subtitle,
            new_scan,
            body,
            shown: RefCell::default(),
            question: Cell::default(),
            reading: Latest::default(),
            watch: RefCell::default(),
        });
        page.on_click(&page.new_scan, |page| page.show_new_scan());
        let weak = Rc::downgrade(&page);
        page.watch.replace(Some(connect_changed(move || {
            if let Some(page) = weak.upgrade() {
                page.sync();
            }
        })));
        page
    }

    fn on_click(self: &Rc<Self>, button: &gtk::Button, run: impl Fn(&Rc<Self>) + 'static) {
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                run(&page);
            }
        });
    }

    fn show_new_scan(&self) {
        if let Some(view) = self.view.upgrade() {
            new_scan::show(&view, &self.project);
        }
    }

    fn sync(self: &Rc<Self>) {
        widgets::leave_when_off(&self.view, &self.location);
        let Some(standing) = standing(&self.project) else {
            return self.show_message("Loading…", None);
        };
        self.new_scan
            .set_visible(standing.connected && standing.step.is_none());
        match &standing.last {
            Some(last) => self.show(last),
            None if standing.step.is_some() => {
                self.show_message("Scanning", Some("You can leave this page."));
            }
            None => self.show_message("This project has no results yet", None),
        }
    }

    /// Texts are untranslated ones from the catalogs.
    fn show_message(&self, title: &'static str, detail: Option<&str>) {
        let message = Some(Shown::Message(title));
        if *self.shown.borrow() == message {
            return;
        }
        self.shown.replace(message);
        self.question.set(self.question.get() + 1);
        self.title.set_text(&tr("Security scan"));
        self.subtitle.set_text("");
        self.draw_message(title, detail);
    }

    fn draw_message(&self, title: &str, detail: Option<&str>) {
        widgets::clear(&self.body);
        self.body
            .append(&widgets::text(&tr(title), "security-title"));
        if let Some(detail) = detail {
            self.body
                .append(&widgets::text(&tr(detail), "security-detail"));
        }
    }

    fn show(self: &Rc<Self>, last: &FinishedScan) {
        let time = modified_date_for_seconds(last.finished, DateDisplay::Preferred);
        let commit: String = last.of.commit.chars().take(SHORT_COMMIT).collect();
        self.title.set_text(&if last.problems.total() == 0 {
            tr("No problems found")
        } else {
            panel::found(last.problems)
        });
        self.subtitle.set_text(&rust_i18n::t!(
            "Branch %{branch}, commit %{commit}, scanned %{time}",
            branch = last.of.branch,
            commit = commit,
            time = time
        ));
        let scan = Some(Shown::Scan(last.of.scan.clone()));
        if *self.shown.borrow() != scan {
            self.shown.replace(scan);
            self.load(last.clone(), false);
        }
    }

    /// `may_ask` lets the keyring ask the user, so only a click sets it.
    fn load(self: &Rc<Self>, last: FinishedScan, may_ask: bool) {
        let question = self.question.get() + 1;
        self.question.set(question);
        let cached = RESULTS.with(|results| results.borrow().get(&last.of.scan).cloned());
        if let Some(found) = cached {
            return self.draw(&last, &found);
        }
        self.draw_message("Loading…", None);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let scan = last.of.scan.clone();
            let answer = ask(may_ask, move |client| work::found(client, &scan)).await;
            if let Ok(found) = &answer {
                let kept = Rc::new(found.clone());
                RESULTS.with(|results| results.borrow_mut().insert(last.of.scan.clone(), kept));
            }
            let Some(page) = weak.upgrade() else {
                return;
            };
            if page.question.get() != question {
                return;
            }
            match answer {
                Ok(found) => page.draw(&last, &found),
                Err(trouble) => page.draw_trouble(last, trouble),
            }
        });
    }

    fn draw_trouble(self: &Rc<Self>, last: FinishedScan, trouble: Trouble) {
        if trouble.ends_scan() {
            return self.draw_message(
                "Sentrint no longer has these results",
                Some("Start a new scan to see them again."),
            );
        }
        let explanation = trouble.explanation();
        self.draw_message(explanation.title, Some(explanation.detail));
        let Some(remedy) = explanation.remedy else {
            return;
        };
        let button = widgets::button(remedy.label());
        button.set_halign(gtk::Align::Start);
        self.body.append(&button);
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |button| {
            let Some(page) = weak.upgrade() else {
                return;
            };
            match remedy {
                Remedy::Connect => {
                    if let Some(view) = page.view.upgrade() {
                        widgets::go_to(&view, ScanPage::Connect(Some(&page.project)));
                    }
                }
                Remedy::NewScan => page.show_new_scan(),
                Remedy::Browse { address, .. } => widgets::open_website(button, address),
                Remedy::TryAgain => {
                    page.load(last.clone(), true);
                    watch::resume();
                }
            }
        });
    }

    fn draw(self: &Rc<Self>, last: &FinishedScan, found: &Found) {
        widgets::clear(&self.body);
        let cards = WrapRow::new(12).with_equal_heights();
        cards.append(&cards::grade(&found.report));
        let (severities, mut bars) = cards::severities(&found.report);
        cards.append(&severities);
        let over_time = cards::card("Over time");
        cards.append(&over_time);
        self.show_history(last, over_time);
        if found.findings.is_empty() {
            return self.body.append(&cards);
        }
        let (by_folder, folder_bars) = cards::by_folder(&found.findings);
        cards.append(&by_folder);
        bars.extend(folder_bars);
        self.body.append(&cards);

        let problems = Rc::new(rows::problems(&found.findings));
        let results = Results {
            total: problems.len(),
            bars,
            filters: filters::Filters::new(&found.findings),
            table: table::Table::new(problems),
            detail: detail::Detail::new(self.view.clone(), last),
            applying: Cell::default(),
        };
        self.body.append(&results.filters.widget);
        if found.cut {
            self.body.append(&widgets::text(
                &tr("There are more problems than SFE shows. See the rest on sentrint.com."),
                "security-detail",
            ));
        }
        let columns = WrapRow::new(12).aligned_to_top();
        results.table.widget.set_hexpand(true);
        results.table.widget.set_size_request(TABLE_WIDTH, -1);
        results.table.widget.set_valign(gtk::Align::Start);
        columns.append(&results.table.widget);
        columns.append(&results.detail.widget);
        self.body.append(&columns);
        results.follow(&columns);
    }

    /// Adds the chart once the earlier scans are known.
    fn show_history(self: &Rc<Self>, last: &FinishedScan, card: gtk::Box) {
        let now = Point {
            time: last.finished,
            problems: last.problems.total(),
        };
        let scan = last.of.scan.clone();
        let cached = HISTORY.with(|history| history.borrow().get(&scan).cloned());
        if let Some(points) = cached {
            return card.append(&chart::chart(&points));
        }
        let (question, of) = (self.question.get(), last.of.clone());
        let cancel = self.reading.start();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let earlier = earlier_scans(of, cancel).await;
            let Some(page) = weak.upgrade() else {
                return;
            };
            let complete = earlier.is_some();
            let mut points = earlier.unwrap_or_default();
            points.push(now);
            if complete {
                let kept = Rc::new(points.clone());
                HISTORY.with(|history| history.borrow_mut().insert(scan, kept));
            }
            if page.question.get() == question {
                card.append(&chart::chart(&points));
            }
        });
    }
}

/// `None` when the branch or the service could not be read.
async fn earlier_scans(
    of: ScannedCommit,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Option<Vec<Point>> {
    let top = of.top()?;
    let branch = (of.remote.clone(), of.branch.clone());
    let commits = gio::spawn_blocking(move || {
        git::remote_commits(&top, (&branch.0, &branch.1), COMMITS_READ, &cancel)
    })
    .await
    .ok()??;
    let known: HashSet<String> = commits.into_iter().map(|commit| commit.id).collect();
    ask(false, move |client| {
        let of_repository = (&of.workspace, &of.repository);
        work::history(client, of_repository, &of.scan, |commit| {
            known.contains(commit)
        })
    })
    .await
    .ok()
}

/// The filters, the table and the selected problem, which follow each other.
struct Results {
    total: usize,
    bars: Vec<cards::Bar>,
    filters: filters::Filters,
    table: table::Table,
    detail: Rc<detail::Detail>,
    /// The controls are being set, so their changes are not the user's.
    applying: Cell<bool>,
}

impl Results {
    /// `owner` keeps the results; everything inside refers back weakly.
    fn follow(self, owner: &WrapRow) {
        let results = Rc::new(self);
        for (index, bar) in results.bars.iter().enumerate() {
            let weak = Rc::downgrade(&results);
            bar.button.connect_toggled(move |button| {
                if let Some(results) = weak.upgrade() {
                    let mut filter = results.filters.read();
                    results.bars[index]
                        .of
                        .choose(&mut filter, button.is_active());
                    results.apply(&filter);
                }
            });
        }
        let filters = &results.filters;
        for list in [&filters.severity, &filters.category, &filters.folder] {
            let weak = Rc::downgrade(&results);
            list.connect_selected_notify(move |_| {
                if let Some(results) = weak.upgrade() {
                    results.apply(&results.filters.read());
                }
            });
        }
        let weak = Rc::downgrade(&results);
        filters.search.connect_changed(move |_| {
            if let Some(results) = weak.upgrade() {
                results.apply(&results.filters.read());
            }
        });
        let weak = Rc::downgrade(&results);
        filters.clear.connect_clicked(move |_| {
            if let Some(results) = weak.upgrade() {
                results.filters.search.grab_focus();
                results.apply(&rows::Filter::default());
            }
        });
        let weak = Rc::downgrade(&results);
        results.table.list.connect_row_selected(move |_, _| {
            if let Some(results) = weak.upgrade() {
                results.detail.show(results.table.selected().as_ref());
            }
        });
        results.apply(&rows::Filter::default());
        let kept = RefCell::new(Some(results));
        owner.connect_destroy(move |_| {
            kept.borrow_mut().take();
        });
    }

    fn apply(&self, filter: &rows::Filter) {
        if self.applying.replace(true) {
            return;
        }
        self.filters.show(filter);
        for bar in &self.bars {
            bar.button.set_active(bar.of.is_chosen(filter));
        }
        let shown = self.table.apply(filter);
        self.filters.show_count(shown, self.total);
        self.applying.set(false);
    }
}

#[cfg(test)]
mod tests;
