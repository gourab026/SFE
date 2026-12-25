// SPDX-License-Identifier: MIT

//! The dialog that puts saved and ready-made actions in order as one macro.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use gtk::{glib, prelude::*};

use super::{
    ActionDefinition, ActionRuntime, EditorMode, ExecutionMode, ModalHost, PageState, action_icon,
    close_on_escape, dismisser, draft_definition, modal_layer, modal_layout, ready_made,
};
use crate::{
    assets::{self, icons},
    i18n::tr,
    model::{ActionConditions, action::examples::ready_made_actions, suggest_id},
    services::{ActionRegistry, ActionWriteRequest},
    ui::{
        accessibility,
        controls::{form_entry, form_error_label, form_label, menu_action},
    },
};

const DEFAULT_ICON: &str = "play";
const MENU_HEIGHT: i32 = 270;

pub(super) fn open(
    state: &Rc<PageState>,
    anchor: &gtk::Button,
    mode: EditorMode,
    definition: ActionDefinition,
) {
    let Some(host) = ModalHost::blurred_for(anchor) else {
        return;
    };
    let (title, confirm) = match mode {
        EditorMode::Create => ("New macro", "Create macro"),
        EditorMode::Edit => ("Edit macro", "Save changes"),
    };
    let layout = modal_layout(
        action_icon(definition.icon.as_deref()),
        &tr(title),
        &tr("Runs several actions in order, as one action"),
        &tr(confirm),
    );
    let form = MacroForm::new(state.registry.clone(), mode, definition);
    layout.body.append(&form.root);
    let layer = modal_layer(
        &layout.content,
        &host.overlay,
        host.blurred_root.clone(),
        Some(Rc::new(|| true)),
    );
    let dismiss = dismisser(&layer, &host);
    for button in [&layout.cancel, &layout.close] {
        let dismiss = dismiss.clone();
        button.connect_clicked(move |_| dismiss());
    }
    let escape_dismiss = dismiss.clone();
    close_on_escape(&layer, move || escape_dismiss());
    let name = form.name.clone();
    layout
        .confirm
        .connect_clicked(move |confirm| form.save(confirm, dismiss.clone()));
    host.overlay.add_overlay(&layer);
    name.grab_focus();
}

pub(super) fn draft() -> ActionDefinition {
    let mut definition = draft_definition(ActionRuntime::Steps, ExecutionMode::WholeSelection);
    definition.run.entrypoint = None;
    definition.icon = Some(DEFAULT_ICON.to_owned());
    definition
}

pub(super) struct MacroForm {
    pub(super) root: gtk::Box,
    pub(super) name: gtk::Entry,
    list: gtk::Box,
    error: gtk::Label,
    registry: Rc<ActionRegistry>,
    mode: EditorMode,
    original: ActionDefinition,
    steps: RefCell<Vec<String>>,
}

/// An action a macro can run.
#[derive(Clone)]
struct Choice {
    id: String,
    name: String,
    icon: Option<String>,
    when: ActionConditions,
}

#[derive(Clone, Copy, PartialEq)]
enum Move {
    Up,
    Down,
}

impl MacroForm {
    pub(super) fn new(
        registry: Rc<ActionRegistry>,
        mode: EditorMode,
        original: ActionDefinition,
    ) -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let label = form_label(&tr("Name"));
        let name = form_entry();
        name.set_text(&original.name);
        accessibility::set_label(&name, &label.text());
        root.append(&label);
        root.append(&name);
        root.append(&form_label(&tr("Steps")));
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.add_css_class("settings-group");
        list.set_overflow(gtk::Overflow::Hidden);
        root.append(&list);
        let add = gtk::Button::with_label(&tr("Add step…"));
        add.add_css_class("settings-action-button");
        add.set_halign(gtk::Align::Start);
        root.append(&add);
        root.append(&note(
            "Each step works on the files the step before it made. If a step fails, the rest do not run.",
        ));
        let error = form_error_label();
        error.set_wrap(true);
        root.append(&error);
        let form = Rc::new(Self {
            root,
            name,
            list,
            error,
            registry,
            mode,
            steps: RefCell::new(original.run.steps.clone()),
            original,
        });
        let weak = Rc::downgrade(&form);
        add.connect_clicked(move |button| {
            if let Some(form) = weak.upgrade() {
                form.show_choices(button);
            }
        });
        form.render();
        form
    }

    /// Saved actions first, then the ready-made ones that are not added yet.
    fn choices(&self) -> Vec<Choice> {
        let catalog = self.registry.catalog();
        let saved = catalog.actions().iter().filter(|action| {
            action.definition.enabled
                && action.is_available()
                && action.definition.run.runtime != ActionRuntime::Steps
        });
        let ready_made = ready_made_actions()
            .iter()
            .filter(|example| catalog.actions().iter().all(|it| it.id() != example.id))
            .map(|example| ready_made::request(example).definition);
        saved
            .map(|action| action.definition.clone())
            .chain(ready_made)
            .map(Choice::from)
            .collect()
    }

    /// A step that is gone or off still shows, so it can be replaced.
    fn choice(&self, id: &str) -> Option<Choice> {
        let catalog = self.registry.catalog();
        catalog
            .actions()
            .iter()
            .find(|action| action.id() == id)
            .map(|action| action.definition.clone())
            .or_else(|| {
                ready_made_actions()
                    .iter()
                    .find(|example| example.id == id)
                    .map(|example| ready_made::request(example).definition)
            })
            .map(Choice::from)
    }

    fn show_choices(self: &Rc<Self>, button: &gtk::Button) {
        let menu = accessibility::menu_box();
        menu.add_css_class("folder-context-menu");
        let scroll = gtk::ScrolledWindow::builder()
            .child(&menu)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .propagate_natural_width(true)
            .max_content_height(MENU_HEIGHT)
            .build();
        scroll.add_css_class("context-menu-scroll");
        let popover = gtk::Popover::builder()
            .child(&scroll)
            .has_arrow(false)
            .build();
        popover.add_css_class("folder-context-popover");
        for choice in self.choices() {
            let option = menu_action(&choice.name);
            let (form, shown) = (Rc::downgrade(self), popover.downgrade());
            option.connect_clicked(move |_| {
                if let Some(popover) = shown.upgrade() {
                    popover.popdown();
                }
                if let Some(form) = form.upgrade() {
                    form.add_step(&choice.id);
                }
            });
            menu.append(&option);
        }
        popover.set_parent(button);
        popover.connect_closed(|popover| popover.unparent());
        popover.popup();
    }

    pub(super) fn add_step(self: &Rc<Self>, id: &str) {
        self.steps.borrow_mut().push(id.to_owned());
        self.error.set_visible(false);
        self.render();
    }

    fn move_step(self: &Rc<Self>, index: usize, direction: Move) {
        let target = match direction {
            Move::Up => index.checked_sub(1),
            Move::Down => Some(index + 1).filter(|next| *next < self.steps.borrow().len()),
        };
        let Some(target) = target else {
            return;
        };
        self.steps.borrow_mut().swap(index, target);
        self.render();
        self.focus_step(target);
    }

    fn remove_step(self: &Rc<Self>, index: usize) {
        self.steps.borrow_mut().remove(index);
        self.render();
        self.focus_step(index.saturating_sub(1));
    }

    fn focus_step(&self, index: usize) {
        let mut row = self.list.first_child();
        for _ in 0..index {
            row = row.and_then(|row| row.next_sibling());
        }
        if let Some(row) = row {
            row.child_focus(gtk::DirectionType::TabForward);
        }
    }

    fn render(self: &Rc<Self>) {
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let steps = self.steps.borrow().clone();
        for (index, id) in steps.iter().enumerate() {
            self.list.append(&self.row(index, steps.len(), id));
        }
        self.list.set_visible(!steps.is_empty());
    }

    fn row(self: &Rc<Self>, index: usize, total: usize, id: &str) -> gtk::Box {
        let choice = self.choice(id);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.add_css_class("settings-option");
        let number = gtk::Label::new(Some(&crate::i18n::integer(index as u64 + 1)));
        number.add_css_class("settings-option-description");
        row.append(&number);
        let icon = choice.as_ref().and_then(|choice| choice.icon.as_deref());
        row.append(&assets::text_icon(action_icon(icon), assets::NAV_ICON_PX));
        let name = choice.map_or_else(|| id.to_owned(), |choice| choice.name);
        let title = gtk::Label::new(Some(&name));
        title.set_xalign(0.0);
        title.set_hexpand(true);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.add_css_class("settings-option-title");
        row.append(&title);
        let up = self.row_button("Move up", icons::ARROW_UP, move |form| {
            form.move_step(index, Move::Up);
        });
        up.set_sensitive(index > 0);
        let down = self.row_button("Move down", icons::ARROW_DOWN, move |form| {
            form.move_step(index, Move::Down);
        });
        down.set_sensitive(index + 1 < total);
        let remove = self.row_button("Remove step", icons::TRASH, move |form| {
            form.remove_step(index);
        });
        for button in [up, down, remove] {
            row.append(&button);
        }
        row
    }

    fn row_button(
        self: &Rc<Self>,
        label: &str,
        icon: &str,
        pressed: impl Fn(&Rc<Self>) + 'static,
    ) -> gtk::Button {
        let label = tr(label);
        let image = assets::text_icon(icon, assets::CHROME_ICON_PX);
        image.set_halign(gtk::Align::Center);
        let button = gtk::Button::builder()
            .child(&image)
            .tooltip_text(&label)
            .valign(gtk::Align::Center)
            .build();
        accessibility::set_label(&button, &label);
        button.add_css_class("settings-action-button");
        button.add_css_class("settings-action-icon-button");
        let weak: Weak<Self> = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(form) = weak.upgrade() {
                pressed(&form);
            }
        });
        button
    }

    /// The macro appears for the files its first step accepts.
    pub(super) fn read(&self) -> Result<ActionDefinition, String> {
        let mut definition = self.original.clone();
        definition.name = self.name.text().trim().to_owned();
        if self.mode == EditorMode::Create {
            definition.id = self.free_id(&definition.name);
        }
        definition.run.steps = self.steps.borrow().clone();
        let first = definition.run.steps.first();
        if first != self.original.run.steps.first()
            && let Some(choice) = first.and_then(|id| self.choice(id))
        {
            definition.when = choice.when;
        }
        definition
            .validate()
            .map_err(|error| error.user_message())?;
        Ok(definition)
    }

    /// The dialog has no id field, so a taken id gets a number instead of an error.
    fn free_id(&self, name: &str) -> String {
        let base: String = suggest_id(name).chars().take(56).collect();
        let catalog = self.registry.catalog();
        let taken = |id: &str| {
            catalog.actions().iter().any(|action| action.id() == id)
                || catalog
                    .failures()
                    .iter()
                    .any(|failure| failure.directory == id)
                || ready_made_actions().iter().any(|example| example.id == id)
        };
        std::iter::once(base.clone())
            .chain((2..1000).map(|number| format!("{base}-{number}")))
            .find(|id| !taken(id))
            .unwrap_or(base)
    }

    fn save(self: &Rc<Self>, confirm: &gtk::Button, dismiss: Rc<dyn Fn()>) {
        let definition = match self.read() {
            Ok(definition) => definition,
            Err(message) => return self.show_error(&message),
        };
        confirm.set_sensitive(false);
        let (form, confirm) = (self.clone(), confirm.clone());
        glib::spawn_future_local(async move {
            let saved = form.store(definition).await;
            confirm.set_sensitive(true);
            match saved {
                Ok(()) => dismiss(),
                Err(message) => form.show_error(&message),
            }
        });
    }

    /// Adds the ready-made actions the macro uses, then saves the macro itself.
    pub(super) async fn store(&self, definition: ActionDefinition) -> Result<(), String> {
        for example in ready_made_actions() {
            let used = definition.run.steps.iter().any(|id| id == example.id);
            let catalog = self.registry.catalog();
            if used && catalog.actions().iter().all(|it| it.id() != example.id) {
                self.registry
                    .create(ready_made::request(example))
                    .await
                    .map_err(|error| error.user_message())?;
            }
        }
        let request = ActionWriteRequest {
            definition,
            script: None,
        };
        match self.mode {
            EditorMode::Create => self.registry.create(request).await,
            EditorMode::Edit => self.registry.write(request).await,
        }
        .map_err(|error| error.user_message())
    }

    fn show_error(&self, message: &str) {
        self.error.set_text(message);
        self.error.set_visible(true);
    }
}

impl From<ActionDefinition> for Choice {
    fn from(definition: ActionDefinition) -> Self {
        Self {
            id: definition.id,
            name: definition.name,
            icon: definition.icon,
            when: definition.when,
        }
    }
}

fn note(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(&tr(text)));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.add_css_class("settings-option-description");
    label
}
