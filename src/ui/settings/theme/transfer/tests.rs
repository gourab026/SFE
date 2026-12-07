// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn export_names_stay_inside_the_chosen_folder() {
    for (name, file) in [
        ("SFE Tide", "sfe-tide.toml"),
        ("../../etc/passwd", "etc-passwd.toml"),
        ("Night / Day", "night-day.toml"),
        ("Kanagawa 龍", "kanagawa-龍.toml"),
        ("", "theme.toml"),
        ("///", "theme.toml"),
    ] {
        assert_eq!(export_file_name(name), file, "{name}");
    }
}
