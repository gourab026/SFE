// SPDX-License-Identifier: MIT

//! Choosing a repository or a remote, and naming a server for the first time.

use gtk::prelude::*;

use super::{Git, bar::name_of, online::Request};
use crate::{
    assets::icons,
    i18n::tr,
    ui::{
        accessibility,
        controls::{menu_action, modal_layout},
        paged::{PagedList, ROWS},
        projects::dialogs::{error_label, labelled_entry, present, show_error},
    },
};

pub(super) type Choice = (String, Box<dyn Fn(&Git)>);

pub(super) fn pick_repository(git: &Git) {
    let tops = git.tops.borrow().clone();
    let choices = tops.into_iter().map(|top| -> Choice {
        let name = name_of(&top);
        (
            name,
            Box::new(move |git| git.show_repository(Some(top.clone()))),
        )
    });
    offer(git, git.bar.place_button(), choices.collect());
}

pub(super) fn choose(git: &Git, names: &[String]) {
    let choices = names.iter().cloned().map(|name| -> Choice {
        let remote = name.clone();
        let push = move |git: &Git| git.go_online(Request::Push(Some(remote.clone())));
        (name, Box::new(push))
    });
    offer(git, &git.notice.widget, choices.collect());
}

/// A menu below `anchor`.
pub(super) fn offer(git: &Git, anchor: &impl IsA<gtk::Widget>, choices: Vec<Choice>) {
    let content = accessibility::menu_box();
    content.add_css_class("folder-context-menu");
    let popover = gtk::Popover::builder()
        .child(&content)
        .has_arrow(false)
        .halign(gtk::Align::Start)
        .build();
    popover.add_css_class("folder-context-popover");
    let options = choices.into_iter().map(|(name, run)| {
        let option = menu_action(&name);
        let (git, popover) = (git.weak.clone(), popover.downgrade());
        option.connect_clicked(move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            if let Some(git) = git.upgrade() {
                run(&git);
            }
        });
        option.upcast()
    });
    let options: Vec<gtk::Widget> = options.collect();
    let list = PagedList::new(ROWS, 0);
    list.show(&options);
    list.append_to(&content);
    list.keep_with(&content);
    popover.set_parent(anchor);
    popover.connect_closed(|popover| popover.unparent());
    popover.popup();
}

pub(super) fn add(git: &Git) {
    let layout = modal_layout(
        icons::GIT_BRANCH,
        &tr("Add a remote"),
        &tr("Its address is saved as origin. Nothing is sent yet."),
        &tr("Add"),
    );
    let address = labelled_entry(
        &layout.body,
        "Address",
        "git@example.com:team/repository.git",
    );
    let error = error_label(&layout.body);
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    let git = git.weak.clone();
    layout.confirm.connect_clicked(move |_| {
        let address = address.text().trim().to_owned();
        let usable = address.contains("://") || address.contains('@');
        if !usable {
            show_error(&error, "Enter an https or ssh address");
            return;
        }
        if let Some(git) = git.upgrade() {
            git.act(
                move |changer| changer.add_remote(&address),
                |git, ()| git.notice.hide(),
            );
        }
        close();
    });
}
