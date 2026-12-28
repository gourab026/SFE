// SPDX-License-Identifier: MIT

//! The frame the project dialogs share, and the small ones that only take text.

use std::{cell::RefCell, rc::Rc};

use gtk::{gio, prelude::*};

use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::projects::{Item, Project, Snippet, clean_name, parse_link},
    ui::{
        controls::{
            ModalLayout, ModalTone, form_entry, form_error_label, form_label,
            message_dialog_layout, modal_layout,
        },
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus, submit_on_enter,
        },
    },
};

pub(in crate::ui) type Close = Rc<dyn Fn()>;

/// Shows `layout` over the window and returns what closes it. A click outside
/// does not, so typed text is not lost by accident.
pub(in crate::ui) fn present(
    anchor: &impl IsA<gtk::Widget>,
    layout: &ModalLayout,
) -> Option<Close> {
    let ModalHost {
        overlay,
        blurred_root,
    } = ModalHost::blurred_for(anchor)?;
    let layer = modal_layer(
        &layout.content,
        &overlay,
        blurred_root.clone(),
        Some(Rc::new(|| true)),
    );
    remember_modal_focus(&layer, &overlay);
    overlay.add_overlay(&layer);
    let weak = layer.downgrade();
    let close: Close = Rc::new(move || {
        if let Some(layer) = weak.upgrade() {
            dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref());
        }
    });
    for button in [&layout.close, &layout.cancel] {
        let close = close.clone();
        button.connect_clicked(move |_| close());
    }
    let escaped = close.clone();
    close_on_escape(&layer, move || escaped());
    submit_on_enter(&layout.body, &layout.confirm);
    focus_modal_layer(&layer);
    Some(close)
}

/// A labelled entry in a dialog's body.
pub(super) fn labelled_entry(body: &gtk::Box, label: &str, placeholder: &str) -> gtk::Entry {
    let label = form_label(&tr(label));
    let entry = form_entry();
    if !placeholder.is_empty() {
        entry.set_placeholder_text(Some(placeholder));
    }
    crate::ui::accessibility::set_label(&entry, &label.text());
    body.append(&label);
    body.append(&entry);
    entry
}

pub(in crate::ui) fn error_label(body: &gtk::Box) -> gtk::Label {
    let error = form_error_label();
    error.set_wrap(true);
    error.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    body.append(&error);
    error
}

pub(in crate::ui) fn show_error(error: &gtk::Label, message: &str) {
    error.set_text(&tr(message));
    error.set_visible(true);
}

pub(super) fn add_link(anchor: &impl IsA<gtk::Widget>, project: &str) {
    let layout = modal_layout(
        icons::LINK,
        &tr("Add a link"),
        &tr("It opens in your browser or the app that handles it"),
        &tr("Add"),
    );
    let address = labelled_entry(&layout.body, "Address", "https://");
    let name = labelled_entry(&layout.body, "Name (optional)", "");
    let error = error_label(&layout.body);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    let (anchor, project) = (anchor.as_ref().downgrade(), project.to_owned());
    layout.confirm.connect_clicked(move |_| {
        let Some(link) = parse_link(&address.text()) else {
            show_error(&error, "Enter a web address such as example.com");
            return;
        };
        if let Some(anchor) = anchor.upgrade() {
            super::add_items(
                &anchor,
                &project,
                vec![Item::link(link, clean_name(&name.text()))],
            );
        }
        close();
    });
}

pub(super) fn add_snippet(anchor: &impl IsA<gtk::Widget>, project: &str) {
    let layout = modal_layout(
        icons::COPY,
        &tr("Add a snippet"),
        &tr("Text you copy often, such as a command or a reply"),
        &tr("Add"),
    );
    let title = labelled_entry(&layout.body, "Name", "");
    let label = form_label(&tr("Text"));
    let (scroll, text) = text_area(90);
    crate::ui::accessibility::set_label(&text, &label.text());
    layout.body.append(&label);
    layout.body.append(&scroll);
    let error = error_label(&layout.body);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    let (anchor, project) = (anchor.as_ref().downgrade(), project.to_owned());
    layout.confirm.connect_clicked(move |_| {
        let contents = buffer_text(&text.buffer());
        let Some(title) = clean_name(&title.text()).filter(|_| !contents.trim().is_empty()) else {
            show_error(&error, "Enter a name and some text");
            return;
        };
        if let Some(anchor) = anchor.upgrade() {
            super::update(&anchor, &project, move |project| {
                project.snippets.push(Snippet {
                    title,
                    text: contents,
                });
            });
        }
        close();
    });
}

/// A plain text area that leaves Tab to move between controls.
pub(in crate::ui) fn text_area(height: i32) -> (gtk::ScrolledWindow, gtk::TextView) {
    let text = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .top_margin(8)
        .bottom_margin(8)
        .left_margin(10)
        .right_margin(10)
        .build();
    text.add_css_class("project-text");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&text)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(height)
        .max_content_height(height * 3)
        .propagate_natural_height(true)
        .build();
    scroll.add_css_class("project-text-frame");
    (scroll, text)
}

pub(in crate::ui) fn buffer_text(buffer: &gtk::TextBuffer) -> String {
    let (start, end) = buffer.bounds();
    buffer.text(&start, &end, false).into()
}

pub(super) fn confirm_delete(anchor: &impl IsA<gtk::Widget>, project: &Project) {
    let layout = message_dialog_layout(
        icons::TRASH,
        &rust_i18n::t!("Delete “%{name}”?", name = project.name),
        &tr(
            "This removes the project with its notes and checklist. Your files stay where they are.",
        ),
        &tr("Delete project"),
        ModalTone::Danger,
    );
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    let (anchor, id) = (anchor.as_ref().downgrade(), project.id.clone());
    layout.confirm.connect_clicked(move |_| {
        close();
        if let Some(anchor) = anchor.upgrade() {
            super::activity::forget(&id);
            let id = id.clone();
            super::save(&anchor, move |projects| {
                projects.retain(|project| project.id != id);
            });
        }
    });
}

/// Asks for a local folder and passes it on once chosen.
pub(in crate::ui) fn choose_folder(
    anchor: &impl IsA<gtk::Widget>,
    title: &str,
    chosen: impl FnOnce(Location) + 'static,
) {
    let window = anchor.as_ref().root().and_downcast::<gtk::Window>();
    gtk::FileDialog::builder()
        .title(tr(title))
        .modal(true)
        .build()
        .select_folder(window.as_ref(), gio::Cancellable::NONE, move |result| {
            if let Some(location) = result
                .ok()
                .and_then(|folder| crate::adapters::location_for_file(&folder))
            {
                chosen(location);
            }
        });
}

/// Asks for one or more files and passes them on once chosen.
pub(super) fn choose_files(
    anchor: &impl IsA<gtk::Widget>,
    title: &str,
    chosen: impl FnOnce(Vec<Location>) + 'static,
) {
    let window = anchor.as_ref().root().and_downcast::<gtk::Window>();
    gtk::FileDialog::builder()
        .title(tr(title))
        .modal(true)
        .build()
        .open_multiple(window.as_ref(), gio::Cancellable::NONE, move |result| {
            let Ok(files) = result else {
                return;
            };
            let locations: Vec<_> = files
                .iter::<gio::File>()
                .flatten()
                .filter_map(|file| crate::adapters::location_for_file(&file))
                .collect();
            if !locations.is_empty() {
                chosen(locations);
            }
        });
}

/// A button that shows the folder chosen with it.
pub(super) struct FolderField {
    folder: Rc<RefCell<Option<Location>>>,
    button: gtk::Button,
}

impl FolderField {
    pub(super) fn new(body: &gtk::Box, label: &str) -> Self {
        let heading = form_label(&tr(label));
        let button = gtk::Button::with_label(&tr("Choose folder…"));
        button.add_css_class("action-dialog-cancel");
        button.set_halign(gtk::Align::Start);
        body.append(&heading);
        body.append(&button);
        let folder: Rc<RefCell<Option<Location>>> = Rc::default();
        let (kept, title) = (folder.clone(), label.to_owned());
        button.connect_clicked(move |button| {
            let (kept, shown) = (kept.clone(), button.clone());
            choose_folder(button, &title, move |location| {
                if let Some(path) = location.native_path() {
                    shown.set_label(&crate::ui::settings::abbreviate_home(path));
                    kept.replace(Some(location));
                }
            });
        });
        Self { folder, button }
    }

    pub(super) fn set(&self, path: Option<std::path::PathBuf>) {
        if let Some(path) = path {
            self.button
                .set_label(&crate::ui::settings::abbreviate_home(&path));
            self.folder.replace(Some(Location::local(path)));
        }
    }

    pub(super) fn folder(&self) -> Option<Location> {
        self.folder.borrow().clone()
    }
}
