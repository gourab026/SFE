// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_desktop_is_found_among_the_names_it_goes_by() {
    let gnome = Desktop::Settings("org.gnome.desktop.background");
    for (current, expected) in [
        ("XFCE", Some(Desktop::Xfce)),
        ("ubuntu:GNOME", Some(gnome)),
        ("Budgie:GNOME", Some(gnome)),
        ("KDE", Some(Desktop::Plasma)),
        ("MATE", Some(Desktop::Mate)),
        (
            "X-Cinnamon",
            Some(Desktop::Settings("org.cinnamon.desktop.background")),
        ),
        ("Hyprland", None),
        ("", None),
    ] {
        assert_eq!(desktop(current), expected, "{current:?}");
    }
}

#[test]
fn every_monitor_and_workspace_of_xfce_is_found() {
    let listed = "/backdrop/screen0/monitorHDMI-1/workspace0/color-style\n\
                  /backdrop/screen0/monitorHDMI-1/workspace0/last-image\n\
                  /backdrop/screen0/monitoreDP-1/workspace3/last-image\n\
                  /backdrop/screen0/monitoreDP-1/workspace3/last-image-style\n\
                  /last/last-image\n";
    assert_eq!(
        pictures_in(listed),
        [
            "/backdrop/screen0/monitorHDMI-1/workspace0/last-image",
            "/backdrop/screen0/monitoreDP-1/workspace3/last-image",
        ]
    );
}

#[test]
fn a_missing_settings_schema_is_an_error_and_not_the_end() {
    assert_eq!(
        set_settings("org.example.missing", &["picture-uri"], "file:///a.png"),
        Err(FAILED.to_owned())
    );
}
