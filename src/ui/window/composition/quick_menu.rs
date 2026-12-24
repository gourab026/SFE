// SPDX-License-Identifier: MIT

//! What the quick menu lists in a window: the selection, places, commands and settings.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use gtk::{gio, glib, prelude::*};

use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::{NavigationHistory, SearchItem},
    ui::{
        browser::{BrowserView, QuickActions, WeakBrowserView, compact_display_path},
        keys::{self, bindings::SETTINGS},
        preferences::PreferenceManager,
        quick_menu::{
            Contents, Host, Level, QuickMenu, Row, RowIcon, RowRun, Section, flat_from_menu,
            from_menu,
        },
        shortcut_footer::ShortcutFooter,
        window::{SidebarState, home_directory, system_drives},
    },
};

use super::{WindowContent, search};

mod commands;
mod settings;
#[cfg(test)]
mod tests;

/// Commands shown for the selection before anything is typed, most fitting first.
const LEADING_ACTIONS: [&str; 8] = [
    "Restore",
    "Restore items",
    "Extract here",
    "Rename",
    "Phone (Wi-Fi)…",
    "Move to…",
    "Open With…",
    "Copy",
];
const LEADING_COUNT: usize = 3;
const RECENT_COUNT: usize = 2;

type Drives = Rc<RefCell<Vec<system_drives::SystemDrive>>>;

/// The parts of the window that rows act on.
struct Reach {
    window: glib::WeakRef<gtk::ApplicationWindow>,
    view: WeakBrowserView,
    sidebar: Weak<SidebarState>,
    sidebar_toggle: glib::WeakRef<gtk::Button>,
    shortcuts: ShortcutFooter,
    drives: Drives,
}

pub(super) fn install(
    window: &gtk::ApplicationWindow,
    content: &WindowContent,
    preferences: &Rc<PreferenceManager>,
) {
    let reach = Rc::new(Reach {
        window: window.downgrade(),
        view: content.browser.downgrade(),
        sidebar: Rc::downgrade(&content.sidebar.state),
        sidebar_toggle: content
            .header
            .sidebar_toggle
            .upcast_ref::<gtk::Button>()
            .downgrade(),
        shortcuts: content.footer.shortcuts.clone(),
        drives: Drives::default(),
    });
    let menu = QuickMenu::new(host(&reach, content, preferences));
    content.overlay.add_overlay(&menu.widget());
    let own_layer = menu.widget();
    let root = content.blurred_root.downgrade();
    let shortcuts = content.footer.shortcuts.clone();
    super::add_guarded_window_action(
        window,
        &content.actions,
        "quick-menu",
        &content.browser,
        Some(own_layer),
        move || {
            if menu.is_visible() {
                menu.hide();
                return;
            }
            shortcuts.cancel_chord();
            if let Some(root) = root.upgrade() {
                root.set_blurred(true);
            }
            menu.show();
        },
    );
}

fn host(reach: &Rc<Reach>, content: &WindowContent, preferences: &Rc<PreferenceManager>) -> Host {
    let reading = reach.clone();
    let (view, preview) = (content.browser.downgrade(), content.preview.clone());
    let preferences = preferences.clone();
    let searching = reach.clone();
    let root = content.blurred_root.downgrade();
    Host {
        read: Box::new(move |changed| read(&reading, changed)),
        open_file: Rc::new(move |item: SearchItem| {
            if let Some(view) = view.upgrade() {
                search::activate_result(&view, &preview, &preferences, item);
            }
        }),
        search_files: Rc::new(move |text| {
            searching.activate("search-text", Some(&text.to_variant()));
        }),
        dismissed: Box::new(move || {
            if let Some(root) = root.upgrade() {
                root.set_blurred(false);
            }
        }),
    }
}

impl Reach {
    fn activate(&self, name: &str, parameter: Option<&glib::Variant>) {
        if let Some(window) = self.window.upgrade() {
            gio::prelude::ActionGroupExt::activate_action(&window, name, parameter);
        }
    }

    fn enabled(&self, name: &str) -> bool {
        self.window
            .upgrade()
            .is_some_and(|window| window.is_action_enabled(name))
    }
}

/// One opening of the menu.
struct Reading {
    reach: Rc<Reach>,
    actions: Option<QuickActions>,
    folder: Option<Location>,
    can_duplicate: bool,
}

fn read(reach: &Rc<Reach>, changed: &Rc<dyn Fn()>) -> Contents {
    let view = reach.view.upgrade();
    let actions = view.as_ref().map(BrowserView::quick_actions);
    if let Some(actions) = &actions {
        actions.connect_changed(changed);
    }
    let reading = Rc::new(Reading {
        reach: reach.clone(),
        folder: view
            .as_ref()
            .and_then(|view| view.browser().active_location()),
        can_duplicate: actions
            .as_ref()
            .is_some_and(|actions| actions.selection().is_some())
            && view.is_some_and(|view| view.can_duplicate()),
        actions,
    });
    find_system_drives(&reach.drives, changed);
    let first = reading.clone();
    Contents {
        first: Rc::new(move || first.first()),
        all: Rc::new(move || reading.all()),
    }
}

/// Asks the disk off the main thread; the drives found last are listed until then.
fn find_system_drives(drives: &Drives, changed: &Rc<dyn Fn()>) {
    let (drives, changed) = (Rc::downgrade(drives), changed.clone());
    glib::spawn_future_local(async move {
        let found = gio::spawn_blocking(|| system_drives::system_drives(&home_directory())).await;
        if let (Some(drives), Ok(found)) = (drives.upgrade(), found)
            && *drives.borrow() != found
        {
            drives.replace(found);
            changed();
        }
    });
}

impl Reading {
    fn selection(&self) -> Option<(String, &QuickActions)> {
        let actions = self.actions.as_ref()?;
        Some((actions.selection()?, actions))
    }

    fn first(self: &Rc<Self>) -> Vec<Section> {
        let mut everything = vec![self.places_row()];
        if !self.tags().is_empty() {
            everything.push(self.tags_row());
        }
        everything.extend([self.tools_row(), self.settings_row()]);
        self.selection_section()
            .into_iter()
            .chain(self.recent_section())
            .chain([Section::new(tr("Everything"), everything)])
            .collect()
    }

    fn all(self: &Rc<Self>) -> Vec<Section> {
        let mut actions = Vec::new();
        if let Some((name, quick)) = self.selection() {
            actions.extend(flat_from_menu(quick.item_rows(), &name));
        }
        actions.extend(commands::folder_rows(self));
        actions.extend(commands::tools(self));
        actions.extend(commands::window_rows(self));
        let mut places: Vec<_> = self
            .places()
            .into_iter()
            .flat_map(|section| section.rows)
            .collect();
        places.extend(self.tags());
        vec![
            Section::new(tr("Actions"), actions),
            Section::new(tr("Places"), places),
            Section::new(tr("Settings"), settings::searchable(self)),
        ]
    }

    fn selection_section(self: &Rc<Self>) -> Option<Section> {
        let (name, quick) = self.selection()?;
        let menu = quick.item_rows();
        if menu.is_empty() {
            return None;
        }
        let commands = flat_from_menu(menu, "");
        let mut rows: Vec<_> = LEADING_ACTIONS
            .iter()
            .filter_map(|leading| {
                let wanted = tr(leading);
                let row = commands
                    .iter()
                    .find(|row| row.label == wanted && !row.danger)?;
                let label = match *leading {
                    "Phone (Wi-Fi)…" => tr("Send to phone"),
                    _ => wanted,
                };
                Some(Row {
                    label,
                    detail: String::new(),
                    ..row.clone()
                })
            })
            .take(LEADING_COUNT)
            .collect();
        let reading = Rc::downgrade(self);
        let level = Level::new(&name, tr("Find an action"), move || {
            let rows = reading.upgrade().and_then(|reading| {
                let (_, quick) = reading.selection()?;
                Some(from_menu(quick.item_rows()))
            });
            vec![Section::untitled(rows.unwrap_or_default())]
        });
        let all = if quick.is_one_file() {
            tr("All actions for this file")
        } else {
            tr("All actions for this selection")
        };
        rows.push(Row::new(all, RowRun::Open(level)).icon(RowIcon::Named(icons::ELLIPSIS)));
        Some(Section::new(name, rows))
    }

    /// Left out while the desktop is told to remember no recent files.
    fn recent_section(&self) -> Option<Section> {
        let sidebar = self.reach.sidebar.upgrade()?;
        if !sidebar.recent_availability.get().platform_tracking_enabled {
            return None;
        }
        let current = self.folder.as_ref().and_then(Location::native_path);
        let rows: Vec<_> = NavigationHistory::shared()
            .recent_excluding("", current)
            .into_iter()
            .take(RECENT_COUNT)
            .map(|item| self.folder_row(&item))
            .collect();
        (!rows.is_empty()).then(|| Section::new(tr("Recent"), rows))
    }

    fn folder_row(&self, item: &SearchItem) -> Row {
        let location = Location::local(item.path.clone());
        let detail = location
            .parent()
            .map(|parent| compact_display_path(&parent))
            .unwrap_or_default();
        let view = self.reach.view.clone();
        Row::command(item.name.clone(), move || {
            if let Some(view) = view.upgrade() {
                view.navigate_location(location.clone());
            }
        })
        .icon(RowIcon::Named(icons::FOLDER))
        .detail(detail)
    }

    fn places(&self) -> Vec<Section> {
        self.reach
            .sidebar
            .upgrade()
            .map(|sidebar| sidebar.quick_places(&self.reach.drives.borrow()))
            .unwrap_or_default()
    }

    fn tags(&self) -> Vec<Row> {
        self.reach
            .sidebar
            .upgrade()
            .map(|sidebar| sidebar.quick_tags())
            .unwrap_or_default()
    }

    /// A row that opens a level read from this opening of the menu.
    fn level_row(
        self: &Rc<Self>,
        (title, prompt, icon): (&str, &str, &'static str),
        sections: impl Fn(&Rc<Self>) -> Vec<Section> + 'static,
    ) -> (Row, Level) {
        let reading = Rc::downgrade(self);
        let level = Level::new(tr(title), tr(prompt), move || {
            reading
                .upgrade()
                .map(|reading| sections(&reading))
                .unwrap_or_default()
        });
        let row = Row::new(tr(title), RowRun::Open(level.clone())).icon(RowIcon::Named(icon));
        (row, level)
    }

    fn places_row(self: &Rc<Self>) -> Row {
        let names = ("Places and drives", "Find a place", icons::HOME);
        let (row, level) = self.level_row(names, |reading| reading.places());
        Row {
            run: RowRun::Open(level.with_icons()),
            ..row
        }
    }

    fn tags_row(self: &Rc<Self>) -> Row {
        let names = ("Tags", "Find a tag", icons::TAG);
        let (row, level) = self.level_row(names, |reading| vec![Section::untitled(reading.tags())]);
        Row {
            run: RowRun::Open(level.with_icons()),
            ..row
        }
    }

    fn tools_row(self: &Rc<Self>) -> Row {
        let names = ("Tools", "Find a tool", icons::WRENCH);
        let (row, _) = self.level_row(names, commands::sections);
        row.detail(tr("Disk usage, duplicates, free up space"))
    }

    fn settings_row(self: &Rc<Self>) -> Row {
        let names = ("Settings", "Find a setting", icons::SETTINGS);
        let (row, _) = self.level_row(names, settings::sections);
        row.keys(keys::label(&keys::Keys::One(SETTINGS.shown())))
    }
}
