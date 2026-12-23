// SPDX-License-Identifier: MIT

//! What the search window asks for: the typed text, the filters read out of it, and
//! the ones chosen from the menus.

use std::rc::Rc;

use gtk::prelude::*;

use super::{
    SearchState, begin_query,
    filter_bar::Facet,
    saved::{self, SavedSearch},
};
use crate::i18n::tr;
use crate::services::{ReadQuery, SEARCH_RESULT_LIMIT, SearchFilters};

/// The text to look for in names, and every filter in force.
pub(super) fn request(state: &SearchState) -> ReadQuery {
    let typed = state.field.text();
    if state.history.borrow().is_some() {
        return ReadQuery {
            text: typed.trim().to_owned(),
            filters: SearchFilters::default(),
        };
    }
    let read = state.phrases.read(&typed);
    ReadQuery {
        text: read.text,
        filters: state.chosen_filters.borrow().overridden_by(&read.filters),
    }
}

pub(super) fn is_idle(request: &ReadQuery) -> bool {
    request.text.is_empty() && request.filters.is_empty()
}

pub(super) fn send(state: &SearchState, request: &ReadQuery, limit: Option<usize>) {
    if let Some(search) = state.search.borrow().as_ref() {
        search.query_filtered(
            &request.text,
            &request.filters,
            limit.unwrap_or(SEARCH_RESULT_LIMIT),
        );
    }
}

/// Applies a menu choice. Filters that were typed move from the field into the menus,
/// so that the menus alone decide from here on.
fn choose(state: &Rc<SearchState>, facet: Facet, choice: &SearchFilters) {
    let ReadQuery { text, mut filters } = request(state);
    facet.copy(choice, &mut filters);
    ask(state, &text, filters);
}

fn ask(state: &Rc<SearchState>, text: &str, filters: SearchFilters) {
    state.chosen_filters.replace(filters);
    let text = literal(state, text);
    if state.field.text() == text {
        begin_query(state, &text);
    } else {
        state.field.set_text(&text);
    }
    state.field.grab_focus_without_selecting();
    state.field.set_position(-1);
}

/// Quotes a name that would otherwise read as a filter.
fn literal(state: &SearchState, text: &str) -> String {
    if state.phrases.read(text).filters.is_empty() {
        text.to_owned()
    } else {
        format!("\"{text}\"")
    }
}

pub(super) fn connect(state: &Rc<SearchState>) {
    let weak = Rc::downgrade(state);
    state.filter_bar.connect_choose(move |facet, choice| {
        if let Some(state) = weak.upgrade() {
            choose(&state, facet, choice);
        }
    });
    let weak = Rc::downgrade(state);
    state.filter_bar.save.connect_clicked(move |button| {
        if let Some(state) = weak.upgrade() {
            let ReadQuery { text, filters } = request(&state);
            saved::add(SavedSearch {
                text: literal(&state, &text),
                filters,
            });
            button.set_visible(false);
            state.field.grab_focus_without_selecting();
        }
    });
}

/// Shows the filters in force and offers to save a search that is not saved yet.
pub(super) fn show_filters(state: &SearchState, request: &ReadQuery) {
    state.filter_bar.show(&request.filters);
    let search = SavedSearch {
        text: literal(state, &request.text),
        filters: request.filters.clone(),
    };
    state
        .filter_bar
        .save
        .set_visible(!is_idle(request) && !saved::all().contains(&search));
}

/// Lists the saved searches under the prompt of an empty search.
pub(super) fn list_saved(state: &Rc<SearchState>, idle: bool) {
    while let Some(row) = state.saved.first_child() {
        state.saved.remove(&row);
    }
    let searches = if idle { saved::all() } else { Vec::new() };
    state.saved.set_visible(!searches.is_empty());
    if searches.is_empty() {
        return;
    }
    let heading = gtk::Label::new(Some(&tr("Saved searches")));
    heading.add_css_class("search-saved-heading");
    heading.set_xalign(0.0);
    state.saved.append(&heading);
    for search in searches {
        state.saved.append(&saved_row(state, search));
    }
}

fn saved_row(state: &Rc<SearchState>, search: SavedSearch) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let label = gtk::Label::new(Some(&search.label()));
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let open = gtk::Button::builder().child(&label).hexpand(true).build();
    open.add_css_class("search-saved");
    let weak = Rc::downgrade(state);
    let opened = search.clone();
    open.connect_clicked(move |_| {
        if let Some(state) = weak.upgrade() {
            ask(&state, &opened.text, opened.filters.clone());
        }
    });
    let remove = gtk::Button::builder()
        .child(&crate::assets::primary_icon(crate::assets::icons::X, 14))
        .tooltip_text(tr("Remove saved search"))
        .build();
    remove.add_css_class("search-saved");
    crate::ui::accessibility::set_label(&remove, &tr("Remove saved search"));
    let weak = Rc::downgrade(state);
    remove.connect_clicked(move |_| {
        if let Some(state) = weak.upgrade() {
            saved::remove(&search);
            list_saved(&state, true);
            state.field.grab_focus_without_selecting();
        }
    });
    row.append(&open);
    row.append(&remove);
    row
}
