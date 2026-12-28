// SPDX-License-Identifier: MIT

//! Sets a picture as the wallpaper, in the way each desktop wants to be told.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use gio::prelude::*;

use strata_fs::child_environment;

use crate::trusted_command;

const XFCE_CHANNEL: &str = "xfce4-desktop";
const FAILED: &str = "The desktop did not accept the new wallpaper";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Desktop {
    /// Keeps the wallpaper in GSettings, as an address.
    Settings(&'static str),
    /// Keeps it in GSettings, as a path.
    Mate,
    Xfce,
    Plasma,
}

/// `current` is `XDG_CURRENT_DESKTOP`: names from the most to the least specific.
fn desktop(current: &str) -> Option<Desktop> {
    current
        .split(':')
        .find_map(|name| match name.to_ascii_lowercase().as_str() {
            "gnome" | "unity" | "budgie" | "pantheon" => {
                Some(Desktop::Settings("org.gnome.desktop.background"))
            }
            "x-cinnamon" | "cinnamon" => Some(Desktop::Settings("org.cinnamon.desktop.background")),
            "mate" => Some(Desktop::Mate),
            "xfce" => Some(Desktop::Xfce),
            "kde" => Some(Desktop::Plasma),
            _ => None,
        })
}

fn current_desktop() -> Option<Desktop> {
    desktop(&std::env::var("XDG_CURRENT_DESKTOP").ok()?)
}

pub fn is_supported() -> bool {
    current_desktop().is_some()
}

/// Whether desktops can show a picture with this name.
pub fn is_wallpaper(name: &Path) -> bool {
    name.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["jpg", "jpeg", "jpe", "png", "webp", "bmp"]
                .contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// `monitors` are connector names such as `HDMI-1`, for a desktop that keeps one wallpaper
/// for each and has none yet.
pub fn set(picture: &Path, monitors: &[String]) -> Result<(), String> {
    match current_desktop().ok_or(FAILED)? {
        Desktop::Settings(schema) => {
            let address = gio::File::for_path(picture).uri();
            set_settings(schema, &["picture-uri", "picture-uri-dark"], &address)
        }
        Desktop::Mate => set_settings(
            "org.mate.background",
            &["picture-filename"],
            picture.to_str().ok_or(FAILED)?,
        ),
        Desktop::Xfce => set_xfce(picture, monitors),
        Desktop::Plasma => run(command("plasma-apply-wallpaperimage")?.arg(picture)).map(|_| ()),
    }
}

fn set_settings(schema: &str, keys: &[&str], value: &str) -> Result<(), String> {
    if crate::host::is_flatpak() {
        return set_settings_outside(schema, keys, value);
    }
    // `Settings::new` ends the program when the schema isn't installed.
    let known = gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup(schema, true))
        .ok_or(FAILED)?;
    let settings = gio::Settings::new(schema);
    for key in keys.iter().filter(|key| known.has_key(key)) {
        settings
            .set_string(key, value)
            .map_err(|_| FAILED.to_owned())?;
    }
    if known.has_key("picture-options") && settings.string("picture-options") == "none" {
        let _ = settings.set_string("picture-options", "zoom");
    }
    gio::Settings::sync();
    Ok(())
}

/// A Flatpak has settings of its own, which the desktop never reads.
fn set_settings_outside(schema: &str, keys: &[&str], value: &str) -> Result<(), String> {
    let set = |key: &str, value: &str| {
        run(command("gsettings")?.args(["set", schema, key, value])).map(|_| ())
    };
    let (first, others) = keys.split_first().ok_or(FAILED)?;
    set(first, value)?;
    // Older desktops have no picture for the dark style.
    for key in others {
        let _ = set(key, value);
    }
    let style = run(command("gsettings")?.args(["get", schema, "picture-options"]));
    if style.is_ok_and(|style| style.trim() == "'none'") {
        let _ = set("picture-options", "zoom");
    }
    Ok(())
}

fn set_xfce(picture: &Path, monitors: &[String]) -> Result<(), String> {
    let listed = run(xfconf()?.arg("--list")).unwrap_or_default();
    let mut places: Vec<String> = pictures_in(&listed);
    if places.is_empty() {
        places = monitors
            .iter()
            .map(|monitor| format!("/backdrop/screen0/monitor{monitor}/workspace0/last-image"))
            .collect();
    }
    if places.is_empty() {
        return Err(FAILED.to_owned());
    }
    for place in &places {
        run(xfconf()?
            .args(["--property", place, "--create", "--type", "string", "--set"])
            .arg(picture))?;
        show_picture(place)?;
    }
    Ok(())
}

/// Every property that names a wallpaper: one for each monitor and workspace.
fn pictures_in(listed: &str) -> Vec<String> {
    listed
        .lines()
        .map(str::trim)
        .filter(|name| name.starts_with("/backdrop/") && name.ends_with("/last-image"))
        .map(str::to_owned)
        .collect()
}

/// A desktop that shows a plain colour keeps showing it until its style changes.
fn show_picture(place: &str) -> Result<(), String> {
    let style = place.replace("/last-image", "/image-style");
    let shown = run(xfconf()?.args(["--property", &style])).unwrap_or_default();
    if shown.trim() == "0" {
        run(xfconf()?.args(["--property", &style, "--set", "5"]))?;
    }
    Ok(())
}

fn xfconf() -> Result<Command, String> {
    let mut command = command("xfconf-query")?;
    command.args(["--channel", XFCE_CHANNEL]);
    Ok(command)
}

fn command(name: &str) -> Result<Command, String> {
    let mut command = Command::new(trusted_command::resolve(name)?);
    child_environment::restore_command(&mut command);
    Ok(crate::host::attached(command))
}

fn run(command: &mut Command) -> Result<String, String> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|error| crate::error_text::io_error_message(&error))?;
    if !output.status.success() {
        tracing::warn!(status = %output.status, "the wallpaper command failed");
        return Err(FAILED.to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests;
