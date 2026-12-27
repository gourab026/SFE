// SPDX-License-Identifier: MIT

use super::{SidebarSection::*, next_after_step};
use crate::{
    test_support::gtk_test,
    ui::{
        preferences::PreferenceManager,
        window::{browser_for_window, build_sidebar},
    },
};

#[test]
fn a_step_passes_the_nearest_section_on_screen() {
    let shown = [Own(1), Pinned, Projects];
    for (section, down, next) in [
        (Own(1), true, Some(Some(Projects))),
        (Pinned, true, Some(None)),
        (Projects, true, None),
        (Projects, false, Some(Some(Pinned))),
        (Own(1), false, None),
        (Tags, false, None),
    ] {
        assert_eq!(next_after_step(&shown, section, down), next, "{section:?}");
    }
}

#[test]
fn a_moved_section_changes_place_in_every_sidebar_and_stays_there() {
    gtk_test(
        "ui::window::section_moves::tests::a_moved_section_changes_place_in_every_sidebar_and_stays_there",
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            let preferences = PreferenceManager::shared();
            preferences.edit_sidebar_sections(|sections| sections.0.clear());
            preferences.move_sidebar_section(Projects, Some(Tags));
            crate::test_support::save_pins(&[(
                crate::model::Location::local("/pinned/Work"),
                "Work".to_owned(),
            )]);
            let view = browser_for_window();
            let sidebars =
                [(), ()].map(|()| build_sidebar(view.clone(), preferences.clone(), false));
            for sidebar in &sidebars {
                sidebar.state.rebuild();
                assert_eq!(*sidebar.state.sections_built.borrow(), [Pinned, Devices]);
                assert!(!sidebar.state.can_move_section(Pinned, false));
            }

            sidebars[0].state.move_section(Devices, false);
            for sidebar in &sidebars {
                sidebar.state.rebuild();
                assert_eq!(*sidebar.state.sections_built.borrow(), [Devices, Pinned]);
                assert!(sidebar.state.can_move_section(Pinned, false));
            }
            view.browser().clear_observer();
            for sidebar in &sidebars {
                sidebar.disconnect();
            }
        },
    );
}
