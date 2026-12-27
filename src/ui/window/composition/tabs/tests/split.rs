// SPDX-License-Identifier: MIT

use std::path::Path;

use super::super::{panes::PaneLayout, snap::Side};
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
                ..Default::default()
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
            tabs.snap(second, Side::Left);
            let ends = |tabs: &TabWindow| {
                tabs.split
                    .borrow()
                    .as_ref()
                    .map(|split| (split.panes.clone(), split.layout()))
            };
            assert_eq!(
                ends(&tabs),
                Some((vec![second, first], PaneLayout::SideBySide))
            );
            tabs.select_pane(first);
            tabs.snap(second, Side::Bottom);
            assert_eq!(
                ends(&tabs),
                Some((vec![first, second], PaneLayout::Stacked)),
                "dropping again replaces the split"
            );
            window.destroy();
        },
    );
}

#[test]
fn a_dropped_folder_opens_in_a_tab_beside_the_one_in_view() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::a_dropped_folder_opens_in_a_tab_beside_the_one_in_view",
        || {
            let folder = tempfile::tempdir().expect("dragged folder");
            let dragged = Location::local(folder.path());
            let (window, tabs) = open();
            let first = tabs.active.get();
            for (side, layout, leads) in [
                (Side::Right, PaneLayout::SideBySide, false),
                (Side::Top, PaneLayout::Stacked, true),
            ] {
                tabs.select_pane(first);
                tabs.open_beside(&dragged, side, tabs.active.get());
                let opened = tabs.active.get();
                assert_ne!(opened, first, "{side:?} opens a new tab");
                let panes = if leads {
                    vec![opened, first]
                } else {
                    vec![first, opened]
                };
                assert_eq!(shown(&tabs), (layout, panes), "{side:?}");
                wait_until(|| tabs.active_tab().location().as_ref() == Some(&dragged));
            }
            assert_eq!(tabs.tabs.borrow().len(), 3, "a replaced pane stays a tab");

            let other = tabs.active.get();
            tabs.select_pane(first);
            tabs.open_beside(&dragged, Side::Bottom, other);
            assert_eq!(
                shown(&tabs),
                (PaneLayout::Stacked, vec![other, tabs.active.get()]),
                "the pane it was dropped on stays, though another was active"
            );
            window.destroy();
        },
    );
}

#[test]
fn a_folder_dropped_on_one_of_four_panes_takes_its_place() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::a_folder_dropped_on_one_of_four_panes_takes_its_place",
        || {
            let folder = tempfile::tempdir().expect("pane folder");
            let (window, tabs) = open_wide(folder.path());
            tabs.set_layout(PaneLayout::Four);
            let panes = tabs.shown_panes();
            tabs.open_in_pane(&Location::local(folder.path()), panes[2]);
            let opened = tabs.active.get();
            assert_eq!(
                shown(&tabs),
                (PaneLayout::Four, vec![panes[0], panes[1], opened, panes[3]])
            );
            assert_eq!(tabs.tabs.borrow().len(), 5, "the replaced pane stays a tab");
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
            tabs.set_layout(PaneLayout::One);
            assert!(tabs.split.borrow().is_none());
            assert!(!window.is_action_enabled("compare-halves"));
            wait_until(|| toolbar_owners() == [first]);
            tabs.select_pane(second);
            wait_until(|| toolbar_owners() == [second]);
            window.destroy();
        },
    );
}

/// A window with room for four panes, whose first tab shows `folder`.
fn open_wide(folder: &Path) -> (gtk::ApplicationWindow, Rc<TabWindow>) {
    open_wide_in(&application(), folder)
}

fn open_wide_in(
    application: &gtk::Application,
    folder: &Path,
) -> (gtk::ApplicationWindow, Rc<TabWindow>) {
    let (window, tabs) = open_in(application);
    window.set_default_size(1400, 900);
    load(&tabs.active_browser(), Location::local(folder));
    wait_until(|| tabs.stack.width() >= 1000 && tabs.stack.height() >= 600);
    (window, tabs)
}

fn shown(tabs: &TabWindow) -> (PaneLayout, Vec<u64>) {
    (tabs.layout(), tabs.shown_panes())
}

#[test]
fn four_panes_show_the_open_tabs_and_give_them_back() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::four_panes_show_the_open_tabs_and_give_them_back",
        || {
            let folder = tempfile::tempdir().expect("pane folder");
            let (window, tabs) = open_wide(folder.path());
            let first = tabs.active.get();
            tabs.add(Some(Location::local(folder.path())));
            let second = tabs.active.get();
            tabs.select(first);

            tabs.set_layout(PaneLayout::Four);
            let (layout, panes) = shown(&tabs);
            assert_eq!(layout, PaneLayout::Four);
            assert_eq!(
                panes[..2],
                [first, second],
                "open tabs come before new ones"
            );
            assert_eq!(tabs.tabs.borrow().len(), 4);
            assert_eq!(tabs.active.get(), first);
            assert!(!window.is_action_enabled("compare-halves"));
            wait_until(|| {
                tabs.tabs
                    .borrow()
                    .iter()
                    .all(|tab| tab.content.overlay.is_mapped())
            });

            tabs.select_pane(panes[3]);
            let sidebars = || {
                tabs.tabs
                    .borrow()
                    .iter()
                    .filter(|tab| tab.content.sidebar.widget.parent().is_some())
                    .map(|tab| tab.id)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                sidebars(),
                [panes[3]],
                "only the active pane's sidebar shows"
            );

            tabs.set_layout(PaneLayout::Stacked);
            assert_eq!(
                shown(&tabs),
                (PaneLayout::Stacked, vec![panes[1], panes[3]])
            );
            tabs.set_layout(PaneLayout::One);
            assert_eq!(shown(&tabs), (PaneLayout::One, vec![panes[3]]));
            assert_eq!(tabs.tabs.borrow().len(), 4, "every pane is a tab again");
            assert_eq!(sidebars(), panes, "each tab has its own sidebar back");
            window.destroy();
        },
    );
}

#[test]
fn closing_one_of_four_panes_leaves_two() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::closing_one_of_four_panes_leaves_two",
        || {
            let folder = tempfile::tempdir().expect("pane folder");
            let (window, tabs) = open_wide(folder.path());
            tabs.set_layout(PaneLayout::Four);
            let panes = tabs.shown_panes();
            wait_until(|| {
                tabs.tabs
                    .borrow()
                    .iter()
                    .all(|tab| tab.location().is_some())
            });
            tabs.close(panes[0]);
            assert_eq!(
                shown(&tabs),
                (PaneLayout::SideBySide, vec![panes[2], panes[3]])
            );
            assert_eq!(tabs.active.get(), panes[2]);
            assert_eq!(tabs.tabs.borrow().len(), 3);
            window.destroy();
        },
    );
}

#[test]
fn four_panes_return_with_the_session_and_a_dropped_tab_takes_a_place() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::four_panes_return_with_the_session_and_a_dropped_tab_takes_a_place",
        || {
            let folder = tempfile::tempdir().expect("pane folder");
            let application = application();
            let (window, tabs) = open_wide_in(&application, folder.path());
            tabs.set_layout(PaneLayout::Four);
            let panes = tabs.shown_panes();
            tabs.place_in_pane(panes[0], panes[3]);
            let swapped = vec![panes[3], panes[1], panes[2], panes[0]];
            assert_eq!(shown(&tabs), (PaneLayout::Four, swapped));
            wait_until(|| {
                crate::storage::writer::settle();
                saved_session()
                    .and_then(|session| session.split)
                    .is_some_and(|split| split.below == Some([2, 0]))
            });
            window.destroy();

            let (window, tabs) = open_in(&application);
            window.set_default_size(1400, 900);
            assert!(tabs.try_restore());
            let ids: Vec<u64> = tabs.tabs.borrow().iter().map(|tab| tab.id).collect();
            assert_eq!(
                shown(&tabs),
                (PaneLayout::Four, vec![ids[3], ids[1], ids[2], ids[0]])
            );
            window.destroy();
        },
    );
}

#[test]
fn previews_stay_closed_with_four_panes_and_return_afterwards() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::previews_stay_closed_with_four_panes_and_return_afterwards",
        || {
            let folder = tempfile::tempdir().expect("pane folder");
            std::fs::write(folder.path().join("a.txt"), b"pane").expect("pane file");
            let (window, tabs) = open_wide(folder.path());
            let browser = tabs.active_browser();
            wait_until(|| {
                browser
                    .browser()
                    .column_snapshot(0)
                    .is_some_and(|column| !column.loading)
            });
            browser.browser().select(0, 0);
            let entry = browser
                .browser()
                .deletion_entries()
                .pop()
                .expect("selected file");
            let preview = tabs.active_tab().content.preview.clone();
            preview.show(entry.clone(), Some(0));
            assert!(preview.is_enabled());

            tabs.set_layout(PaneLayout::Four);
            assert!(!preview.is_enabled(), "four panes close it");
            preview.show(entry, Some(0));
            assert!(!preview.is_enabled(), "and keep it closed");
            tabs.set_layout(PaneLayout::One);
            assert!(preview.is_enabled(), "it returns with the room for it");
            window.destroy();
        },
    );
}

#[test]
fn a_small_window_says_why_it_does_not_offer_four_panes() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::a_small_window_says_why_it_does_not_offer_four_panes",
        || {
            let (window, tabs) = open();
            window.set_default_size(500, 400);
            wait_until(|| tabs.stack.width() > 0);
            let rows = super::super::layout_choice::LayoutRows::new();
            rows.sync(&tabs);
            assert!(!rows.row(PaneLayout::Four).is_sensitive());
            assert!(rows.row(PaneLayout::Stacked).is_sensitive());
            let reason = crate::i18n::tr("This window is too small for four panes");
            assert!(rows.widgets().iter().any(|widget| {
                widget.get_visible()
                    && widget
                        .downcast_ref::<gtk::Label>()
                        .is_some_and(|label| label.text() == reason)
            }));
            tabs.set_layout(PaneLayout::Four);
            assert_eq!(tabs.layout(), PaneLayout::One);
            window.destroy();
        },
    );
}

#[test]
fn a_pane_names_the_others_with_their_place_and_copies_into_them() {
    gtk_test(
        "ui::window::composition::tabs::tests::split::a_pane_names_the_others_with_their_place_and_copies_into_them",
        || {
            let root = tempfile::tempdir().expect("pane folders");
            let [from, to] = ["From", "To"].map(|name| root.path().join(name));
            for folder in [&from, &to] {
                std::fs::create_dir(folder).expect("pane folder");
            }
            std::fs::write(from.join("note.txt"), b"pane").expect("pane file");
            let (window, tabs) = open_wide(&from);
            let source = tabs.active.get();
            tabs.set_layout(PaneLayout::Four);
            let panes = tabs.shown_panes();
            let lower = tabs.tabs.borrow()[3].content.browser.clone();
            load(&lower, Location::local(&to));
            let named = || {
                tabs.pane_targets(source)
                    .iter()
                    .map(|target| (target.id, target.folder.clone(), target.place))
                    .collect::<Vec<_>>()
            };
            wait_until(|| {
                named()
                    == [
                        (panes[1], "From".to_owned(), "top right"),
                        (panes[2], "From".to_owned(), "bottom left"),
                        (panes[3], "To".to_owned(), "bottom right"),
                    ]
            });
            let browser = tabs.active_browser();
            browser.browser().select(0, 0);
            let entries = browser.browser().deletion_entries();
            tabs.send_to_pane((source, panes[3]), entries, false);
            wait_until(|| to.join("note.txt").is_file());
            assert!(from.join("note.txt").is_file());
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
