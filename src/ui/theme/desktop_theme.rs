// SPDX-License-Identifier: MIT

//! Matches the desktop: reads the named colors of the GTK theme the desktop
//! selected and maps them onto SFE's tokens. SFE still pins its own empty GTK
//! theme (see `gtk_settings`), so only colors cross over, never widget styles.

use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{gdk, gio, glib, prelude::*};

use super::{
    ThemeManager, ThemeTokens, blend, default_danger, gtk_settings::PINNED_GTK_THEME, omarchy,
};
use crate::ui::preferences::OmarchyVariant;

pub(super) const MODE: &str = "desktop";
const GTK_THEME_KEY: &str = "gtk-theme";
const ACCENT_KEY: &str = "accent-color";
const XFCONF_SERVICE: &str = "org.xfce.Xfconf";
const XFCONF_THEME_PROPERTY: &str = "/Net/ThemeName";
const MAX_REFERENCE_DEPTH: usize = 8;
const MAX_IMPORT_DEPTH: usize = 4;
const MAX_STYLESHEET_BYTES: u64 = 8 * 1024 * 1024;

pub(super) struct DesktopTheme {
    name: RefCell<Option<String>>,
    cache: RefCell<Option<(CacheKey, Option<ThemeTokens>)>>,
    xfconf: RefCell<Option<gio::SignalSubscription>>,
}

type CacheKey = (Option<String>, Option<String>, bool);

impl DesktopTheme {
    /// The theme GTK was given, read before SFE pins its own.
    pub(super) fn read() -> Self {
        let name = gtk::Settings::default()
            .and_then(|settings| settings.gtk_theme_name())
            .map(String::from);
        Self {
            name: RefCell::new(desktop_name(name)),
            cache: RefCell::default(),
            xfconf: RefCell::default(),
        }
    }
}

fn desktop_name(name: Option<String>) -> Option<String> {
    name.map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && name != PINNED_GTK_THEME)
}

impl ThemeManager {
    pub fn follows_desktop_theme(&self) -> bool {
        self.preferences.theme_mode() == MODE
    }

    pub fn set_follow_desktop_theme(&self, enabled: bool) {
        self.preview.take();
        let changed = self.follows_desktop_theme() != enabled;
        let mode = if enabled { MODE } else { "theme" };
        self.preferences.set_theme_selection(mode, None);
        if !changed {
            self.apply_selected();
        }
    }

    /// Whether the window shows the desktop theme's colors rather than a library theme.
    pub fn uses_desktop_colors(&self) -> bool {
        self.follows_desktop_theme() && self.desktop_tokens().is_some()
    }

    /// `None` when the desktop theme's colors cannot be read; SFE then follows the
    /// desktop's light or dark mode with the selected library theme.
    pub(super) fn desktop_tokens(&self) -> Option<ThemeTokens> {
        let key = (
            self.desktop_theme.name.borrow().clone(),
            self.system_accent(),
            self.system_appearance.dark(),
        );
        if let Some((cached, tokens)) = self.desktop_theme.cache.borrow().as_ref()
            && *cached == key
        {
            return tokens.clone();
        }
        let tokens = tokens_for(key.0.as_deref(), key.2, key.1.as_deref());
        self.desktop_theme
            .cache
            .replace(Some((key, tokens.clone())));
        tokens
    }

    fn system_accent(&self) -> Option<String> {
        let settings = self.system_appearance.settings()?;
        settings
            .settings_schema()
            .is_some_and(|schema| schema.has_key(ACCENT_KEY))
            .then(|| settings.string(ACCENT_KEY).to_string())
    }

    pub(super) fn monitor_desktop_theme(self: &Rc<Self>) {
        if let Some(settings) = self.system_appearance.settings() {
            let weak = Rc::downgrade(self);
            settings.connect_changed(None, move |settings, key| {
                let Some(manager) = weak.upgrade() else {
                    return;
                };
                match key {
                    GTK_THEME_KEY => {
                        manager.set_desktop_theme_name(Some(settings.string(key).to_string()));
                    }
                    ACCENT_KEY => manager.reapply_desktop_theme(),
                    _ => {}
                }
            });
            // GSettings reports changes only for keys read since the handler connected.
            for key in [GTK_THEME_KEY, ACCENT_KEY] {
                if settings
                    .settings_schema()
                    .is_some_and(|schema| schema.has_key(key))
                {
                    let _ = settings.string(key);
                }
            }
        }
        self.follow_xfconf_theme();
    }

    /// Xfce keeps its theme in xfconf; its settings daemon need not mirror it into GSettings.
    fn follow_xfconf_theme(self: &Rc<Self>) {
        if cfg!(test) {
            return;
        }
        let Ok(connection) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        else {
            return;
        };
        let weak = Rc::downgrade(self);
        let subscription = connection.subscribe_to_signal(
            Some(XFCONF_SERVICE),
            Some(XFCONF_SERVICE),
            Some("PropertyChanged"),
            Some("/org/xfce/Xfconf"),
            Some("xsettings"),
            gio::DBusSignalFlags::NONE,
            move |signal| {
                let Some((_, property, value)) =
                    signal.parameters.get::<(String, String, glib::Variant)>()
                else {
                    return;
                };
                if property != XFCONF_THEME_PROPERTY {
                    return;
                }
                let name = value
                    .as_variant()
                    .map_or_else(|| value.get::<String>(), |inner| inner.get::<String>());
                if let Some(manager) = weak.upgrade() {
                    manager.set_desktop_theme_name(name);
                }
            },
        );
        self.desktop_theme.xfconf.replace(Some(subscription));
    }

    fn set_desktop_theme_name(&self, name: Option<String>) {
        let name = desktop_name(name);
        if *self.desktop_theme.name.borrow() == name {
            return;
        }
        self.desktop_theme.name.replace(name);
        self.reapply_desktop_theme();
    }

    fn reapply_desktop_theme(&self) {
        if self.follows_desktop_theme() && self.preview.borrow().is_none() {
            self.apply_selected();
        }
    }
}

pub(super) fn tokens_for(
    name: Option<&str>,
    prefer_dark: bool,
    accent: Option<&str>,
) -> Option<ThemeTokens> {
    let name = name.unwrap_or("Default");
    if valid_theme_name(name)
        && let Some(stylesheet) = theme_stylesheet(name, prefer_dark)
    {
        return tokens_from_stylesheet(name, &stylesheet);
    }
    builtin_tokens(name, prefer_dark, accent)
}

/// A theme name names one directory under a themes folder, never a path.
fn valid_theme_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.starts_with('.')
}

/// GTK's own lookup order: the user's data directory, `~/.themes`, then the system's.
fn theme_directories(name: &str) -> Vec<PathBuf> {
    let mut roots = vec![
        glib::user_data_dir().join("themes"),
        glib::home_dir().join(".themes"),
    ];
    roots.extend(
        glib::system_data_dirs()
            .into_iter()
            .map(|directory| directory.join("themes")),
    );
    roots
        .into_iter()
        .map(|root| root.join(name).join("gtk-4.0"))
        .collect()
}

fn theme_stylesheet(name: &str, prefer_dark: bool) -> Option<String> {
    let files: &[&str] = if prefer_dark {
        &["gtk-dark.css", "gtk.css"]
    } else {
        &["gtk.css"]
    };
    theme_directories(name).into_iter().find_map(|directory| {
        files
            .iter()
            .find_map(|file| read_with_imports(&directory.join(file), 0))
    })
}

/// Inlines local `@import`s, which some themes use to share one palette between
/// their light and dark files. Resource imports are left out.
fn read_with_imports(path: &Path, depth: usize) -> Option<String> {
    if fs::metadata(path).ok()?.len() > MAX_STYLESHEET_BYTES {
        return None;
    }
    let source = fs::read_to_string(path).ok()?;
    let directory = path.parent()?;
    let mut combined = String::with_capacity(source.len());
    for line in source.lines() {
        let imported = import_target(line)
            .filter(|_| depth < MAX_IMPORT_DEPTH)
            .and_then(|target| read_with_imports(&directory.join(target), depth + 1));
        combined.push_str(imported.as_deref().unwrap_or(line));
        combined.push('\n');
    }
    Some(combined)
}

pub(super) fn import_target(line: &str) -> Option<PathBuf> {
    let rest = line.trim().strip_prefix("@import")?.trim_start();
    let rest = rest.strip_prefix("url(").unwrap_or(rest);
    let target = rest
        .split([')', ';'])
        .next()?
        .trim()
        .trim_matches(['"', '\'']);
    match target.split_once("://") {
        Some(("file", path)) => Some(PathBuf::from(path)),
        Some(_) => None,
        None => Some(PathBuf::from(target)),
    }
}

/// `@define-color` values by name; a later definition replaces an earlier one, as in GTK.
pub(super) fn named_colors(stylesheet: &str) -> HashMap<String, String> {
    strip_comments(stylesheet)
        .split("@define-color")
        .skip(1)
        .filter_map(|definition| {
            let definition = definition.split(';').next()?.trim();
            let (name, value) = definition.split_once(char::is_whitespace)?;
            Some((name.to_owned(), value.trim().to_owned()))
        })
        .collect()
}

fn strip_comments(stylesheet: &str) -> String {
    let mut stripped = String::with_capacity(stylesheet.len());
    let mut rest = stylesheet;
    while let Some(start) = rest.find("/*") {
        stripped.push_str(&rest[..start]);
        rest = rest[start + 2..]
            .find("*/")
            .map_or("", |end| &rest[start + 2 + end + 2..]);
    }
    stripped.push_str(rest);
    stripped
}

/// Literal colors, references to other named colors, `alpha()` and `mix()`.
/// Other functions, such as `shade()`, are not evaluated.
pub(super) fn resolve(colors: &HashMap<String, String>, value: &str) -> Option<gdk::RGBA> {
    resolve_at(colors, value, 0)
}

fn resolve_at(colors: &HashMap<String, String>, value: &str, depth: usize) -> Option<gdk::RGBA> {
    if depth > MAX_REFERENCE_DEPTH {
        return None;
    }
    let value = value.trim();
    if let Some(name) = value.strip_prefix('@') {
        return resolve_at(colors, colors.get(name)?, depth + 1);
    }
    if let Some([color, factor]) = function_arguments(value, "alpha") {
        let color = resolve_at(colors, color, depth + 1)?;
        let factor: f32 = factor.parse().ok()?;
        let alpha = (color.alpha() * factor).clamp(0.0, 1.0);
        return Some(gdk::RGBA::new(
            color.red(),
            color.green(),
            color.blue(),
            alpha,
        ));
    }
    if let Some([left, right, amount]) = function_arguments(value, "mix") {
        let left = resolve_at(colors, left, depth + 1)?;
        let right = resolve_at(colors, right, depth + 1)?;
        let amount: f32 = amount.parse().ok()?;
        let channel = |a: f32, b: f32| a + (b - a) * amount.clamp(0.0, 1.0);
        return Some(gdk::RGBA::new(
            channel(left.red(), right.red()),
            channel(left.green(), right.green()),
            channel(left.blue(), right.blue()),
            channel(left.alpha(), right.alpha()),
        ));
    }
    gdk::RGBA::parse(value).ok()
}

fn function_arguments<'a, const N: usize>(value: &'a str, function: &str) -> Option<[&'a str; N]> {
    let inner = value
        .strip_prefix(function)?
        .trim_start()
        .strip_prefix('(')?
        .strip_suffix(')')?;
    let mut arguments = Vec::with_capacity(N);
    let (mut depth, mut start) = (0_usize, 0);
    for (index, character) in inner.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                arguments.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    arguments.push(inner[start..].trim());
    arguments.try_into().ok()
}

/// The color as `#rrggbb`, composited over `under` when translucent.
fn over(color: gdk::RGBA, under: &str) -> String {
    let opaque = hex(color);
    if color.alpha() >= 1.0 {
        opaque
    } else {
        blend(under, &opaque, f64::from(color.alpha()))
    }
}

fn hex(color: gdk::RGBA) -> String {
    let channel = |component: f32| (component.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(color.red()),
        channel(color.green()),
        channel(color.blue())
    )
}

/// The classic `theme_*` names first, then libadwaita's.
pub(super) fn tokens_from_stylesheet(name: &str, stylesheet: &str) -> Option<ThemeTokens> {
    let colors = named_colors(stylesheet);
    let get = |names: &[&str]| {
        names
            .iter()
            .find_map(|name| resolve(&colors, &format!("@{name}")))
    };
    let surface = hex(get(&["theme_bg_color", "window_bg_color", "bg_color"])?);
    let background = get(&["theme_base_color", "view_bg_color", "base_color"])
        .map_or_else(|| surface.clone(), |color| over(color, &surface));
    let text = over(
        get(&[
            "theme_text_color",
            "view_fg_color",
            "theme_fg_color",
            "window_fg_color",
            "fg_color",
            "text_color",
        ])?,
        &background,
    );
    let accent = over(
        get(&[
            "theme_selected_bg_color",
            "accent_bg_color",
            "accent_color",
            "selected_bg_color",
        ])?,
        &background,
    );
    let danger = get(&["error_color", "destructive_color", "error_bg_color"])
        .map_or_else(default_danger, |color| over(color, &background));
    let border = get(&["borders", "border_color"])
        .map(|color| over(color, &surface))
        .filter(|border| *border != surface)
        .unwrap_or_else(|| blend(&surface, &text, 0.20));
    Some(readable_tokens(Palette {
        name,
        background,
        surface,
        text,
        accent,
        danger,
        border,
    }))
}

struct Palette<'a> {
    name: &'a str,
    background: String,
    surface: String,
    text: String,
    accent: String,
    danger: String,
    border: String,
}

/// Derived shades follow the Omarchy mapping; text, dim text and the accent are then
/// lifted to the contrast floors the bundled themes meet.
fn readable_tokens(palette: Palette<'_>) -> ThemeTokens {
    let Palette {
        name,
        background,
        surface,
        text,
        accent,
        danger,
        border,
    } = palette;
    let mut tokens = ThemeTokens {
        name: name.to_owned(),
        muted: blend(&background, &text, 0.10),
        highlight: blend(&background, &accent, 0.30),
        dim_text: blend(&background, &text, 0.62),
        background,
        surface,
        text,
        accent,
        danger,
        border,
        syntax_keyword: None,
        syntax_string: None,
        syntax_constant: None,
        syntax_type: None,
        syntax_preprocessor: None,
        folder_icon: None,
        file_icon: None,
        selection: None,
        drop_target: None,
        control_border: None,
    };
    let pole = if omarchy::is_light(&tokens.background, None) {
        "black"
    } else {
        "white"
    };
    let surfaces = [tokens.background.clone(), tokens.surface.clone()];
    tokens.text = lift(&tokens.text, &[&surfaces[0], &surfaces[1]], pole, 4.5);
    let text = tokens.text.clone();
    tokens.dim_text = lift(&tokens.dim_text, &[&surfaces[0]], &text, 4.5);
    tokens.dim_text = lift(&tokens.dim_text, &[&surfaces[1]], &text, 3.0);
    tokens.accent = lift(&tokens.accent, &[&surfaces[0]], pole, 3.0);
    tokens.danger = lift(&tokens.danger, &[&surfaces[0]], pole, 3.0);
    tokens
}

/// `omarchy::readable` that leaves the color alone when even `pole` misses the floor.
fn lift(color: &str, backgrounds: &[&String], pole: &str, ratio: f64) -> String {
    if backgrounds
        .iter()
        .all(|background| omarchy::contrast(pole, background) >= ratio)
    {
        omarchy::readable(color, backgrounds, pole, ratio)
    } else {
        color.to_owned()
    }
}

/// GTK's built-in themes ship no files; use libadwaita's palette and the desktop accent.
fn builtin_tokens(name: &str, prefer_dark: bool, accent: Option<&str>) -> Option<ThemeTokens> {
    let lowercase = name.to_ascii_lowercase();
    let high_contrast = lowercase.starts_with("highcontrast");
    let dark = prefer_dark || lowercase.ends_with("-dark") || lowercase.ends_with("inverse");
    if !matches!(
        lowercase.trim_end_matches("-dark"),
        "default" | "adwaita" | "highcontrast" | "highcontrastinverse"
    ) {
        return None;
    }
    let (background, surface, text, danger) = if dark {
        ("#1d1d20", "#222226", "#ffffff", "#ff7b63")
    } else {
        ("#ffffff", "#fafafb", "#333338", "#c01c28")
    };
    let display_name = if high_contrast {
        "High Contrast"
    } else {
        "Adwaita"
    };
    let mut tokens = readable_tokens(Palette {
        name: display_name,
        background: background.to_owned(),
        surface: surface.to_owned(),
        border: blend(surface, text, 0.15),
        text: text.to_owned(),
        accent: accent_color(accent).to_owned(),
        danger: danger.to_owned(),
    });
    if high_contrast {
        omarchy::apply_variant(&mut tokens, !dark, OmarchyVariant::Contrast, None);
    }
    Some(tokens)
}

/// GNOME's accent names, as libadwaita draws them on accent backgrounds.
fn accent_color(name: Option<&str>) -> &'static str {
    match name.unwrap_or_default() {
        "teal" => "#2190a4",
        "green" => "#3a944a",
        "yellow" => "#c88800",
        "orange" => "#ed5b00",
        "red" => "#e62d42",
        "pink" => "#d56199",
        "purple" => "#9141ac",
        "slate" => "#6f8396",
        _ => "#3584e4",
    }
}

#[cfg(test)]
mod tests;
