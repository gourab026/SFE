// SPDX-License-Identifier: MIT

use std::{
    cell::Cell,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

use super::*;
use crate::{
    model::Location,
    ui::{
        browser::{BrowserView, PeekBehavior},
        browser_modes::BrowserMode,
        preferences::{PhotoView, PreferenceManager},
    },
};

const MARCH_2026: u64 = 1_773_576_000;
const JANUARY_2026: u64 = 1_768_478_400;
const DAY: u64 = 86_400;

fn pump_until(condition: impl Fn() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn widgets<T: IsA<gtk::Widget>>(root: &gtk::Widget) -> Vec<T> {
    let mut found: Vec<T> = root.downcast_ref::<T>().cloned().into_iter().collect();
    let mut child = root.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        found.extend(widgets(&widget));
    }
    found
}

fn write_dated(folder: &Path, name: &str, seconds: u64) {
    let file = std::fs::File::create(folder.join(name)).expect("file");
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        .expect("file date");
}

/// Icons grouped by date in a window of its own.
struct Shown {
    /// The shared settings last only while something holds them.
    _preferences: Rc<PreferenceManager>,
    view: BrowserView,
    window: gtk::Window,
    folder: Location,
}

impl Shown {
    fn open(folder: &Path) -> Self {
        let location = Location::local(folder);
        let preferences = PreferenceManager::shared();
        group(&location, true);
        let view = BrowserView::new(
            Rc::new(crate::adapters::LocalFileSource),
            PeekBehavior::default(),
        );
        view.set_operation_provider(Rc::new(crate::adapters::LocalOperationProvider));
        view.set_view_mode(BrowserMode::Icons);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&view.widget()));
        let window = gtk::Window::builder()
            .child(&overlay)
            .default_width(1000)
            .default_height(650)
            .build();
        window.present();
        view.browser().navigate(location.clone());
        let shown = Self {
            _preferences: preferences,
            view,
            window,
            folder: location,
        };
        pump_until(
            || {
                let snapshot = shown.view.browser().column_snapshot(0);
                snapshot.is_some_and(|snapshot| !snapshot.loading)
            },
            "the folder loads",
        );
        shown
    }

    /// The titles above the months, from the top.
    fn months(&self) -> Vec<String> {
        widgets::<gtk::Label>(self.window.upcast_ref())
            .into_iter()
            .filter(|label| label.has_css_class("date-heading-title") && label.is_mapped())
            .filter(|label| {
                let heading = label.parent();
                heading.is_some_and(|heading| !heading.has_css_class("sticky"))
            })
            .map(|label| label.text().to_string())
            .collect()
    }

    fn wait_for_months(&self, months: &[&str]) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.months() != months && Instant::now() < deadline {
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(self.months(), months);
    }

    fn select_all_in(&self, month: usize) {
        let buttons: Vec<_> = widgets::<gtk::Button>(self.window.upcast_ref())
            .into_iter()
            .filter(|button| button.has_css_class("date-heading-select"))
            .filter(|button| {
                let heading = button.parent();
                heading.is_some_and(|heading| !heading.has_css_class("sticky"))
            })
            .collect();
        buttons[month].emit_clicked();
    }

    fn grids(&self) -> Vec<gtk::GridView> {
        widgets::<gtk::GridView>(self.window.upcast_ref())
            .into_iter()
            .filter(|grid| grid.ancestor(gtk::Viewport::static_type()).is_some())
            .filter(|grid| grid.is_visible())
            .collect()
    }

    fn selected_in_grids(&self) -> u64 {
        self.grids()
            .iter()
            .filter_map(gtk::GridView::model)
            .map(|model| model.selection().size())
            .sum()
    }

    fn cursor(&self) -> String {
        self.view
            .browser()
            .focused_entry()
            .map(|entry| entry.display_name)
            .unwrap_or_default()
    }

    fn position_of(&self, name: &str) -> usize {
        self.view
            .browser()
            .with_column_entries(0, |entries| {
                entries.iter().position(|entry| entry.display_name == name)
            })
            .flatten()
            .expect("a listed entry")
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        PreferenceManager::shared().release_bindings_within(&self.view.widget());
        self.view.browser().clear_observer();
        self.window.destroy();
    }
}

fn group(folder: &Location, by_date: bool) {
    PreferenceManager::shared().set_photo_view(
        folder,
        PhotoView {
            by_date,
            subfolders: false,
        },
    );
}

fn two_months() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("folder");
    std::fs::create_dir(folder.path().join("album")).expect("subfolder");
    write_dated(folder.path(), "a-old.txt", JANUARY_2026);
    write_dated(folder.path(), "b-old.txt", JANUARY_2026 + DAY);
    write_dated(folder.path(), "c-new.txt", MARCH_2026);
    write_dated(folder.path(), "d-new.txt", MARCH_2026 + DAY);
    folder
}

#[test]
fn arrows_walk_through_the_months_from_the_newest_photo() {
    crate::test_support::gtk_test(
        "ui::browser_modes::date_groups::tests::arrows_walk_through_the_months_from_the_newest_photo",
        || {
            let folder = two_months();
            let shown = Shown::open(folder.path());
            shown.wait_for_months(&["March 2026", "January 2026"]);

            let browser = shown.view.browser();
            browser.select(0, shown.position_of("album"));
            pump_until(|| shown.view.item_view_has_focus(), "the listing has focus");
            let mut walked = vec![shown.cursor()];
            for _ in 0..4 {
                assert!(
                    shown
                        .view
                        .cross_date_group(gtk::DirectionType::Right, false)
                );
                walked.push(shown.cursor());
            }
            assert_eq!(
                walked,
                ["album", "d-new.txt", "c-new.txt", "b-old.txt", "a-old.txt"]
            );

            shown.view.cross_date_group(gtk::DirectionType::Left, true);
            assert_eq!(browser.selected_positions(0).len(), 2);
            assert_eq!(shown.selected_in_grids(), 2);

            group(&shown.folder, false);
            shown.wait_for_months(&[]);
            assert!(
                !shown
                    .view
                    .cross_date_group(gtk::DirectionType::Right, false),
                "one grid keeps GTK's own arrows"
            );
        },
    );
}

#[test]
fn select_all_adds_a_month_and_a_new_file_joins_its_own() {
    crate::test_support::gtk_test(
        "ui::browser_modes::date_groups::tests::select_all_adds_a_month_and_a_new_file_joins_its_own",
        || {
            let folder = two_months();
            let shown = Shown::open(folder.path());
            shown.wait_for_months(&["March 2026", "January 2026"]);
            let browser = shown.view.browser();
            shown.select_all_in(1);
            assert_eq!(
                browser.selected_positions(0).len(),
                2,
                "the folder selected as the listing loaded stays out"
            );
            browser.select(0, shown.position_of("c-new.txt"));

            shown.select_all_in(0);
            assert_eq!(browser.selected_positions(0).len(), 2);
            shown.select_all_in(1);
            assert_eq!(browser.selected_positions(0).len(), 4);
            assert_eq!(shown.selected_in_grids(), 4);

            write_dated(folder.path(), "e-between.txt", MARCH_2026 - 28 * DAY);
            shown.wait_for_months(&["March 2026", "February 2026", "January 2026"]);
            assert_eq!(browser.selected_positions(0).len(), 4);
            assert_eq!(shown.selected_in_grids(), 4);

            browser.select(0, shown.position_of("e-between.txt"));
            assert_eq!(shown.selected_in_grids(), 1);
        },
    );
}

#[test]
fn only_the_part_of_a_long_month_in_sight_has_cards() {
    crate::test_support::gtk_test(
        "ui::browser_modes::date_groups::tests::only_the_part_of_a_long_month_in_sight_has_cards",
        || {
            let folder = tempfile::tempdir().expect("folder");
            for number in 0..600 {
                let name = format!("{number:03}.txt");
                write_dated(folder.path(), &name, MARCH_2026 - number);
            }
            let shown = Shown::open(folder.path());
            shown.wait_for_months(&["March 2026"]);
            let browser = shown.view.browser();
            browser.select(0, shown.position_of("000.txt"));
            pump_until(|| shown.view.item_view_has_focus(), "the listing has focus");
            let with_cards = || {
                let grids = shown.grids();
                let filled = grids.iter().filter(|grid| grid.model().is_some()).count();
                (filled, grids.len())
            };
            pump_until(
                || {
                    let (filled, all) = with_cards();
                    filled > 0 && filled < all
                },
                "some grids wait without cards",
            );

            // A long folder arrives in parts, so the end moves until all are grouped.
            pump_until(
                || shown.view.jump_selection(1) && shown.cursor() == "599.txt",
                "End reaches the oldest photo",
            );
            // On a slow computer the months below it may still grow, so End is pressed again.
            let pressed = Cell::new(Instant::now());
            pump_until(
                || {
                    if pressed.get().elapsed() > Duration::from_millis(500) {
                        shown.view.jump_selection(1);
                        pressed.set(Instant::now());
                    }
                    let focused = gtk::prelude::GtkWindowExt::focus(&shown.window);
                    let bounds = focused.and_then(|card| card.compute_bounds(&shown.window));
                    bounds.is_some_and(|card| {
                        card.y() >= 0.0
                            && card.y() + card.height() <= shown.window.height() as f32
                            && card.height() > 1.0
                    })
                },
                "the last photo is in sight",
            );
        },
    );
}
