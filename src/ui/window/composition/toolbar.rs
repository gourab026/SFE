// SPDX-License-Identifier: MIT

//! The window's one row of tools. Its buttons outlive every pane and look up
//! the active one when used.

use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

use gtk::{glib, prelude::*};

use super::super::appearance_menu::{MenuShell, popdown};
use crate::{
    app::Browser,
    assets::{self, icons},
    model::{SortDirection, ViewPreferences},
    ui::{
        accessibility,
        browser::{self, BrowserView, WeakBrowserView},
        browser_modes::BrowserMode,
        controls::{PANE_TOOLS, menu_shortcut_label},
        keys::{
            Keys,
            bindings::{
                FILTER, HISTORY_BACK, HISTORY_FORWARD, NEW_FOLDER, REFERENCE, REFRESH, SETTINGS,
                SPLIT_VIEW, TAB_NEW,
            },
        },
        shortcut_reference, tenxer_mode,
    },
};

pub(super) struct Toolbar {
    pub(super) navigation: gtk::Box,
    pub(super) path_field: gtk::Box,
    /// New, View, Sort and More.
    pub(super) tools: gtk::Box,
    pub(super) new: gtk::MenuButton,
    pub(super) new_tab: gtk::Button,
    pub(super) split: gtk::Button,
    pub(super) settings: gtk::Button,
    pub(super) shortcuts: gtk::Button,
    pub(super) more: gtk::MenuButton,
    pub(super) state: Rc<ToolbarState>,
}

impl Toolbar {
    pub(super) fn new(
        view: &BrowserView,
        search: &gtk::Button,
        appearance: &gtk::MenuButton,
    ) -> Self {
        let (navigation, back, forward) = navigation(&view.browser());
        let (path_field, spinner) = path_field(view, search);
        let new = NewMenu::build(view);
        let (sort, sort_icon) = sort_button(view);
        let more = MoreMenu::build(view);
        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        tools.add_css_class(PANE_TOOLS);
        for tool in [&new.button, appearance, &sort, &more.button] {
            tools.append(tool);
        }
        let state = Rc::new(ToolbarState {
            view: view.downgrade(),
            back,
            forward,
            sort,
            sort_icon,
            spinner,
            shown: Cell::new(None),
            pending: Cell::new(false),
        });
        state.follow(view);
        Self {
            navigation,
            path_field,
            tools,
            new: new.button,
            new_tab: new.tab,
            split: more.split,
            settings: more.settings,
            shortcuts: more.shortcuts,
            more: more.button,
            state,
        }
    }
}

pub(super) fn toolbar_action(icon: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_child(Some(&assets::toolbar_icon(icon)));
    button.add_css_class("header-action");
    button.set_cursor_from_name(Some("pointer"));
    button
}

fn navigation(browser: &Rc<Browser>) -> (gtk::Box, gtk::Button, gtk::Button) {
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    buttons.add_css_class("history-buttons");
    let [back, forward] = [
        (
            icons::ARROW_LEFT,
            "Back (%{keys})",
            HISTORY_BACK,
            Browser::back as fn(&Rc<Browser>),
        ),
        (
            icons::ARROW_RIGHT,
            "Forward (%{keys})",
            HISTORY_FORWARD,
            Browser::forward as fn(&Rc<Browser>),
        ),
    ]
    .map(|(icon, message, binding, go)| {
        let button = toolbar_action(icon);
        let keys = Keys::One(binding.alternate(0).shown());
        shortcut_reference::follow_tooltip(&button, message, keys);
        shortcut_reference::follow_label(&button, message, keys);
        let browser = Rc::downgrade(browser);
        button.connect_clicked(move |_| {
            if let Some(browser) = browser.upgrade() {
                go(&browser);
            }
        });
        buttons.append(&button);
        button
    });
    browser::attach_back_history(browser, &back);
    (buttons, back, forward)
}

#[cfg(test)]
pub(in crate::ui::window) fn history_buttons(browser: &Rc<Browser>) -> gtk::Box {
    navigation(browser).0
}

/// While the path is edited, its entry fills the field and the field looks like the entry.
fn show_editing(field: &gtk::Box, location: &gtk::Widget, space: &gtk::Box) {
    let (field, space) = (field.downgrade(), space.downgrade());
    // The location only expands while its entry is open.
    location.connect_hexpand_notify(move |location| {
        let editing = location.hexpands();
        if let (Some(field), Some(space)) = (field.upgrade(), space.upgrade()) {
            space.set_visible(!editing);
            if editing {
                field.add_css_class("editing");
            } else {
                field.remove_css_class("editing");
            }
        }
    });
}

/// The path, the empty space after it and Search. A click on the space edits the
/// path; dragging it still moves the window.
fn path_field(view: &BrowserView, search: &gtk::Button) -> (gtk::Box, gtk::Spinner) {
    let field = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    field.add_css_class("path-field");
    field.set_hexpand(true);
    let location = view.location_widget();
    field.append(&location);
    let space = crate::ui::decoration::drag_space();
    space.set_cursor_from_name(Some("text"));
    let edit = gtk::GestureClick::new();
    let weak = view.downgrade();
    edit.connect_released(move |_, _, _, _| {
        if let Some(view) = weak.upgrade() {
            view.begin_location_edit();
        }
    });
    space.add_controller(edit);
    field.append(&space);
    show_editing(&field, &location, &space);
    let spinner = gtk::Spinner::new();
    spinner.add_css_class("global-activity-spinner");
    spinner.set_visible(false);
    accessibility::set_description(&spinner, Some(&crate::i18n::tr("Loading…")));
    field.append(&spinner);
    field.append(search);
    (field, spinner)
}

fn menu_row(label: &str, keys: Option<Keys>) -> gtk::Button {
    let name = crate::i18n::tr(label);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    let text = gtk::Label::new(Some(&name));
    text.set_xalign(0.0);
    text.set_hexpand(true);
    row.append(&text);
    let button = accessibility::menu_item_button();
    button.set_child(Some(&row));
    button.add_css_class("appearance-option");
    accessibility::set_label(&button, &name);
    if let Some(keys) = keys {
        row.append(&menu_shortcut_label(&button, name, keys));
    }
    button
}

/// Runs `action` once the menu has closed, so focus it moves stays there.
fn run_after_close(
    row: &gtk::Button,
    popover: &glib::WeakRef<gtk::Popover>,
    view: &BrowserView,
    action: fn(&BrowserView),
) {
    let popover = popover.clone();
    let view = view.downgrade();
    row.connect_clicked(move |_| {
        popdown(&popover);
        let view = view.clone();
        glib::idle_add_local_once(move || {
            if let Some(view) = view.upgrade() {
                action(&view);
            }
        });
    });
}

/// The pane is chosen on the click: focus may reach another one while the menu closes.
fn close_pane_on_click(
    row: &gtk::Button,
    popover: &glib::WeakRef<gtk::Popover>,
    view: &BrowserView,
) {
    let popover = popover.clone();
    let view = view.downgrade();
    row.connect_clicked(move |_| {
        let pane = view.upgrade().and_then(|view| view.closable_toolbar_pane());
        popdown(&popover);
        let view = view.clone();
        glib::idle_add_local_once(move || {
            if let (Some(view), Some(pane)) = (view.upgrade(), pane) {
                view.close_pane(pane);
            }
        });
    });
}

fn close_on_click(row: &gtk::Button, popover: &glib::WeakRef<gtk::Popover>) {
    let popover = popover.clone();
    row.connect_clicked(move |_| popdown(&popover));
}

struct NewMenu {
    button: gtk::MenuButton,
    tab: gtk::Button,
}

impl NewMenu {
    fn build(view: &BrowserView) -> Self {
        let shell = MenuShell::new("New");
        let popover = shell.popover();
        let folder = menu_row("New Folder", Some(Keys::One(NEW_FOLDER.shown())));
        let file = menu_row("New File", None);
        let tab = menu_row("New tab", Some(Keys::One(TAB_NEW.shown())));
        run_after_close(&folder, &popover, view, BrowserView::create_new_folder);
        run_after_close(&file, &popover, view, BrowserView::create_new_file);
        close_on_click(&tab, &popover);
        shell.content.append(&folder);
        shell.content.append(&file);
        shell.append_separator();
        shell.content.append(&tab);
        let weak = view.downgrade();
        shell.popover.connect_show(move |_| {
            let creates = weak.upgrade().is_some_and(|view| view.can_create_entries());
            folder.set_sensitive(creates);
            file.set_sensitive(creates);
        });
        Self {
            button: shell.finish(&assets::toolbar_icon(icons::PLUS)),
            tab,
        }
    }
}

struct MoreMenu {
    button: gtk::MenuButton,
    split: gtk::Button,
    settings: gtk::Button,
    shortcuts: gtk::Button,
}

impl MoreMenu {
    fn build(view: &BrowserView) -> Self {
        let shell = MenuShell::new("More");
        let popover = shell.popover();
        let split = menu_row("Split the view", Some(Keys::One(SPLIT_VIEW.shown())));
        let settings = menu_row("Settings", Some(Keys::One(SETTINGS.shown())));
        let shortcuts = menu_row("Keyboard shortcuts", Some(Keys::One(REFERENCE.shown())));
        for row in [&split, &settings, &shortcuts] {
            close_on_click(row, &popover);
        }
        let pane = PaneRows::build(view, &popover);
        shell.content.append(&split);
        for row in [&pane.filter, &pane.refresh, &pane.columns, &pane.close] {
            shell.content.append(row);
        }
        shell.append_separator();
        shell.content.append(&settings);
        shell.content.append(&shortcuts);
        let weak = view.downgrade();
        shell.popover.connect_show(move |_| {
            if let Some(view) = weak.upgrade() {
                pane.sync(&view);
            }
        });
        Self {
            button: shell.finish(&assets::toolbar_icon(icons::ELLIPSIS)),
            split,
            settings,
            shortcuts,
        }
    }
}

/// The rows of More that act on the active pane.
struct PaneRows {
    filter: gtk::Button,
    refresh: gtk::Button,
    columns: gtk::Button,
    close: gtk::Button,
}

impl PaneRows {
    fn build(view: &BrowserView, popover: &glib::WeakRef<gtk::Popover>) -> Self {
        let filter = menu_row("Filter this folder", Some(Keys::One(FILTER.shown())));
        let refresh = menu_row("Refresh", Some(Keys::One(REFRESH.shown())));
        let columns = menu_row("Customize columns…", None);
        let close = menu_row("Close this pane", None);
        run_after_close(&filter, popover, view, |view| {
            view.show_filter();
        });
        run_after_close(&refresh, popover, view, BrowserView::refresh);
        run_after_close(
            &columns,
            popover,
            view,
            BrowserView::open_list_columns_popover,
        );
        close_pane_on_click(&close, popover, view);
        Self {
            filter,
            refresh,
            columns,
            close,
        }
    }

    fn sync(&self, view: &BrowserView) {
        let usable = !tenxer_mode::chrome_suppressed();
        let listing = view.shows_listing();
        for row in [&self.filter, &self.refresh] {
            row.set_visible(usable);
            row.set_sensitive(listing);
        }
        self.columns
            .set_visible(usable && listing && view.view_mode() == BrowserMode::List);
        self.close
            .set_visible(usable && listing && view.closable_toolbar_pane().is_some());
    }
}

/// A plain function, as GTK 4.24 frees a closure's data again each time the button is
/// disposed, and a function has none.
fn build_sort_menu(button: &gtk::MenuButton) {
    let _ = button.activate_action("sort-menu.build", None);
}

fn sort_button(view: &BrowserView) -> (gtk::MenuButton, gtk::Image) {
    let button = gtk::MenuButton::new();
    let icon = assets::toolbar_icon(icons::ARROW_UP_NARROW_WIDE);
    button.set_child(Some(&icon));
    button.add_css_class("header-action");
    button.set_cursor_from_name(Some("pointer"));
    accessibility::set_tooltip_and_label(&button, &crate::i18n::tr("Choose sort field"));
    let build = gio::SimpleAction::new("build", None);
    let (weak, menu_button) = (view.downgrade(), button.downgrade());
    build.connect_activate(move |_, _| {
        if let Some(button) = menu_button.upgrade() {
            let menu = weak.upgrade().and_then(|view| view.toolbar_sort_menu());
            button.set_popover(menu.as_ref());
        }
    });
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&build);
    button.insert_action_group("sort-menu", Some(&actions));
    button.set_create_popup_func(build_sort_menu);
    tenxer_mode::hide_while_enabled(&button);
    (button, icon)
}

#[derive(Clone, Copy, PartialEq)]
struct Shown {
    back: bool,
    forward: bool,
    loading: bool,
    sorting: Option<ViewPreferences>,
}

/// Keeps Back, Forward, Sort and the spinner matching the active pane.
pub(super) struct ToolbarState {
    view: WeakBrowserView,
    back: gtk::Button,
    forward: gtk::Button,
    sort: gtk::MenuButton,
    sort_icon: gtk::Image,
    spinner: gtk::Spinner,
    shown: Cell<Option<Shown>>,
    pending: Cell<bool>,
}

impl ToolbarState {
    fn follow(self: &Rc<Self>, view: &BrowserView) {
        let refresh: Rc<dyn Fn()> = {
            let state = Rc::downgrade(self);
            Rc::new(move || Self::schedule(&state))
        };
        let browser = view.browser();
        let on_event = refresh.clone();
        browser.observe(move |_| on_event());
        let on_navigation = refresh.clone();
        browser.observe_navigation(move || on_navigation());
        let on_mode = refresh.clone();
        view.connect_view_mode_changed(move |_| on_mode());
        view.connect_toolbar_target_changed(refresh);
        self.sync(view);
    }

    /// Once per burst of events, and never while one of them still borrows the view.
    fn schedule(state: &Weak<Self>) {
        let Some(this) = state.upgrade() else {
            return;
        };
        if this.pending.replace(true) {
            return;
        }
        let state = state.clone();
        glib::idle_add_local_full(glib::Priority::DEFAULT, move || {
            if let Some(this) = state.upgrade() {
                this.pending.set(false);
                if let Some(view) = this.view.upgrade() {
                    this.sync(&view);
                }
            }
            glib::ControlFlow::Break
        });
    }

    fn sync(&self, view: &BrowserView) {
        let browser = view.browser();
        let shown = Shown {
            back: browser.can_go_back(),
            forward: browser.can_go_forward(),
            loading: view.toolbar_shows_loading(),
            sorting: view
                .shows_listing()
                .then(|| view.toolbar_sorting())
                .flatten(),
        };
        if self.shown.replace(Some(shown)) == Some(shown) {
            return;
        }
        self.back.set_sensitive(shown.back);
        self.forward.set_sensitive(shown.forward);
        self.spinner.set_visible(shown.loading);
        self.spinner.set_spinning(shown.loading);
        self.show_sorting(shown.sorting);
    }

    fn show_sorting(&self, sorting: Option<ViewPreferences>) {
        // 10xer mode owns the button's sensitivity while it hides the button.
        if !tenxer_mode::chrome_suppressed() {
            self.sort.set_sensitive(sorting.is_some());
        }
        let descending =
            sorting.is_some_and(|sorting| sorting.sort_direction == SortDirection::Descending);
        assets::set_primary_icon(
            &self.sort_icon,
            if descending {
                icons::ARROW_DOWN_WIDE_NARROW
            } else {
                icons::ARROW_UP_NARROW_WIDE
            },
        );
        let label = sorting.map_or_else(
            || crate::i18n::tr("Choose sort field"),
            browser::sort_summary,
        );
        accessibility::set_tooltip_and_label(&self.sort, &label);
    }
}
