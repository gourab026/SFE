// SPDX-License-Identifier: MIT
//! The chevron beside the preview's open button: installed applications for
//! the previewed file, so a video can move to another player at the same time.

use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

use gtk::{gio, glib, prelude::*};

use super::super::PreviewState;
use super::PreviewDrawer;
use crate::adapters::gio_file_for_location;
use crate::app::Browser;
use crate::model::Location;
use crate::ui::browser::context_menu::{context_menu_app_option, context_menu_option};
use crate::ui::shortcut_reference::ContextHint;

const OPEN_WITH: &str = "Open With…";

pub(super) fn button(open: &gtk::Button) -> gtk::MenuButton {
    let menu = gtk::MenuButton::builder()
        .valign(gtk::Align::Center)
        .tooltip_text(crate::i18n::tr(OPEN_WITH))
        .build();
    crate::ui::accessibility::set_label(&menu, &crate::i18n::tr(OPEN_WITH));
    menu.set_child(Some(&crate::assets::chrome_icon(
        crate::assets::icons::CHEVRON_DOWN,
    )));
    menu.add_css_class("preview-header-action");
    open.bind_property("visible", &menu, "visible")
        .sync_create()
        .build();
    open.bind_property("sensitive", &menu, "sensitive")
        .sync_create()
        .build();
    menu
}

/// Lists the applications each time the menu opens, for the file shown then.
// Not `set_create_popup_func`: GTK 4.24 frees that callback's data on every dispose
// without clearing it, so a button disposed twice frees it twice.
pub(super) fn wire(drawer: &PreviewDrawer, browser: &Rc<Browser>) {
    let content = crate::ui::accessibility::menu_box();
    content.add_css_class("folder-context-menu");
    let (popover, _) = crate::ui::browser::context_menu::context_menu_popover(&content);
    popover.add_css_class("folder-context-popover");
    drawer.state.open_with.set_popover(Some(&popover));
    let state = Rc::downgrade(&drawer.state);
    let browser = Rc::downgrade(browser);
    let content = content.downgrade();
    let opened = Rc::new(Cell::new(0_u64));
    popover.connect_show(move |popover| {
        let Some(content) = content.upgrade() else {
            return;
        };
        while let Some(row) = content.first_child() {
            content.remove(&row);
        }
        opened.set(opened.get().wrapping_add(1));
        let Some(location) = state.upgrade().and_then(|state| current_location(&state)) else {
            return;
        };
        let request = Request {
            state: state.clone(),
            browser: browser.clone(),
            popover: popover.downgrade(),
            content: content.downgrade(),
            location,
            opened: opened.clone(),
            opening: opened.get(),
        };
        glib::MainContext::default().spawn_local(request.fill());
    });
}

fn current_location(state: &PreviewState) -> Option<Location> {
    state
        .current
        .borrow()
        .as_ref()
        .map(|entry| entry.location.clone())
}

struct Request {
    state: Weak<PreviewState>,
    browser: Weak<Browser>,
    popover: glib::WeakRef<gtk::Popover>,
    content: glib::WeakRef<gtk::Box>,
    location: Location,
    opened: Rc<Cell<u64>>,
    opening: u64,
}

impl Request {
    async fn fill(self) {
        let file = gio_file_for_location(&self.location);
        let Ok(info) = file
            .query_info_future(
                gio::FILE_ATTRIBUTE_STANDARD_CONTENT_TYPE,
                gio::FileQueryInfoFlags::NONE,
                glib::Priority::DEFAULT,
            )
            .await
        else {
            return;
        };
        let content_type = info
            .content_type()
            .map(|kind| kind.to_string())
            .unwrap_or_default();
        let history = crate::ui::recent_apps::read().await.unwrap_or_default();
        let requires_uris =
            crate::ui::open_with::requires_uri_handlers(std::slice::from_ref(&file));
        let choices =
            crate::ui::open_with::choices_for_type(&history, &content_type, requires_uris);
        let Some(content) = self.content.upgrade() else {
            return;
        };
        if self.opened.get() != self.opening {
            return;
        }
        let this = Rc::new(Launch {
            request: self,
            file,
            content_type,
            choices,
        });
        for app in this.choices.suggested() {
            let row = context_menu_app_option(app);
            let launch = this.clone();
            let app = app.clone();
            row.connect_clicked(move |_| launch.with(&app));
            content.append(&row);
        }
        let other = context_menu_option(
            crate::assets::icons::EXTERNAL_LINK,
            "Other Applications",
            ContextHint::None,
        );
        let launch = this.clone();
        other.connect_clicked(move |_| launch.choose());
        content.append(&other);
    }
}

struct Launch {
    request: Request,
    file: gio::File,
    content_type: String,
    choices: crate::ui::open_with::Choices,
}

impl Launch {
    /// Pauses the preview and returns where its video stopped.
    fn hand_off(&self) -> Option<std::time::Duration> {
        if let Some(popover) = self.request.popover.upgrade() {
            popover.popdown();
        }
        let state = self.request.state.upgrade()?;
        PreviewDrawer { state }.prepare_handoff(&self.request.location)
    }

    fn with(&self, app: &gio::AppInfo) {
        let position = self.hand_off();
        let Some(state) = self.request.state.upgrade() else {
            return;
        };
        let context = crate::ui::launch_context::for_display(&state.pane.display());
        if let Err(error) = crate::ui::open_with::launch_at(
            app,
            &self.file,
            &self.content_type,
            position,
            Some(&context),
        ) {
            tracing::warn!(%error, "could not open the previewed file");
        }
    }

    fn choose(&self) {
        self.hand_off();
        let Some(state) = self.request.state.upgrade() else {
            return;
        };
        let browser = self.request.browser.clone();
        crate::ui::open_with::show(
            &state.pane,
            vec![self.file.clone()],
            vec![self.content_type.clone()],
            self.choices.clone(),
            crate::ui::open_with::OpenWithContext::Explicit,
            Rc::new(move || {
                if let Some(browser) = browser.upgrade() {
                    browser.focus_active();
                }
            }),
        );
    }
}
