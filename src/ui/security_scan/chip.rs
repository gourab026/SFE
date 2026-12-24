// SPDX-License-Identifier: MIT

//! The scan's mark in the bottom bar, left of the item count.

use std::{cell::RefCell, rc::Rc};

use gtk::{glib, prelude::*};

use super::{
    Standing, Step, Watch, connect_changed, hub, setting_changed, standing, trouble::Trouble,
    widgets,
};
use crate::{
    assets::{self, icons},
    i18n::tr,
    model::{Location, ScanPage},
    ui::{
        accessibility,
        browser::{BrowserView, WeakBrowserView},
        preferences::PreferenceManager,
        projects,
    },
};

pub(crate) struct Chip {
    button: gtk::Button,
}

struct State {
    button: glib::WeakRef<gtk::Button>,
    view: WeakBrowserView,
    icon: gtk::Image,
    number: gtk::Label,
    steps: gtk::Box,
    shown: RefCell<Option<Shown>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Shown {
    project: String,
    name: String,
    mark: Mark,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mark {
    Scanning(Step),
    Problems(u32),
    Clean,
    Attention(Trouble),
}

impl Chip {
    pub(crate) fn new(view: &BrowserView, preferences: &PreferenceManager) -> Self {
        let icon = assets::blank_icon(assets::CHROME_ICON_PX);
        let number = gtk::Label::new(None);
        let steps = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        steps.set_valign(gtk::Align::Center);
        for _ in 0..3 {
            let step = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            step.add_css_class("security-chip-step");
            steps.append(&step);
        }
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        content.append(&icon);
        content.append(&number);
        content.append(&steps);
        let button = gtk::Button::builder()
            .child(&content)
            .has_frame(false)
            .visible(false)
            .build();
        button.add_css_class("shortcut-footer-button");
        let state = Rc::new(State {
            button: button.downgrade(),
            view: view.downgrade(),
            icon,
            number,
            steps,
            shown: RefCell::default(),
        });
        state.follow(&button, view);
        preferences.bind_preference(&button, PreferenceManager::security_scans, |_, enabled| {
            setting_changed(enabled)
        });
        Self { button }
    }

    pub(crate) fn widget(&self) -> &gtk::Button {
        &self.button
    }
}

impl State {
    /// The button keeps its state until the window closes.
    fn follow(self: &Rc<Self>, button: &gtk::Button, view: &BrowserView) {
        let state = self.clone();
        let watches: RefCell<Option<(Watch, projects::Watch)>> = RefCell::new(Some((
            connect_changed(move || state.sync()),
            projects::connect_changed({
                let state = Rc::downgrade(self);
                move || {
                    if let Some(state) = state.upgrade() {
                        state.sync();
                    }
                }
            }),
        )));
        button.connect_destroy(move |_| {
            watches.borrow_mut().take();
        });
        let weak = Rc::downgrade(self);
        view.browser().observe(move |event| {
            if let Some(state) = weak.upgrade().filter(|_| super::is_enabled())
                && matches!(event, crate::app::BrowserEvent::NavigationStarting { .. })
            {
                // The place is known once the navigation has begun.
                glib::idle_add_local_once(move || state.sync());
            }
        });
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(state) = weak.upgrade() {
                state.open();
            }
        });
    }

    fn sync(&self) {
        let Some(button) = self.button.upgrade() else {
            return;
        };
        let here = self
            .view
            .upgrade()
            .and_then(|view| view.browser().active_location())
            .and_then(|location| projects::at(&location));
        let shown = shown(here.as_deref());
        if *self.shown.borrow() == shown {
            return;
        }
        if let Some(shown) = &shown {
            self.draw(shown);
            accessibility::set_label(&button, &description(shown));
        }
        button.set_visible(shown.is_some());
        self.shown.replace(shown);
    }

    fn draw(&self, shown: &Shown) {
        let (icon, class) = match shown.mark {
            Mark::Scanning(_) => (icons::SCAN_RUNNING, "scan-accent"),
            Mark::Problems(_) => (icons::SCAN_PROBLEM, "scan-critical"),
            Mark::Clean => (icons::SCAN_CLEAN, "scan-ok"),
            Mark::Attention(_) => (icons::SCAN_ATTENTION, "scan-medium"),
        };
        widgets::show_status(&self.icon, icon, class);
        if let Mark::Problems(count) = shown.mark {
            self.number.set_text(&count.to_string());
        }
        self.number
            .set_visible(matches!(shown.mark, Mark::Problems(_)));
        self.steps
            .set_visible(matches!(shown.mark, Mark::Scanning(_)));
        if let Mark::Scanning(current) = shown.mark {
            self.show_steps(current as usize);
        }
    }

    fn show_steps(&self, reached: usize) {
        let mut step = self.steps.first_child();
        let mut index = 0;
        while let Some(widget) = step {
            index += 1;
            if index <= reached {
                widget.add_css_class("reached");
            } else {
                widget.remove_css_class("reached");
            }
            step = widget.next_sibling();
        }
    }

    fn open(&self) {
        let shown = self.shown.borrow().clone();
        let (Some(shown), Some(view)) = (shown, self.view.upgrade()) else {
            return;
        };
        if matches!(shown.mark, Mark::Problems(_) | Mark::Clean) {
            widgets::go_to(&view, ScanPage::Results(&shown.project));
        } else if let Some(page) = Location::project(&shown.project) {
            view.navigate_location(page);
        }
    }
}

/// The project the window is in, or else one that is being scanned.
fn shown(here: Option<&str>) -> Option<Shown> {
    let of_project = |id: &str| {
        Some(Shown {
            mark: mark(&standing(id)?)?,
            name: projects::find(id)?.name,
            project: id.to_owned(),
        })
    };
    here.and_then(of_project)
        .or_else(|| scanned_projects().iter().find_map(|id| of_project(id)))
}

fn scanned_projects() -> Vec<String> {
    hub(|hub| {
        let saved = hub.saved.borrow();
        let running = saved
            .projects
            .iter()
            .filter(|(_, scans)| scans.running.is_some());
        running.map(|(id, _)| id.clone()).collect()
    })
}

fn mark(standing: &Standing) -> Option<Mark> {
    if !standing.connected {
        return None;
    }
    let trouble = standing.trouble;
    if let Some(step) = standing.step {
        return Some(
            match trouble.filter(|trouble| !trouble.passes_by_itself()) {
                Some(trouble) => Mark::Attention(trouble),
                None => Mark::Scanning(step),
            },
        );
    }
    // A key that stopped working is no news about a project that was never scanned.
    if let Some(trouble) = trouble
        && (standing.last.is_some() || !trouble.is_about_key())
    {
        return Some(Mark::Attention(trouble));
    }
    let problems = standing.last.as_ref()?.problems.total();
    Some(if problems == 0 {
        Mark::Clean
    } else {
        Mark::Problems(problems)
    })
}

fn description(shown: &Shown) -> String {
    let name = &shown.name;
    match shown.mark {
        Mark::Scanning(step) => rust_i18n::t!(
            "Scanning %{name}, step %{step} of 3",
            name = name,
            step = step as u8
        ),
        Mark::Problems(count) => rust_i18n::t!(
            "%{problems} in %{name}",
            problems = widgets::problems(count),
            name = name
        ),
        Mark::Clean => rust_i18n::t!("No problems in %{name}", name = name),
        Mark::Attention(trouble) => rust_i18n::t!(
            "%{label}: %{value}",
            label = name,
            value = tr(trouble.explanation().title)
        ),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
