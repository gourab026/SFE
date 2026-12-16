// SPDX-License-Identifier: MIT

//! The ways other programs open a folder without asking for the
//! `inode/directory` app: XFCE's preferred file manager, behind Super+E and
//! `exo-open`, and the `org.freedesktop.FileManager1` bus name, behind "Show in
//! folder". Both are the user's own files, changed only when they ask, so
//! packaged builds offer them too.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gio::prelude::*;
use serde::{Deserialize, Serialize};

use super::{
    DESKTOP_ID, FILE_MANAGER_SERVICE, SetupContext, file_manager_service, path_error, read_utf8,
    reload_dbus, remove_if_exists, write_public,
};

#[cfg(test)]
mod tests;

const XFCE_CONFIG_NAME: &str = "xfce-portals.conf";
const XFCE_PREFERRED_APPS: &str = "xfce4/helpers.rc";
const XFCE_HELPERS: &str = "xfce4/helpers";
/// The helper `data/xfce4/helpers/app.sfe.Sfe.desktop` describes.
const XFCE_HELPER: &str = "app.sfe.Sfe";
const FILE_MANAGER_KEY: &str = "FileManager";
const STATE_FILE: &str = "sfe/folder-routes.toml";
const BUS: &str = "org.freedesktop.DBus";
const REVEAL_NAME: &str = "org.freedesktop.FileManager1";
const BUS_TIMEOUT_MS: i32 = 2_000;

#[derive(Debug, Default, Deserialize, Serialize)]
struct RouteState {
    previous_xfce: Option<String>,
}

/// Whether every other way this desktop opens folders leads to SFE.
pub fn lead_to_sfe() -> Result<bool, String> {
    lead_to_sfe_at(&SetupContext::from_environment()?)
}

pub fn take_over() -> Result<(), String> {
    let Some(executable) = launcher_executable() else {
        return Err(crate::i18n::tr(
            "Install the SFE package to make it your default.",
        ));
    };
    take_over_at(&SetupContext::from_environment()?, &executable)?;
    reload_dbus();
    Ok(())
}

pub fn hand_back() -> Result<(), String> {
    hand_back_at(&SetupContext::from_environment()?)?;
    reload_dbus();
    Ok(())
}

/// The program the installed launcher starts, which need not be this process.
fn launcher_executable() -> Option<PathBuf> {
    let launcher = gio_unix::DesktopAppInfo::new(DESKTOP_ID)?;
    glib::find_program_in_path(launcher.executable()?)
}

fn lead_to_sfe_at(context: &SetupContext) -> Result<bool, String> {
    if !service_path(context).exists() {
        return Ok(false);
    }
    if !offers_xfce_helper(context) {
        return Ok(true);
    }
    for root in &context.search_roots {
        if let Some(preferred) = preferred_in(&root.join(XFCE_PREFERRED_APPS))? {
            return Ok(preferred == XFCE_HELPER);
        }
    }
    Ok(false)
}

fn take_over_at(context: &SetupContext, executable: &Path) -> Result<(), String> {
    let service = file_manager_service(context, executable)?;
    if offers_xfce_helper(context) {
        prefer_sfe_in_xfce(context)?;
    }
    write_public(&service_path(context), service.as_bytes())
}

fn prefer_sfe_in_xfce(context: &SetupContext) -> Result<(), String> {
    let preferences = context.config_home.join(XFCE_PREFERRED_APPS);
    let previous_xfce = preferred_in(&preferences)?;
    if previous_xfce.as_deref() == Some(XFCE_HELPER) {
        return Ok(());
    }
    write_state(context, &RouteState { previous_xfce })?;
    set_preferred_in(&preferences, Some(XFCE_HELPER))
}

/// Leaves a choice the user has made since alone.
fn hand_back_at(context: &SetupContext) -> Result<(), String> {
    let preferences = context.config_home.join(XFCE_PREFERRED_APPS);
    if preferred_in(&preferences)?.as_deref() == Some(XFCE_HELPER) {
        let previous = read_state(context)?.previous_xfce;
        set_preferred_in(&preferences, previous.as_deref())?;
    }
    remove_if_exists(&service_path(context))?;
    remove_if_exists(&context.data_home.join(STATE_FILE))
}

fn service_path(context: &SetupContext) -> PathBuf {
    context
        .data_home
        .join("dbus-1/services")
        .join(FILE_MANAGER_SERVICE)
}

fn offers_xfce_helper(context: &SetupContext) -> bool {
    let helper = format!("{XFCE_HELPERS}/{XFCE_HELPER}.desktop");
    context
        .config_names
        .iter()
        .any(|name| name == XFCE_CONFIG_NAME)
        && context
            .search_roots
            .iter()
            .any(|root| root.join(&helper).is_file())
}

fn preferred_in(path: &Path) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }
    Ok(preferred_file_manager(&read_utf8(path)?))
}

fn set_preferred_in(path: &Path, helper: Option<&str>) -> Result<(), String> {
    let contents = if path.exists() {
        read_utf8(path)?
    } else {
        String::new()
    };
    create_parent(path)?;
    // XFCE rewrites this file in place, and it may be a link into a dotfiles folder.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    write_public(&target, with_file_manager(&contents, helper).as_bytes())
}

fn create_parent(path: &Path) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    fs::create_dir_all(parent).map_err(|error| path_error("create", parent, error))
}

/// `helpers.rc` keeps its keys above any `[group]`, which `KeyFile` rejects.
fn is_file_manager_line(line: &str) -> bool {
    line.split_once('=')
        .is_some_and(|(key, _)| key.trim() == FILE_MANAGER_KEY)
}

fn ungrouped_lines(contents: &str) -> impl Iterator<Item = &str> {
    contents
        .lines()
        .take_while(|line| !line.trim_start().starts_with('['))
}

fn preferred_file_manager(contents: &str) -> Option<String> {
    ungrouped_lines(contents)
        .filter(|line| is_file_manager_line(line))
        .filter_map(|line| line.split_once('='))
        .map(|(_, value)| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .last()
}

fn with_file_manager(contents: &str, helper: Option<&str>) -> String {
    let ungrouped = ungrouped_lines(contents).count();
    let mut lines: Vec<String> = ungrouped_lines(contents)
        .filter(|line| !is_file_manager_line(line))
        .map(str::to_owned)
        .collect();
    if let Some(helper) = helper {
        let end = lines
            .iter()
            .rposition(|line| !line.trim().is_empty())
            .map_or(0, |last| last + 1);
        lines.insert(end, format!("{FILE_MANAGER_KEY}={helper}"));
    }
    lines.extend(contents.lines().skip(ungrouped).map(str::to_owned));
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn write_state(context: &SetupContext, state: &RouteState) -> Result<(), String> {
    let path = context.data_home.join(STATE_FILE);
    create_parent(&path)?;
    let contents = toml::to_string(state).map_err(|error| {
        rust_i18n::t!(
            "Could not serialize file manager state: %{error}",
            error = error
        )
        .into_owned()
    })?;
    crate::storage::atomic_write(&path, contents.as_bytes())
        .map_err(|error| path_error("write", &path, error))
}

fn read_state(context: &SetupContext) -> Result<RouteState, String> {
    let path = context.data_home.join(STATE_FILE);
    if !path.exists() {
        return Ok(RouteState::default());
    }
    toml::from_str(&read_utf8(&path)?).map_err(|error| {
        rust_i18n::t!("Could not read file manager state: %{error}", error = error).into_owned()
    })
}

/// The other program answering "Show in folder" now. It keeps the bus name
/// until it exits, whatever the user's default is.
pub async fn reveal_holder() -> Option<String> {
    let bus = gio::bus_get_future(gio::BusType::Session).await.ok()?;
    let owner = ask_bus(&bus, "GetNameOwner", REVEAL_NAME)
        .await?
        .get::<(String,)>()?
        .0;
    if bus.unique_name().as_deref() == Some(owner.as_str()) {
        return None;
    }
    let (process,) = ask_bus(&bus, "GetConnectionUnixProcessID", &owner)
        .await?
        .get::<(u32,)>()?;
    let holder = process_name(&process.to_string())?;
    (Some(&holder) != process_name("self").as_ref()).then_some(holder)
}

async fn ask_bus(bus: &gio::DBusConnection, method: &str, name: &str) -> Option<glib::Variant> {
    bus.call_future(
        Some(BUS),
        "/org/freedesktop/DBus",
        BUS,
        method,
        Some(&(name,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        BUS_TIMEOUT_MS,
    )
    .await
    .ok()
}

fn process_name(process: &str) -> Option<String> {
    let name = fs::read_to_string(format!("/proc/{process}/comm")).ok()?;
    Some(name.trim().to_owned()).filter(|name| !name.is_empty())
}
