// SPDX-License-Identifier: MIT

//! A quick way to make a project's own custom action from one command.

use gtk::{glib, prelude::*};

use super::dialogs::{error_label, labelled_entry, present, show_error};
use crate::{
    assets::icons,
    i18n::tr,
    model::{
        ACTION_SCHEMA_VERSION, ActionConditions, ActionDefinition, ActionRuntime, ErrorPolicy,
        ExecutionMode, InputKind, MenuPlacement, RunSpec, WorkingDirectory, suggest_id,
    },
    services::{ActionScript, ActionStoreError, ActionWriteRequest, projects::ActionLink},
    ui::controls::modal_layout,
};

const SCRIPT: &str = "main.sh";
const MAX_SAME_NAMES: usize = 50;

pub(super) fn show(anchor: &impl IsA<gtk::Widget>, project: &str) {
    let layout = modal_layout(
        icons::TERMINAL,
        &tr("New command"),
        &tr("Runs in the first folder of the project"),
        &tr("Add"),
    );
    let name = labelled_entry(&layout.body, "Name", "");
    let command = labelled_entry(&layout.body, "Command", "npm run dev");
    let error = error_label(&layout.body);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    let (anchor, project) = (anchor.as_ref().downgrade(), project.to_owned());
    layout.confirm.connect_clicked(move |confirm| {
        let (name, command) = (name.text(), command.text());
        if name.trim().is_empty() || command.trim().is_empty() {
            show_error(&error, "Enter a name and a command");
            return;
        }
        confirm.set_sensitive(false);
        let request = request(name.trim(), command.trim());
        let (confirm, error, close) = (confirm.clone(), error.clone(), close.clone());
        let (anchor, project) = (anchor.clone(), project.clone());
        glib::spawn_future_local(async move {
            match create(request).await {
                Ok(id) => {
                    if let Some(anchor) = anchor.upgrade() {
                        super::update(&anchor, &project, move |project| {
                            project.actions.push(ActionLink { id, on_open: false });
                        });
                    }
                    close();
                }
                Err(failure) => {
                    error.set_text(&failure.user_message());
                    error.set_visible(true);
                    confirm.set_sensitive(true);
                }
            }
        });
    });
}

fn request(name: &str, command: &str) -> ActionWriteRequest {
    ActionWriteRequest {
        definition: ActionDefinition {
            schema_version: ACTION_SCHEMA_VERSION,
            id: suggest_id(name),
            name: name.to_owned(),
            description: Some(command.chars().take(200).collect()),
            icon: Some("terminal".to_owned()),
            enabled: true,
            menu: MenuPlacement::Submenu,
            when: ActionConditions {
                kinds: vec![InputKind::Folder],
                max_items: Some(1),
                ..ActionConditions::default()
            },
            run: RunSpec {
                runtime: ActionRuntime::Bash,
                entrypoint: Some(SCRIPT.to_owned()),
                program: None,
                args: Vec::new(),
                steps: Vec::new(),
                mode: ExecutionMode::WholeSelection,
                on_error: ErrorPolicy::Continue,
                working_directory: WorkingDirectory::Parent,
                confirm: false,
            },
        },
        script: Some(ActionScript {
            file_name: SCRIPT.to_owned(),
            contents: format!("#!/usr/bin/env bash\n{command}\n"),
        }),
    }
}

/// Saves the action under the first free id and returns that id.
async fn create(mut request: ActionWriteRequest) -> Result<String, ActionStoreError> {
    let registry = crate::ui::actions::shared();
    let base = request.definition.id.clone();
    let mut taken = None;
    for number in 1..=MAX_SAME_NAMES {
        if number > 1 {
            let short: String = base.chars().take(60).collect();
            request.definition.id = format!("{short}-{number}");
        }
        match registry.create(request.clone()).await {
            Ok(()) => return Ok(request.definition.id),
            Err(ActionStoreError::AlreadyExists(id)) => taken = Some(id),
            Err(error) => return Err(error),
        }
    }
    Err(ActionStoreError::AlreadyExists(taken.unwrap_or(base)))
}
