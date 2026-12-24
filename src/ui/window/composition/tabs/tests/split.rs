// SPDX-License-Identifier: MIT

use std::path::Path;

use super::*;

/// Hands Escape to the window's key controllers, as GTK does, until one claims it.
fn press_escape(window: &gtk::ApplicationWindow) -> bool {
    let controllers = window.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|index| {
            controllers
                .item(index)
                .and_downcast::<gtk::EventControllerKey>()
        })
        .any(|keys| {
            keys.emit_by_name::<bool>(
                "key-pressed",
                &[&gdk::Key::Escape, &0u32, &gdk::ModifierType::empty()],
            )
        })
}

fn escape_abandons_a_rename(
    window: &gtk::ApplicationWindow,
    tabs: &TabWindow,
    folder: &Path,
    case: &str,
) {
    let browser = tabs.active_browser();
    wait_until(|| {
        browser
            .browser()
            .column_snapshot(0)
            .is_some_and(|column| !column.loading)
    });
    browser.browser().select(0, 0);
    browser.browser().focus_active();
    wait_until(|| {
        browser.item_view_has_focus()
            && find_widget(&browser.widget(), &|widget| {
                widget.is_mapped()
                    && widget
                        .downcast_ref::<gtk::Label>()
                        .is_some_and(|label| label.text() == "a.txt")
            })
            .is_some()
    });
    // Splitting lays both halves out again; the editor waits for an allocated row.
    wait_until_or(
        || browser.begin_rename(),
        || format!("{case}: the rename editor opens"),
    );
    let field = browser.active_rename_field().expect("rename field");
    field.set_text("renamed.txt");
    assert!(press_escape(window), "{case}: a dispatcher claims Escape");
    assert!(
        browser.active_rename_field().is_none(),
        "{case}: Escape closes the editor"
    );
    assert!(folder.join("a.txt").is_file(), "{case}");
    assert!(!folder.join("renamed.txt").exists(), "{case}");
}

#[test]
fn split_halves_keep_their_keyboard_commands() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::split_halves_keep_their_keyboard_commands",
        || {
            let folder = tempfile::tempdir().expect("split folder");
            std::fs::write(folder.path().join("a.txt"), b"split").expect("split file");
            let (window, tabs) = open();
            load(&tabs.active_browser(), Location::local(folder.path()));
            let first = tabs.active.get();
            escape_abandons_a_rename(&window, &tabs, folder.path(), "before the split");
            tabs.toggle_split();
            assert_ne!(tabs.active.get(), first, "the new half is active");
            escape_abandons_a_rename(&window, &tabs, folder.path(), "new half");
            tabs.select_pane(first);
            escape_abandons_a_rename(&window, &tabs, folder.path(), "clicked half");
            tabs.leave_split();
            escape_abandons_a_rename(&window, &tabs, folder.path(), "after the split");
            window.destroy();
        },
    );
}

#[test]
fn moving_tabs_in_and_out_of_split_keeps_their_previews() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::moving_tabs_in_and_out_of_split_keeps_their_previews",
        || {
            let folder = tempfile::tempdir().expect("split folder");
            std::fs::write(folder.path().join("a.txt"), b"split").expect("split file");
            let (window, tabs) = open();
            let browser = tabs.active_browser();
            load(&browser, Location::local(folder.path()));
            browser.browser().select(0, 0);
            let entry = browser
                .browser()
                .deletion_entries()
                .pop()
                .expect("selected file");
            let first = tabs.active.get();
            let preview = tabs
                .tabs
                .borrow()
                .iter()
                .find(|tab| tab.id == first)
                .map(|tab| tab.content.preview.clone())
                .expect("first tab's preview");
            preview.show(entry, Some(0));
            wait_until(|| preview.is_enabled());
            tabs.toggle_split();
            wait_until(|| tabs.active.get() != first);
            assert!(preview.is_enabled(), "entering split");
            tabs.leave_split();
            assert!(preview.is_enabled(), "leaving split");
            window.destroy();
        },
    );
}

#[test]
fn split_view_and_its_direction_return_with_the_saved_tabs() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::split_view_and_its_direction_return_with_the_saved_tabs",
        || {
            let root = tempfile::tempdir().expect("split session folder");
            let expected = Some(crate::ui::tabs_session::SessionSplit {
                start: 0,
                end: 1,
                stacked: true,
            });
            let saved_split = || {
                crate::storage::writer::settle();
                saved_session().and_then(|session| session.split)
            };
            let application = application();
            let (window, tabs) = open_in(&application);
            load(&tabs.active_browser(), Location::local(root.path()));
            tabs.toggle_split();
            tabs.flip_split();
            wait_until(|| saved_split() == expected);
            window.destroy();
            assert_eq!(
                saved_split(),
                expected,
                "closing the window keeps the split"
            );

            let (window, tabs) = open_in(&application);
            assert!(tabs.try_restore());
            let ids: Vec<u64> = tabs.tabs.borrow().iter().map(|tab| tab.id).collect();
            assert_eq!(tabs.session_split(&ids), expected);
            tabs.toggle_split();
            wait_until(|| saved_split().is_none());
            window.destroy();
        },
    );
}

#[test]
fn a_tab_dropped_on_an_edge_joins_the_tab_in_view_on_that_side() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::a_tab_dropped_on_an_edge_joins_the_tab_in_view_on_that_side",
        || {
            let (window, tabs) = open();
            let first = tabs.active.get();
            tabs.add(None);
            let second = tabs.active.get();
            tabs.select(first);
            tabs.snap(second, super::super::snap::Side::Left);
            let ends = |tabs: &TabWindow| {
                tabs.split
                    .borrow()
                    .as_ref()
                    .map(|split| (split.start, split.end, split.paned.orientation()))
            };
            assert_eq!(
                ends(&tabs),
                Some((second, first, gtk::Orientation::Horizontal))
            );
            tabs.select_pane(first);
            tabs.snap(second, super::super::snap::Side::Bottom);
            assert_eq!(
                ends(&tabs),
                Some((first, second, gtk::Orientation::Vertical)),
                "dropping again replaces the split"
            );
            window.destroy();
        },
    );
}

#[test]
fn compacting_the_sidebar_narrows_it_to_the_icon_rail() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::compacting_the_sidebar_narrows_it_to_the_icon_rail",
        || {
            let (window, tabs) = open();
            window.set_default_size(1200, 800);
            let pump = || {
                for _ in 0..200 {
                    gtk::glib::MainContext::default().iteration(false);
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            };
            pump();
            let tab = tabs.active_tab();
            tab.content.sidebar.state.set_compact(true);
            pump();
            let shell = tab.content.sidebar.widget.clone();
            let rail = crate::ui::window::sidebar_width::sidebar_rail_width();
            assert!(
                shell.width() <= rail + 2,
                "the rail is {} wide, expected about {rail}",
                shell.width()
            );
            window.destroy();
        },
    );
}

#[test]
fn split_halves_share_one_toolbar_that_follows_the_focused_half() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::split_halves_share_one_toolbar_that_follows_the_focused_half",
        || {
            let (window, tabs) = open();
            let toolbar_owners = || {
                tabs.tabs
                    .borrow()
                    .iter()
                    .filter(|tab| tab.content.header.search.is_mapped())
                    .map(|tab| tab.id)
                    .collect::<Vec<_>>()
            };
            let first = tabs.active.get();
            wait_until(|| toolbar_owners() == [first]);
            assert!(!window.is_action_enabled("compare-halves"));
            tabs.toggle_split();
            assert!(window.is_action_enabled("compare-halves"));
            let second = tabs.active.get();
            wait_until(|| toolbar_owners() == [second]);
            tabs.select_pane(first);
            wait_until(|| toolbar_owners() == [first]);
            tabs.active_tab().content.header.split.emit_clicked();
            assert!(
                tabs.split.borrow().is_none(),
                "the shared button closes the split"
            );
            assert!(!window.is_action_enabled("compare-halves"));
            wait_until(|| toolbar_owners() == [first]);
            tabs.select_pane(second);
            wait_until(|| toolbar_owners() == [second]);
            window.destroy();
        },
    );
}

#[test]
fn commands_for_a_split_can_only_run_while_the_view_is_split() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::commands_for_a_split_can_only_run_while_the_view_is_split",
        || {
            let (window, _tabs) = open();
            let enabled = |name: &str| window.is_action_enabled(name);
            assert!(!enabled("split-copy"));
            assert!(!enabled("next-tab"));
            gio::prelude::ActionGroupExt::activate_action(&window, "split-view", None);
            for name in ["split-direction", "split-copy", "split-move", "next-tab"] {
                assert!(enabled(name), "{name}");
            }
            gio::prelude::ActionGroupExt::activate_action(&window, "split-view", None);
            assert!(!enabled("split-copy"));
            assert!(enabled("next-tab"), "both halves stay as tabs");
            window.destroy();
        },
    );
}
