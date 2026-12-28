// SPDX-License-Identifier: MIT

//! Every project at a glance, shown in place of a listing at `projects:///`.

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

use gtk::{gio, glib, prelude::*};

use super::{
    Start, Watch, activity, advice, look_up,
    panel::{Panel, column, panel_row},
    watcher::files_waiting_in,
};
use crate::{
    i18n::tr,
    services::projects::{
        Advice, Facts, Project, Repository, Summary, advice as advice_for, most_urgent, summarize,
    },
    ui::{
        accessibility,
        browser::{BrowserView, WeakBrowserView},
        latest::Latest,
        page_parts::{bar, button, clear, label, note, primary},
        paged::{PagedList, ROWS},
        security_scan::{self, problems_found},
        settings::WrapRow,
    },
};

mod table;

const ADVICE_SHOWN: usize = 4;
const BUSIEST_SHOWN: usize = 7;
const TITLE_WIDTH: i32 = 160;
const NAME_CHARS: i32 = 18;
const SCROLLBAR_ROOM: i32 = 10;

/// What was looked up in a project's folders.
#[derive(Default)]
struct Found {
    missing: BTreeSet<String>,
    repositories: Vec<Repository>,
}

struct Page {
    view: WeakBrowserView,
    offer: gtk::Box,
    content: gtk::Box,
    advice: gtk::Box,
    busiest: gtk::Box,
    heading: gtk::Box,
    table: Rc<PagedList>,
    rows: RefCell<Vec<table::Row>>,
    shown: RefCell<Rc<Vec<Project>>>,
    /// By project id.
    found: RefCell<HashMap<String, Found>>,
    advised: RefCell<Option<Vec<(String, Advice)>>>,
    lookup: Latest,
    watches: RefCell<Vec<Watch>>,
}

pub(crate) fn build(view: &BrowserView) -> gtk::Widget {
    super::load();
    activity::load();
    let body = column();
    body.add_css_class("overview-page");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&body)
        .hexpand(true)
        .vexpand(true)
        .build();
    accessibility::set_label(&scroll, &tr("Projects"));
    let page = Page::new(view, &body);
    page.show();
    // The widget keeps its page; everything inside refers back weakly.
    let shown = page.clone();
    scroll.connect_map(move |_| shown.look_up());
    let hidden = Rc::downgrade(&page);
    scroll.connect_unmap(move |_| {
        if let Some(page) = hidden.upgrade() {
            page.lookup.cancel();
        }
    });
    scroll.upcast()
}

/// Keeps a table that is wider than the window from widening the whole page.
fn scrolled_sideways(table: &gtk::Box) -> gtk::ScrolledWindow {
    // Room for the scrollbar, which lies over the last row otherwise.
    table.set_margin_bottom(SCROLLBAR_ROOM);
    gtk::ScrolledWindow::builder()
        .child(table)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .build()
}

impl Page {
    fn new(view: &BrowserView, body: &gtk::Box) -> Rc<Self> {
        let title = label(&tr("Projects"), "project-title");
        title.set_width_request(TITLE_WIDTH);
        title.set_hexpand(true);
        let header = WrapRow::new(8);
        let content = column();
        let row = panel_row(&content);
        let [worth, busiest, table] =
            ["Worth a look", "Files changed in 7 days", "All projects"].map(Panel::new);
        row.append(&worth.frame);
        row.append(&busiest.frame);
        content.append(&table.frame);
        let heading = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let list = PagedList::new(ROWS, 4);
        let lines = gtk::Box::new(gtk::Orientation::Vertical, 4);
        lines.append(&heading);
        lines.append(&list.rows);
        table.body.append(&scrolled_sideways(&lines));
        table.body.append(&list.pager.widget);
        let page = Rc::new(Self {
            view: view.downgrade(),
            offer: gtk::Box::new(gtk::Orientation::Vertical, 12),
            content,
            advice: worth.body,
            busiest: busiest.body,
            heading,
            table: list,
            rows: RefCell::default(),
            shown: RefCell::default(),
            found: RefCell::default(),
            advised: RefCell::default(),
            lookup: Latest::default(),
            watches: RefCell::default(),
        });
        header.append(&title);
        header.append(&page.start_button(button("Save tabs as project…"), Start::Tabs));
        header.append(&page.start_button(primary("New project…"), Start::Empty));
        page.offer.append(&note(&tr(
            "A project keeps its folders, apps and links together, so one click opens everything.",
        )));
        body.append(&header);
        body.append(&page.offer);
        body.append(&page.content);
        page.follow_changes();
        page
    }

    fn start_button(self: &Rc<Self>, button: gtk::Button, start: Start) -> gtk::Button {
        self.on_click(&button, move |view, _| {
            super::show_new(view, start, Vec::new());
        });
        button
    }

    fn on_click(
        self: &Rc<Self>,
        button: &gtk::Button,
        run: impl Fn(&BrowserView, &gtk::Button) + 'static,
    ) {
        let view = self.view.clone();
        button.connect_clicked(move |button| {
            if let Some(view) = view.upgrade() {
                run(&view, button);
            }
        });
    }

    fn follow_changes(self: &Rc<Self>) {
        let calling = |run: fn(&Rc<Self>)| {
            let weak = Rc::downgrade(self);
            move || {
                if let Some(page) = weak.upgrade() {
                    run(&page);
                }
            }
        };
        self.watches.replace(vec![
            super::connect_changed(calling(|page| {
                if page.show() && page.content.is_mapped() {
                    page.look_up();
                }
            })),
            activity::connect_changed(calling(|page| page.show_activity())),
            security_scan::connect_changed(calling(|page| page.show_advice())),
        ]);
    }

    /// Shows the saved projects. Whether there are other folders to look into than before.
    fn show(self: &Rc<Self>) -> bool {
        let all = super::all();
        let before = self.shown.replace(all.clone());
        self.offer.set_visible(all.is_empty());
        self.content.set_visible(!all.is_empty());
        if before != all {
            self.fill_table(&all);
        }
        self.show_activity();
        self.show_advice();
        let holds = |projects: &[Project]| -> Vec<_> {
            projects
                .iter()
                .map(|project| (project.id.clone(), project.items.clone()))
                .collect()
        };
        holds(&before) != holds(&all)
    }

    fn fill_table(self: &Rc<Self>, projects: &[Project]) {
        clear(&self.heading);
        let columns = table::Columns::default();
        self.heading.append(&columns.heading());
        let rows = projects.iter().filter_map(|project| {
            let location = project.location()?;
            let row = columns.row(project);
            self.on_click(&row.button, move |view, _| {
                view.navigate_location(location.clone());
            });
            Some(row)
        });
        let rows: Vec<_> = rows.collect();
        let buttons = rows.iter().map(|row| row.button.clone().upcast());
        self.table.show(&buttons.collect::<Vec<gtk::Widget>>());
        self.rows.replace(rows);
        self.show_unsent();
    }

    fn show_unsent(&self) {
        let found = self.found.borrow();
        for row in self.rows.borrow().iter() {
            if let Some(found) = found.get(&row.id) {
                row.show_unsent(&found.repositories);
            }
        }
    }

    fn show_activity(&self) {
        for row in self.rows.borrow().iter() {
            row.show(&activity::of(&row.id));
        }
        clear(&self.busiest);
        let mut busiest: Vec<_> = self
            .shown
            .borrow()
            .iter()
            .map(|project| {
                let changed = activity::of(&project.id).changed_lately;
                (project.name.clone(), changed)
            })
            .filter(|(_, changed)| *changed > 0)
            .collect();
        busiest.sort_by_key(|(_, changed)| std::cmp::Reverse(*changed));
        let most = busiest.first().map_or(1, |(_, changed)| *changed);
        if busiest.is_empty() {
            self.busiest.append(&note(&tr("No changes")));
        }
        let grid = gtk::Grid::builder()
            .column_spacing(12)
            .row_spacing(8)
            .build();
        for (index, (name, changed)) in (0..).zip(busiest.iter().take(BUSIEST_SHOWN)) {
            let title = label(name, "project-row-name");
            title.set_width_chars(NAME_CHARS);
            title.set_max_width_chars(NAME_CHARS);
            let files = crate::i18n::count("files", *changed);
            let share = *changed as f64 / most as f64;
            grid.attach(&title, 0, index, 1, 1);
            grid.attach(&bar(share, name, "overview-fill"), 1, index, 1, 1);
            grid.attach(&label(&files, "project-row-detail"), 2, index, 1, 1);
        }
        self.busiest.append(&grid);
    }

    fn advice_for_all(&self) -> Vec<(String, Advice)> {
        let found = self.found.borrow();
        let now = advice::now();
        let mut all = Vec::new();
        for project in self.shown.borrow().iter() {
            let (missing, repositories) = found
                .get(&project.id)
                .map(|found| (found.missing.clone(), found.repositories.clone()))
                .unwrap_or_default();
            let facts = Facts {
                problems: problems_found(&project.id),
                missing,
                waiting: files_waiting_in(&project.id),
                repositories,
                git: project.git.clone(),
            };
            let advice = advice_for(&facts, &project.dismissed, now);
            all.extend(
                advice
                    .into_iter()
                    .map(|advice| (project.id.clone(), advice)),
            );
        }
        most_urgent(all, ADVICE_SHOWN)
    }

    fn show_advice(self: &Rc<Self>) {
        let advised = self.advice_for_all();
        if self.advised.borrow().as_ref() == Some(&advised) {
            return;
        }
        clear(&self.advice);
        if advised.is_empty() {
            let text = tr("Nothing needs you right now");
            self.advice.append(&note(&text));
        }
        for (id, advice) in &advised {
            let name = super::find(id).map(|project| project.name);
            let repository = advice::repository_name(advice).filter(|of| Some(of) != name.as_ref());
            let of: Vec<_> = name.into_iter().chain(repository).collect();
            let row = advice::row(advice, Some(&of.join(" / ")));
            let (followed, of) = (advice.clone(), id.clone());
            self.on_click(&row.act, move |view, _| {
                advice::follow(view, &of, &followed);
            });
            let (dismissed, of) = (advice.clone(), id.clone());
            self.on_click(&row.dismiss, move |view, _| {
                advice::dismiss(&view.overlay(), &of, &dismissed);
            });
            self.advice.append(&row.widget);
        }
        self.advised.replace(Some(advised));
    }

    /// Looks into the projects one after another while the page is shown.
    fn look_up(self: &Rc<Self>) {
        let cancel = self.lookup.start();
        let (projects, weak) = (self.shown.borrow().clone(), Rc::downgrade(self));
        glib::spawn_future_local(async move {
            for project in projects.iter() {
                let missing = look_up::missing(project).await;
                let roots = look_up::roots(project).local;
                let is_known = roots.is_empty() || activity::is_fresh(&project.id, &roots);
                let (looked_in, asked) = (roots.clone(), cancel.clone());
                let found =
                    gio::spawn_blocking(move || look_into(&looked_in, is_known, &asked)).await;
                let (Ok((repositories, summary)), Some(page)) = (found, weak.upgrade()) else {
                    return;
                };
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let found = Found {
                    missing,
                    repositories,
                };
                page.found.borrow_mut().insert(project.id.clone(), found);
                page.show_unsent();
                page.show_advice();
                if let Some(summary) = summary {
                    activity::note(&project.id, roots, summary);
                }
            }
        });
    }
}

fn look_into(
    roots: &[PathBuf],
    is_known: bool,
    cancel: &AtomicBool,
) -> (Vec<Repository>, Option<Summary>) {
    let repositories = look_up::repositories(roots, cancel);
    let summary = if is_known {
        None
    } else {
        summarize(roots, cancel)
    };
    (repositories, summary)
}
