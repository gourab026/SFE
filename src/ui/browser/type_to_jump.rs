// SPDX-License-Identifier: MIT

//! What typing in a file list does: going to the name it starts, or filtering.

use std::time::Instant;

use gtk::prelude::*;

use super::BrowserView;
use crate::{
    app::type_ahead::jump_target,
    ui::{
        keys::{KeyPress, bindings::SPACE},
        preferences::Typing,
        window::{TypeToSearchQuery, type_to_search_query},
    },
};

impl BrowserView {
    /// What a press types here. Space opens the quick preview unless it continues a name.
    pub(in crate::ui) fn typed_query(&self, press: &KeyPress) -> Option<TypeToSearchQuery> {
        if press.is(SPACE) && self.state.typing.borrow().is_typing(Instant::now()) {
            return Some(TypeToSearchQuery::Character(' '));
        }
        let query = type_to_search_query(press);
        if query.is_none() && !press.is_modifier() {
            self.state.typing.borrow_mut().clear();
        }
        query
    }

    pub(in crate::ui) fn type_in_listing(&self, query: TypeToSearchQuery, typing: Typing) -> bool {
        let TypeToSearchQuery::Character(character) = query else {
            return typing != Typing::Off && self.show_filter();
        };
        match typing {
            Typing::Off => false,
            Typing::Filter => self.show_filter_with_query(&character.to_string()),
            Typing::Jump if self.is_filtering() => {
                self.show_filter_with_query(&character.to_string())
            }
            Typing::Jump => self.jump_or_filter(character),
        }
    }

    fn is_filtering(&self) -> bool {
        self.filter_target()
            .is_some_and(|target| !target.entry().text().is_empty())
    }

    fn jump_or_filter(&self, character: char) -> bool {
        let typed = self
            .state
            .typing
            .borrow_mut()
            .push(character, Instant::now())
            .to_owned();
        if self.jump_to(&typed) {
            return true;
        }
        self.state.typing.borrow_mut().clear();
        self.show_filter_with_query(&typed)
    }

    fn jump_to(&self, typed: &str) -> bool {
        let Some(depth) = self.focused_listing_depth() else {
            return false;
        };
        let Some(order) = self.displayed_order(depth) else {
            return false;
        };
        let current = self.cursor_index(depth, &order);
        let target = self
            .state
            .browser
            .with_column_entries(depth, |entries| {
                let names = order.iter().map(|&position| {
                    entries
                        .get(position)
                        .map_or("", |entry| entry.display_name.as_str())
                });
                jump_target(typed, names, current)
            })
            .flatten();
        let Some(index) = target else {
            return false;
        };
        if Some(index) != current {
            self.keyboard_navigation();
            self.state.browser.select(depth, order[index]);
        }
        true
    }
}
