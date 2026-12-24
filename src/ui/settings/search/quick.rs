// SPDX-License-Identifier: MIT

//! The settings as the quick menu lists them: a switch or a choice changes there,
//! and any other setting opens Settings at its row.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gtk::{glib, prelude::*};

use super::{
    matching::search_words,
    targets::{TARGETS, Target},
};
use crate::ui::{
    preferences::{CornerRoundness, PreferenceManager, TextSize},
    settings::{
        NAVIGATION, SettingsLayer, page_shown,
        theme::{is_locked, library_theme_selected},
        translated,
    },
    theme::ThemeManager,
};

type PreferenceSwitch = (
    &'static str,
    fn(&PreferenceManager) -> bool,
    fn(&PreferenceManager, bool),
);
type ThemeSwitch = (
    &'static str,
    fn(&ThemeManager) -> bool,
    fn(&ThemeManager, bool),
);

/// Switches with nothing to explain or confirm. One that is missing here, such as
/// a download or one whose text warns about its effect, opens Settings instead.
const SWITCHES: &[PreferenceSwitch] = &[
    (
        "restore-tabs",
        PreferenceManager::restore_tabs,
        PreferenceManager::set_restore_tabs,
    ),
    (
        "start-in-overview",
        PreferenceManager::start_in_overview,
        PreferenceManager::set_start_in_overview,
    ),
    (
        "window-minimize",
        PreferenceManager::window_show_minimize,
        PreferenceManager::set_window_show_minimize,
    ),
    (
        "window-maximize",
        PreferenceManager::window_show_maximize,
        PreferenceManager::set_window_show_maximize,
    ),
    (
        "window-close",
        PreferenceManager::window_show_close,
        PreferenceManager::set_window_show_close,
    ),
    (
        "open-after-drop",
        PreferenceManager::open_folder_after_drop,
        PreferenceManager::set_open_folder_after_drop,
    ),
    (
        "copy-one-at-a-time",
        PreferenceManager::copy_one_at_a_time,
        PreferenceManager::set_copy_one_at_a_time,
    ),
    (
        "notify-when-finished",
        PreferenceManager::notify_when_finished,
        PreferenceManager::set_notify_when_finished,
    ),
    (
        "verify-copies",
        PreferenceManager::verify_copies,
        PreferenceManager::set_verify_copies,
    ),
    (
        "free-up-space",
        PreferenceManager::free_up_space,
        PreferenceManager::set_free_up_space,
    ),
    (
        "send-to-phone",
        PreferenceManager::send_to_phone,
        PreferenceManager::set_send_to_phone,
    ),
    (
        "peeking",
        PreferenceManager::folder_peeking,
        PreferenceManager::set_folder_peeking,
    ),
    (
        "expand-folders",
        PreferenceManager::expand_folders,
        PreferenceManager::set_expand_folders,
    ),
    (
        "swipe-navigation",
        PreferenceManager::swipe_navigation,
        PreferenceManager::set_swipe_navigation,
    ),
    (
        "previews",
        PreferenceManager::single_click_previews,
        PreferenceManager::set_single_click_previews,
    ),
    (
        "preview-autoplay",
        PreferenceManager::preview_autoplay,
        PreferenceManager::set_preview_autoplay,
    ),
    (
        "render-documents",
        PreferenceManager::render_documents_by_default,
        PreferenceManager::set_render_documents_by_default,
    ),
    (
        "arrow-scope",
        PreferenceManager::arrow_navigation_scoped,
        PreferenceManager::set_arrow_navigation_scoped,
    ),
    (
        "columns-sizes",
        PreferenceManager::columns_show_sizes,
        PreferenceManager::set_columns_show_sizes,
    ),
    (
        "columns-mirror",
        PreferenceManager::columns_mirror_selection,
        PreferenceManager::set_columns_mirror_selection,
    ),
    (
        "folder-views",
        PreferenceManager::remember_folder_views,
        PreferenceManager::set_remember_folder_views,
    ),
    (
        "folder-sizes",
        PreferenceManager::folder_sizes,
        PreferenceManager::set_folder_sizes,
    ),
    (
        "tenxer",
        PreferenceManager::tenxer_mode,
        PreferenceManager::set_tenxer_mode,
    ),
    (
        "hints",
        PreferenceManager::show_keybinding_hints,
        PreferenceManager::set_show_keybinding_hints,
    ),
    (
        "subfolders",
        PreferenceManager::filter_include_subfolders,
        PreferenceManager::set_filter_include_subfolders,
    ),
    (
        "search-results",
        PreferenceManager::search_open_files_directly,
        PreferenceManager::set_search_open_files_directly,
    ),
    (
        "zoxide-folders",
        PreferenceManager::zoxide_folders,
        PreferenceManager::set_zoxide_folders,
    ),
    (
        "show-thumbnails",
        PreferenceManager::show_thumbnails,
        PreferenceManager::set_show_thumbnails,
    ),
    (
        "stl-thumbnails",
        PreferenceManager::stl_thumbnails,
        PreferenceManager::set_stl_thumbnails,
    ),
    (
        "network-thumbnails",
        PreferenceManager::network_thumbnails,
        PreferenceManager::set_network_thumbnails,
    ),
    (
        "glow",
        PreferenceManager::element_glow,
        PreferenceManager::set_element_glow,
    ),
    (
        "glitch",
        PreferenceManager::effect_glitch,
        PreferenceManager::set_effect_glitch,
    ),
    (
        "particles",
        PreferenceManager::effect_particles,
        PreferenceManager::set_effect_particles,
    ),
    (
        "motion",
        PreferenceManager::reduce_motion,
        PreferenceManager::set_reduce_motion,
    ),
];

const THEME_SWITCHES: &[ThemeSwitch] = &[
    (
        "desktop-theme",
        ThemeManager::follows_desktop_theme,
        ThemeManager::set_follow_desktop_theme,
    ),
    (
        "system-light-dark-mode",
        ThemeManager::follows_system_appearance,
        ThemeManager::set_follow_system_appearance,
    ),
    (
        "omarchy",
        ThemeManager::follows_omarchy,
        ThemeManager::set_follow_omarchy,
    ),
];

/// Choices whose rows offer a restart, which the quick menu does not.
const RESTART_CHOICES: [&str; 2] = ["language", "renderer"];

/// Pages that are built with Settings, so their choices are always registered.
const PREPARED_PAGES: [&str; 4] = ["general", "browsing", "files", "search"];

pub(in crate::ui) struct SettingValue {
    pub label: String,
    pub current: bool,
    pub choose: Rc<dyn Fn()>,
}

type Values = Rc<dyn Fn() -> Vec<SettingValue>>;

pub(in crate::ui) enum Control {
    Switch { on: bool, flip: Rc<dyn Fn()> },
    Choice { value: String, values: Values },
    InSettings,
}

pub(in crate::ui) struct Setting {
    pub id: &'static str,
    pub title: String,
    /// What finds it besides its title, as the search in Settings does.
    pub words: String,
    pub control: Control,
}

struct Choice {
    value: Rc<dyn Fn() -> String>,
    values: Values,
}

thread_local! {
    static CHOICES: RefCell<HashMap<&'static str, Choice>> = RefCell::default();
}

/// Lets the quick menu offer the values of the choice menu called `title`.
pub(in crate::ui::settings) fn offer_choice<T: Copy + PartialEq + 'static>(
    title: &str,
    choices: &[(&'static str, T)],
    read: fn(&PreferenceManager) -> T,
    write: fn(&PreferenceManager, T),
) {
    let Some(target) = TARGETS.iter().find(|target| {
        target.title == title
            && PREPARED_PAGES.contains(&target.page)
            && !RESTART_CHOICES.contains(&target.id)
    }) else {
        return;
    };
    let choices: Rc<[(&'static str, T)]> = choices.into();
    let shown = choices.clone();
    let value = Rc::new(move || {
        let current = read(&PreferenceManager::shared());
        shown
            .iter()
            .find(|(_, value)| *value == current)
            .map(|(label, _)| crate::i18n::tr(label))
            .unwrap_or_default()
    });
    let values = Rc::new(move || {
        let current = read(&PreferenceManager::shared());
        choices
            .iter()
            .map(|&(label, value)| SettingValue {
                label: crate::i18n::tr(label),
                current: value == current,
                choose: Rc::new(move || write(&PreferenceManager::shared(), value)),
            })
            .collect()
    });
    CHOICES.with_borrow_mut(|known| known.insert(target.id, Choice { value, values }));
}

fn available(target: &Target) -> bool {
    page_shown(target.page)
        && match target.id {
            "system-light-dark-mode" => ThemeManager::shared().is_system_appearance_available(),
            "omarchy" | "omarchy-variant" => ThemeManager::shared().is_omarchy_available(),
            _ => true,
        }
}

fn switch(id: &str) -> Option<Control> {
    if let Some(&(_, read, write)) = SWITCHES.iter().find(|(known, ..)| *known == id) {
        let on = read(&PreferenceManager::shared());
        return Some(Control::Switch {
            on,
            flip: Rc::new(move || {
                let preferences = PreferenceManager::shared();
                write(&preferences, !read(&preferences));
            }),
        });
    }
    let &(_, read, write) = THEME_SWITCHES.iter().find(|(known, ..)| *known == id)?;
    let on = read(&ThemeManager::shared());
    Some(Control::Switch {
        on,
        flip: Rc::new(move || {
            let themes = ThemeManager::shared();
            write(&themes, !read(&themes));
        }),
    })
}

fn theme_values() -> Vec<SettingValue> {
    let manager = ThemeManager::shared();
    manager
        .themes()
        .into_iter()
        .map(|theme| SettingValue {
            current: library_theme_selected(&manager, &theme.id),
            label: theme.tokens.name.clone(),
            choose: Rc::new(move || ThemeManager::shared().select_theme(&theme.id)),
        })
        .collect()
}

fn text_size_label(pixels: u32) -> String {
    format!("{pixels} px")
}

fn text_size_values() -> Vec<SettingValue> {
    let current = PreferenceManager::shared().text_size();
    (TextSize::MIN..=TextSize::MAX)
        .map(|pixels| SettingValue {
            label: text_size_label(pixels),
            current: current.root_font_px() == pixels,
            choose: Rc::new(move || {
                PreferenceManager::shared().set_text_size(TextSize::new(pixels));
            }),
        })
        .collect()
}

fn roundness_label(percent: u32) -> String {
    format!("{percent}%")
}

fn roundness_values() -> Vec<SettingValue> {
    let current = PreferenceManager::shared().corner_roundness();
    (CornerRoundness::MIN..=CornerRoundness::MAX)
        .step_by(CornerRoundness::STEP as usize)
        .map(|percent| SettingValue {
            label: roundness_label(percent),
            current: current.percent() == percent,
            choose: Rc::new(move || {
                PreferenceManager::shared().set_corner_roundness(CornerRoundness::new(percent));
            }),
        })
        .collect()
}

fn choice(id: &str) -> Option<Control> {
    let preferences = PreferenceManager::shared();
    let (value, values): (String, fn() -> Vec<SettingValue>) = match id {
        // Omarchy picks the theme while it is followed, as the library shows.
        "current-theme" if !ThemeManager::shared().follows_omarchy() => (
            ThemeManager::shared().appearance_tokens().name,
            theme_values,
        ),
        "text" => (
            text_size_label(preferences.text_size().root_font_px()),
            text_size_values,
        ),
        "roundness" => (
            roundness_label(preferences.corner_roundness().percent()),
            roundness_values,
        ),
        _ => {
            return CHOICES.with_borrow(|known| {
                known.get(id).map(|choice| Control::Choice {
                    value: (choice.value)(),
                    values: choice.values.clone(),
                })
            });
        }
    };
    Some(Control::Choice {
        value,
        values: Rc::new(values),
    })
}

fn control(id: &str) -> Control {
    // Its row in Settings says which theme decides it.
    if is_locked(id) {
        return Control::InSettings;
    }
    switch(id)
        .or_else(|| choice(id))
        .unwrap_or(Control::InSettings)
}

/// The settings that can be reached now, by page in the order of Settings.
pub(in crate::ui) fn quick_settings() -> Vec<(String, Vec<Setting>)> {
    NAVIGATION
        .iter()
        .map(|entry| {
            let settings = TARGETS
                .iter()
                .filter(|target| target.page == entry.page && available(target))
                .map(|target| Setting {
                    id: target.id,
                    title: translated(target.title),
                    words: search_words(target),
                    control: control(target.id),
                })
                .collect::<Vec<_>>();
            (crate::i18n::tr(entry.label), settings)
        })
        .filter(|(_, settings)| !settings.is_empty())
        .collect()
}

/// The values the quick menu shows, to notice a change made anywhere.
pub(in crate::ui) fn quick_values() -> Vec<String> {
    TARGETS
        .iter()
        .filter(|target| available(target))
        .map(|target| match control(target.id) {
            Control::Switch { on, .. } => on.to_string(),
            Control::Choice { value, .. } => value,
            Control::InSettings => String::new(),
        })
        .collect()
}

impl SettingsLayer {
    /// Shows the row of the setting called `id` and moves the focus to its control.
    pub fn show_setting(&self, id: &str) {
        let Some(target) = TARGETS.iter().find(|target| target.id == id) else {
            return;
        };
        self.search.set_text("");
        let button = self
            .navigation
            .buttons
            .borrow()
            .iter()
            .find(|(_, page)| *page == target.page)
            .map(|(button, _)| button.clone());
        let Some(button) = button else {
            return;
        };
        button.emit_clicked();
        let layer = self.widget.downgrade();
        let name = format!("settings-search-{id}");
        // A page built just now has no size yet to scroll to the row.
        glib::idle_add_local_once(move || {
            if let Some(row) = layer
                .upgrade()
                .and_then(|layer| named_descendant(layer.upcast_ref(), &name))
                .filter(gtk::Widget::is_mapped)
            {
                row.child_focus(gtk::DirectionType::TabForward);
            }
        });
    }
}

fn named_descendant(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(found) = named_descendant(&widget, name) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[cfg(test)]
pub(in crate::ui) fn switch_ids() -> impl Iterator<Item = &'static str> {
    SWITCHES
        .iter()
        .map(|(id, ..)| *id)
        .chain(THEME_SWITCHES.iter().map(|(id, ..)| *id))
}
