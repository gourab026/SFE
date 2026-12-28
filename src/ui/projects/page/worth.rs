// SPDX-License-Identifier: MIT

//! The few things in the project that are worth a look now.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use super::{Page, automations, hint, on_click};
use crate::{
    i18n::tr,
    services::projects::{Advice, Facts, advice as advice_for},
    ui::{
        page_parts::{clear, note},
        preferences::PreferenceManager,
        projects::{advice, panel::Panel},
        security_scan::problems_found,
        settings::WrapRow,
    },
};

const SHOWN: usize = 3;

pub(super) struct Section {
    list: gtk::Box,
    shown: RefCell<Option<Vec<Advice>>>,
}

impl Section {
    pub(super) fn new(row: &WrapRow) -> Self {
        let panel = Panel::new("Worth a look");
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.set_vexpand(true);
        panel.body.append(&list);
        panel
            .body
            .append(&note(&tr("Worked out on this computer, without AI")));
        row.append(&panel.frame);
        Self {
            list,
            shown: RefCell::default(),
        }
    }
}

pub(super) fn show(page: &Rc<Page>) {
    let Some(project) = page.project() else {
        return;
    };
    let waiting = page.waiting.borrow();
    let waiting = waiting.iter().flatten().flatten();
    let facts = Facts {
        problems: problems_found(&page.id),
        missing: page.missing.borrow().clone(),
        waiting: waiting.map(|file| file.path.clone()).collect(),
        repositories: page.repositories.borrow().clone(),
        git: project.git.clone(),
    };
    let mut found = advice_for(&facts, &project.dismissed, advice::now());
    found.truncate(SHOWN);
    let section = &page.worth;
    if section.shown.borrow().as_ref() == Some(&found) {
        return;
    }
    clear(&section.list);
    if found.is_empty() {
        let text = tr("Nothing needs you right now");
        section.list.append(&hint(&text));
    }
    for advice in &found {
        section.list.append(&row(page, advice));
    }
    section.shown.replace(Some(found));
}

fn repository_name(advice: &Advice) -> Option<String> {
    match advice {
        Advice::NotCommitted { top, .. } | Advice::NotPushed { top, .. } => {
            Some(top.file_name()?.to_string_lossy().into_owned())
        }
        _ => None,
    }
}

fn row(page: &Rc<Page>, advice: &Advice) -> gtk::Box {
    let of = repository_name(advice).filter(|_| page.repositories.borrow().len() > 1);
    let row = advice::row(advice, of.as_deref());
    let weak = Rc::downgrade(page);
    let followed = advice.clone();
    on_click(&row.act, &weak, move |page, _| match &followed {
        Advice::Missing(_) => page.tabs.show_files(),
        Advice::Waiting(_) => automations::review_first(page),
        Advice::NotCommitted { top, .. } | Advice::NotPushed { top, .. }
            if PreferenceManager::shared().git_in_projects() && page.git.show_changes_in(top) =>
        {
            page.tabs.show_git();
        }
        _ => {
            if let Some(view) = page.view() {
                advice::follow(&view, &page.id, &followed);
            }
        }
    });
    let dismissed = advice.clone();
    on_click(&row.dismiss, &weak, move |page, _| {
        if let Some(view) = page.view() {
            advice::dismiss(&view.overlay(), &page.id, &dismissed);
        }
    });
    row.widget
}
