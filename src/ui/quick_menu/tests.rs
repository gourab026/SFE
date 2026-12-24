// SPDX-License-Identifier: MIT

use gtk::gdk::{Key, ModifierType};

use super::*;
use crate::test_support::{
    commit_text, gtk_test, present_window,
    widgets::{descendants_of, settle_until},
};

fn plain(label: &str) -> Row {
    Row::command(label, || {})
}

fn labels(sections: &[Section]) -> Vec<&str> {
    sections
        .iter()
        .flat_map(|section| &section.rows)
        .map(|row| row.label.as_str())
        .collect()
}

#[test]
fn a_match_at_the_start_of_the_label_comes_first_and_ties_keep_their_order() {
    let rows = vec![
        plain("Show hidden files").aliases("rename"),
        plain("Bulk rename"),
        plain("Rename"),
        plain("Trash"),
    ];
    let found = matching([Section::new("Actions", rows)], "rename", 5);
    assert_eq!(
        labels(&found),
        ["Rename", "Bulk rename", "Show hidden files"]
    );

    let twins = vec![
        plain("Copy path").detail("one"),
        plain("Copy path").detail("two"),
    ];
    let found = matching([Section::untitled(twins)], "copy", 5);
    let details: Vec<_> = found[0]
        .rows
        .iter()
        .map(|row| row.detail.as_str())
        .collect();
    assert_eq!(details, ["one", "two"]);
}

#[test]
fn a_text_without_letters_or_digits_finds_nothing() {
    assert!(matching([Section::untitled(vec![plain("Copy")])], "!", 5).is_empty());
}

#[test]
fn a_submenu_finds_its_rows_but_the_selected_name_finds_no_command() {
    let row = |label: &str, kind| MenuRow {
        label: label.to_owned(),
        icon: None,
        keys: String::new(),
        danger: false,
        kind,
    };
    let command = |label: &str| row(label, menu_rows::MenuRowKind::Command(Rc::new(|| {})));
    let submenu = menu_rows::MenuRowKind::Submenu(vec![command("Drive root")]);
    let rows = flat_from_menu(
        vec![command("Rename"), row("Send to…", submenu)],
        "holiday.png",
    );
    let find = |query| matching([Section::untitled(rows.clone())], query, 5);
    assert_eq!(labels(&find("send")), ["Drive root"]);
    assert!(find("holiday").is_empty());
}

#[test]
fn each_kind_keeps_its_own_limit_and_a_kind_without_matches_is_left_out() {
    let many = (0..9)
        .map(|index| plain(&format!("Copy {index}")))
        .collect();
    let found = matching(
        [
            Section::new("Actions", many),
            Section::new("Places", vec![plain("Home")]),
            Section::new("Settings", vec![plain("Copy one at a time")]),
        ],
        "copy",
        RESULTS_PER_KIND,
    );
    let sizes: Vec<_> = found
        .iter()
        .map(|section| (section.heading.as_deref(), section.rows.len()))
        .collect();
    assert_eq!(sizes, [(Some("Actions"), 5), (Some("Settings"), 1)]);
}

#[test]
fn the_letters_of_every_typed_word_are_marked_once() {
    let marked = |label: &'static str, query: &str| -> Vec<&str> {
        model::matched_ranges(label, query)
            .into_iter()
            .map(|(start, end)| &label[start..end])
            .collect()
    };
    assert_eq!(marked("Show hidden files", "HID fil"), ["hid", "fil"]);
    assert_eq!(marked("Überblick", "über"), ["Über"]);
    assert_eq!(marked("Unsorted sort", "sort"), ["sort"]);
    assert_eq!(model::matched_ranges("Unsorted sort", "sort"), [(9, 13)]);
    assert_eq!(marked("Rename", "ren rena"), ["Rena"]);
    assert!(marked("Rename", "xyz").is_empty());
}

struct Fixture {
    window: gtk::Window,
    menu: QuickMenu,
    /// What ran, in order; a command notes whether the panel was still open.
    ran: Rc<RefCell<Vec<String>>>,
}

/// A panel with one command, one switch and a level that holds a second level.
fn fixture() -> Fixture {
    let ran: Rc<RefCell<Vec<String>>> = Rc::default();
    let on = Rc::new(Cell::new(false));
    let shown: Rc<RefCell<Option<QuickMenu>>> = Rc::default();
    let (log, open) = (ran.clone(), Rc::downgrade(&shown));
    let first = move || {
        let (log, open) = (log.clone(), open.clone());
        let command = Row::command("Rename", move || {
            let visible = open
                .upgrade()
                .and_then(|menu| menu.borrow().as_ref().map(QuickMenu::is_visible));
            log.borrow_mut().push(format!("rename, open: {visible:?}"));
        });
        let (value, flipped) = (on.get(), on.clone());
        let switch = Row {
            value: Some(value.to_string()),
            ..Row::new(
                "Folders first",
                RowRun::Change(Rc::new(move || flipped.set(!value))),
            )
        };
        let level = Level::new("Settings", "Find a setting", || {
            let themes = Level::new("Theme", "Find a value", || {
                let ticked = |label: &str, current| Row {
                    ticked: Some(current),
                    ..plain(label)
                };
                vec![Section::untitled(vec![
                    ticked("Nord", false),
                    ticked("Tide", true),
                ])]
            });
            vec![Section::untitled(vec![
                plain("Text size"),
                Row::new("Theme", RowRun::Open(themes)),
            ])]
        });
        vec![Section::untitled(vec![
            command,
            switch,
            Row::new("Settings", RowRun::Open(level)),
        ])]
    };
    let first: Sections = Rc::new(first);
    let searched = ran.clone();
    let menu = QuickMenu::new(Host {
        read: Box::new(move |_| Contents {
            first: first.clone(),
            all: first.clone(),
        }),
        open_file: Rc::new(|_| {}),
        search_files: Rc::new(move |text| searched.borrow_mut().push(format!("search {text}"))),
        dismissed: Box::new(|| {}),
    });
    shown.replace(Some(menu.clone()));
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&gtk::Button::with_label("Files")));
    overlay.add_overlay(&menu.widget());
    let window = gtk::Window::builder()
        .child(&overlay)
        .default_width(900)
        .default_height(700)
        .build();
    // The rows only know the menu weakly; the window keeps it.
    window.connect_destroy(move |_| {
        shown.take();
    });
    present_window(&window);
    menu.show();
    Fixture { window, menu, ran }
}

impl Fixture {
    fn press(&self, key: Key) -> bool {
        let controllers = self.menu.state.widgets.layer.observe_controllers();
        (0..controllers.n_items())
            .filter_map(|index| {
                controllers
                    .item(index)
                    .and_downcast::<gtk::EventControllerKey>()
            })
            .any(|keys| {
                keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &ModifierType::empty()])
            })
    }

    fn type_text(&self, text: &str) {
        commit_text(&self.menu.state.widgets.field, text);
    }

    fn rows(&self) -> Vec<String> {
        descendants_of::<gtk::Label>(self.menu.state.widgets.list.upcast_ref())
            .into_iter()
            .filter(|label| label.has_css_class("quick-menu-label"))
            .map(|label| label.text().into())
            .collect()
    }

    fn selected(&self) -> String {
        self.menu.state.selected().expect("a selected row").label
    }

    fn path(&self) -> Option<String> {
        let path = &self.menu.state.widgets.path;
        path.is_visible().then(|| path.text().into())
    }
}

#[test]
fn levels_open_with_right_and_go_back_to_what_was_typed() {
    gtk_test(
        "ui::quick_menu::tests::levels_open_with_right_and_go_back_to_what_was_typed",
        || {
            let fixture = fixture();
            assert_eq!(fixture.rows(), ["Rename", "Folders first", "Settings"]);
            assert!(!fixture.press(Key::Right), "a command has nothing inside");
            assert!(!fixture.press(Key::Left), "the first level has no parent");

            fixture.type_text("settings");
            assert_eq!(fixture.selected(), "Settings");
            assert!(fixture.press(Key::Right));
            assert_eq!(fixture.path().as_deref(), Some("Settings /"));
            assert_eq!(fixture.rows(), ["Text size", "Theme"]);

            assert!(fixture.press(Key::Down));
            assert!(fixture.press(Key::Return));
            assert_eq!(fixture.path().as_deref(), Some("Settings / Theme /"));
            assert_eq!(fixture.selected(), "Tide", "the current value is chosen");

            assert!(fixture.press(Key::BackSpace));
            assert_eq!(fixture.selected(), "Theme");
            fixture.type_text("t");
            assert!(!fixture.press(Key::BackSpace), "it deletes the letter");
            assert!(!fixture.press(Key::Left), "it moves the caret");
            fixture.menu.state.widgets.field.set_text("");
            assert!(fixture.press(Key::Left));
            assert_eq!(fixture.path(), None);
            assert_eq!(fixture.menu.state.widgets.field.text(), "settings");

            assert!(fixture.press(Key::Right));
            assert!(fixture.press(Key::Escape));
            settle_until(|| !fixture.menu.is_visible());
            assert!(!fixture.menu.is_visible(), "Escape closes any level");
            assert!(fixture.ran.borrow().is_empty());
            fixture.window.destroy();
        },
    );
}

#[test]
fn a_switch_keeps_the_panel_open_and_a_command_runs_once_it_is_gone() {
    gtk_test(
        "ui::quick_menu::tests::a_switch_keeps_the_panel_open_and_a_command_runs_once_it_is_gone",
        || {
            let fixture = fixture();
            assert!(fixture.press(Key::Down));
            assert!(fixture.press(Key::Return));
            let value = || fixture.menu.state.selected().and_then(|row| row.value);
            settle_until(|| value().as_deref() == Some("true"));
            assert_eq!(value().as_deref(), Some("true"));
            assert_eq!(fixture.selected(), "Folders first");
            assert!(fixture.menu.is_visible());

            assert!(fixture.press(Key::Up));
            assert!(fixture.press(Key::Return));
            settle_until(|| !fixture.ran.borrow().is_empty());
            assert_eq!(*fixture.ran.borrow(), ["rename, open: Some(false)"]);
            fixture.window.destroy();
        },
    );
}

#[test]
fn the_last_row_hands_the_typed_text_to_the_search_for_files() {
    gtk_test(
        "ui::quick_menu::tests::the_last_row_hands_the_typed_text_to_the_search_for_files",
        || {
            let fixture = fixture();
            fixture.type_text("zzqx");
            assert_eq!(fixture.rows().len(), 1);
            assert!(fixture.press(Key::Return));
            settle_until(|| !fixture.ran.borrow().is_empty());
            assert_eq!(*fixture.ran.borrow(), ["search zzqx"]);

            fixture.menu.show();
            assert_eq!(fixture.menu.state.widgets.field.text(), "");
            assert_eq!(fixture.rows().len(), 3);
            fixture.window.destroy();
        },
    );
}
