// SPDX-License-Identifier: MIT

//! The Settings navigation: the pages in order and the button built for each.

use gtk::{glib, prelude::*};

use super::keyboard;
use crate::assets::icons;

pub(super) struct NavigationEntry {
    /// The small heading this entry sits under.
    pub(super) section: &'static str,
    pub(super) page: &'static str,
    pub(super) label: &'static str,
    pub(super) subtitle: &'static str,
    pub(super) icon: &'static str,
    pub(super) accessible_label: Option<&'static str>,
}

pub(super) fn page_shown(page: &str) -> bool {
    page != "updates" || crate::build_info::updater_enabled()
}

/// Settings pages in navigation order, grouped under small headings. Search
/// finds page titles here and routes to the button built from each entry.
pub(super) static NAVIGATION: [NavigationEntry; 13] = [
    NavigationEntry {
        section: "BASICS",
        page: "general",
        label: "General",
        subtitle: "Language, startup, window",
        icon: icons::SLIDERS,
        accessible_label: None,
    },
    NavigationEntry {
        section: "BASICS",
        page: "browsing",
        label: "Browsing",
        subtitle: "Views, clicks, sidebar",
        icon: icons::COLUMNS,
        accessible_label: None,
    },
    NavigationEntry {
        section: "BASICS",
        page: "files",
        label: "Files",
        subtitle: "Copying, speed, desktop",
        icon: icons::FOLDER,
        accessible_label: None,
    },
    NavigationEntry {
        section: "BASICS",
        page: "search",
        label: "Search",
        subtitle: "Filters, smart search",
        icon: icons::SEARCH,
        accessible_label: Some("Search settings page"),
    },
    NavigationEntry {
        section: "LOOK",
        page: "theme",
        label: "Theme",
        subtitle: "Themes and colors",
        icon: icons::PALETTE,
        accessible_label: Some("Theme settings"),
    },
    NavigationEntry {
        section: "LOOK",
        page: "text-icons",
        label: "Text & icons",
        subtitle: "Fonts, icons, shape",
        icon: icons::FILE_TYPE,
        accessible_label: None,
    },
    NavigationEntry {
        section: "LOOK",
        page: "effects",
        label: "Effects",
        subtitle: "Motion and effects",
        icon: icons::EYE,
        accessible_label: None,
    },
    NavigationEntry {
        section: "MORE",
        page: "actions",
        label: "Actions",
        subtitle: "Custom actions",
        icon: icons::PLAY,
        accessible_label: None,
    },
    NavigationEntry {
        section: "MORE",
        page: keyboard::PAGE,
        label: "Keyboard",
        subtitle: "Shortcuts for each mode",
        icon: icons::KEYBOARD,
        accessible_label: Some("Keyboard settings"),
    },
    NavigationEntry {
        section: "MORE",
        page: "integrations",
        label: "Integrations",
        subtitle: "Apps and services",
        icon: icons::BLOCKS,
        accessible_label: None,
    },
    NavigationEntry {
        section: "MORE",
        page: "updates",
        label: "Updates",
        subtitle: "Channel, release notes",
        icon: icons::DOWNLOADS,
        accessible_label: None,
    },
    NavigationEntry {
        section: "MORE",
        page: "diagnostics",
        label: "Diagnostics",
        subtitle: "Troubleshooting",
        icon: icons::STETHOSCOPE,
        accessible_label: None,
    },
    NavigationEntry {
        section: "MORE",
        page: "about",
        label: "About",
        subtitle: "Version and links",
        icon: icons::INFO,
        accessible_label: None,
    },
];

const SECTION_CLASS: &str = "settings-nav-section";

pub(super) fn section_heading(text: &str) -> gtk::Label {
    let heading = gtk::Label::new(Some(&crate::i18n::tr(text)));
    heading.set_xalign(0.0);
    heading.add_css_class("menu-heading");
    heading.add_css_class(SECTION_CLASS);
    heading
}

/// Shows each section heading only while the menu is wide and at least one
/// of its pages is listed (search hides the pages with no match).
pub(super) fn refresh_section_headings(navigation: &gtk::Widget) {
    let compact = navigation.has_css_class("compact");
    let mut child = navigation.first_child();
    let mut heading: Option<gtk::Widget> = None;
    let mut any_shown = false;
    let finish = |heading: &Option<gtk::Widget>, any_shown: bool| {
        if let Some(heading) = heading {
            heading.set_visible(!compact && any_shown);
        }
    };
    while let Some(widget) = child {
        if widget.has_css_class(SECTION_CLASS) {
            finish(&heading, any_shown);
            heading = Some(widget.clone());
            any_shown = false;
        } else if heading.is_some() && widget.is::<gtk::Button>() && widget.is_visible() {
            any_shown = true;
        }
        child = widget.next_sibling();
    }
    finish(&heading, any_shown);
}

pub(super) fn navigation_button(entry: &NavigationEntry) -> (gtk::Button, gtk::Label, gtk::Box) {
    let label = entry.label;
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let icon_image = crate::assets::primary_icon(entry.icon, crate::assets::NAV_ICON_PX);
    let text = gtk::Label::new(None);
    text.set_markup(&format!(
        "{}\n<span size=\"small\" weight=\"normal\">{}</span>",
        glib::markup_escape_text(&crate::i18n::tr(label)),
        glib::markup_escape_text(&crate::i18n::tr(entry.subtitle))
    ));
    text.set_xalign(0.0);
    text.add_css_class("settings-nav-copy");
    content.append(&icon_image);
    content.append(&text);
    let button = gtk::Button::builder().child(&content).build();
    button.set_widget_name(entry.page);
    button.set_has_frame(false);
    button.set_cursor_from_name(Some("pointer"));
    super::super::accessibility::set_label(
        &button,
        &crate::i18n::tr(entry.accessible_label.unwrap_or(label)),
    );
    (button, text, content)
}
