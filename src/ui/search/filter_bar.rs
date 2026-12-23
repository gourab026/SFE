// SPDX-License-Identifier: MIT

//! The type, date and size menus under the search field.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use crate::i18n::tr;
use crate::services::{DateFilter, KindFilter, SearchFilters, SearchPhrases, SizeFilter};

const MB: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Facet {
    Kind,
    Changed,
    Size,
}

impl Facet {
    const ALL: [Self; 3] = [Self::Kind, Self::Changed, Self::Size];

    const fn name(self) -> &'static str {
        match self {
            Self::Kind => "Type",
            Self::Changed => "Changed",
            Self::Size => "Size",
        }
    }

    const fn any(self) -> &'static str {
        match self {
            Self::Kind => "Any type",
            Self::Changed => "Any time",
            Self::Size => "Any size",
        }
    }

    /// The part of `filters` this menu is about.
    fn of(self, filters: &SearchFilters) -> SearchFilters {
        let mut part = SearchFilters::default();
        self.copy(filters, &mut part);
        part
    }

    pub(super) fn copy(self, from: &SearchFilters, to: &mut SearchFilters) {
        match self {
            Self::Kind => to.kinds.clone_from(&from.kinds),
            Self::Changed => to.changed = from.changed,
            Self::Size => to.size = from.size,
        }
    }

    /// The menu's choices, "any" first.
    fn choices(self) -> Vec<SearchFilters> {
        let dates = [
            DateFilter::Today,
            DateFilter::Yesterday,
            DateFilter::Days(7),
            DateFilter::Days(30),
            DateFilter::ThisYear,
            DateFilter::LastYear,
        ];
        let sizes = [
            SizeFilter::under(MB),
            SizeFilter::over(MB),
            SizeFilter::over(10 * MB),
            SizeFilter::over(100 * MB),
            SizeFilter::over(1_000 * MB),
        ];
        let mut choices = vec![SearchFilters::default()];
        match self {
            Self::Kind => choices.extend(KindFilter::ALL.map(|kind| SearchFilters {
                kinds: vec![kind],
                ..SearchFilters::default()
            })),
            Self::Changed => choices.extend(dates.map(|date| SearchFilters {
                changed: Some(date),
                ..SearchFilters::default()
            })),
            Self::Size => choices.extend(sizes.map(|size| SearchFilters {
                size: Some(size),
                ..SearchFilters::default()
            })),
        }
        choices
    }
}

/// Words for what `filters` ask, such as "PDF · Last 7 days".
pub(super) fn describe(filters: &SearchFilters) -> String {
    let kinds = filters.kinds.iter().map(|kind| tr(kind_label(*kind)));
    let kinds = (!filters.kinds.is_empty()).then(|| kinds.collect::<Vec<_>>().join(", "));
    [
        kinds,
        filters.changed.map(date_label),
        filters.size.map(size_label),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

const fn kind_label(kind: KindFilter) -> &'static str {
    match kind {
        KindFilter::Folders => "FOLDERS",
        KindFilter::Images => "Pictures",
        KindFilter::Videos => "Videos",
        KindFilter::Audio => "Audio",
        KindFilter::Documents => "Documents",
        KindFilter::Pdf => "PDF files",
        KindFilter::Spreadsheets => "Spreadsheets",
        KindFilter::Presentations => "Presentations",
        KindFilter::Archives => "Archives",
        KindFilter::Code => "Code",
    }
}

fn date_label(date: DateFilter) -> String {
    match date {
        DateFilter::Today => tr("Today"),
        DateFilter::Yesterday => tr("Yesterday"),
        DateFilter::Days(days) => crate::i18n::count_u64("last_days", u64::from(days)),
        DateFilter::ThisYear => tr("This year"),
        DateFilter::LastYear => tr("Last year"),
    }
}

fn size_label(size: SizeFilter) -> String {
    let over = size.min.map(|bytes| {
        rust_i18n::t!("Over %{size}", size = crate::i18n::file_size(bytes)).into_owned()
    });
    let under = size.max.map(|bytes| {
        rust_i18n::t!("Under %{size}", size = crate::i18n::file_size(bytes)).into_owned()
    });
    over.into_iter().chain(under).collect::<Vec<_>>().join(", ")
}

/// The filter words of the current language and of English.
pub(super) fn phrases() -> SearchPhrases {
    SearchPhrases::new(|key| [tr(key), rust_i18n::t!(key, locale = "en").into_owned()])
}

struct FacetMenu {
    facet: Facet,
    button: gtk::MenuButton,
    checks: Vec<(SearchFilters, gtk::Image)>,
}

type Choose = Rc<dyn Fn(Facet, &SearchFilters)>;

pub(super) struct FilterBar {
    pub(super) root: gtk::Box,
    pub(super) save: gtk::Button,
    menus: Vec<FacetMenu>,
    choose: Rc<RefCell<Option<Choose>>>,
}

impl FilterBar {
    pub(super) fn build() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        root.add_css_class("search-filter-bar");
        let choose = Rc::default();
        let menus: Vec<_> = Facet::ALL
            .into_iter()
            .map(|facet| FacetMenu::build(facet, &choose))
            .collect();
        for menu in &menus {
            root.append(&menu.button);
        }
        let save = gtk::Button::with_label(&tr("Save search"));
        save.add_css_class("search-save");
        save.set_hexpand(true);
        save.set_halign(gtk::Align::End);
        save.set_visible(false);
        root.append(&save);
        Self {
            root,
            save,
            menus,
            choose,
        }
    }

    pub(super) fn connect_choose(&self, choose: impl Fn(Facet, &SearchFilters) + 'static) {
        self.choose.replace(Some(Rc::new(choose)));
    }

    pub(super) fn show(&self, filters: &SearchFilters) {
        for menu in &self.menus {
            menu.show(filters);
        }
    }

    pub(super) fn menu_is_open(&self) -> bool {
        self.menus.iter().any(|menu| {
            menu.button
                .popover()
                .is_some_and(|popover| popover.is_visible())
        })
    }

    #[cfg(test)]
    pub(super) fn labels(&self) -> Vec<String> {
        self.menus
            .iter()
            .filter_map(|menu| menu.button.label())
            .map(|label| label.to_string())
            .collect()
    }
}

impl FacetMenu {
    fn build(facet: Facet, choose: &Rc<RefCell<Option<Choose>>>) -> Self {
        let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
        menu.add_css_class("column-menu");
        let popover = gtk::Popover::builder()
            .child(&menu)
            .has_arrow(false)
            .build();
        popover.add_css_class("column-popover");
        let button = gtk::MenuButton::builder()
            .popover(&popover)
            .always_show_arrow(true)
            .label(tr(facet.any()))
            .build();
        button.add_css_class("search-filter");
        crate::ui::accessibility::set_label(&button, &tr(facet.name()));
        let checks = facet
            .choices()
            .into_iter()
            .map(|choice| {
                let label = if choice.is_empty() {
                    tr(facet.any())
                } else {
                    describe(&choice)
                };
                let (option, check) = crate::ui::controls::menu_option(&label, choice.is_empty());
                let choose = choose.clone();
                let popover = popover.downgrade();
                let chosen = choice.clone();
                option.connect_clicked(move |_| {
                    if let Some(popover) = popover.upgrade() {
                        popover.popdown();
                    }
                    let choose = choose.borrow().clone();
                    if let Some(choose) = choose {
                        choose(facet, &chosen);
                    }
                });
                menu.append(&option);
                (choice, check)
            })
            .collect();
        Self {
            facet,
            button,
            checks,
        }
    }

    fn show(&self, filters: &SearchFilters) {
        let part = self.facet.of(filters);
        let label = if part.is_empty() {
            self.button.remove_css_class("active-filter");
            tr(self.facet.any())
        } else {
            self.button.add_css_class("active-filter");
            describe(&part)
        };
        self.button.set_label(&label);
        crate::ui::accessibility::set_description(&self.button, Some(&label));
        for (choice, check) in &self.checks {
            check.set_visible(*choice == part);
        }
    }
}
