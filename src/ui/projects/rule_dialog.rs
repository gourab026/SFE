// SPDX-License-Identifier: MIT

//! The dialog that adds a folder rule to a project.

use gtk::prelude::*;

use super::dialogs::{FolderField, error_label, labelled_entry, present, show_error};
use crate::{
    assets::icons,
    i18n::tr,
    services::projects::{Rule, parse_extensions, target_for},
    ui::controls::modal_layout,
};

struct RuleForm {
    from: FolderField,
    to: FolderField,
    extensions: gtk::Entry,
    contains: gtk::Entry,
}

impl RuleForm {
    fn new(body: &gtk::Box) -> Self {
        let from = FolderField::new(body, "Look for files in");
        let extensions = labelled_entry(body, "File types (optional)", "pdf, docx");
        let contains = labelled_entry(body, "Name contains (optional)", "");
        let to = FolderField::new(body, "Move them to");
        Self {
            from,
            to,
            extensions,
            contains,
        }
    }

    fn fill(&self, rule: &Rule) {
        self.from.set(rule.source());
        self.to.set(rule.destination());
        self.extensions.set_text(&rule.extensions.join(", "));
        self.contains.set_text(&rule.name_contains);
    }

    fn rule(&self) -> Result<Rule, &'static str> {
        let folders = (self.from.folder(), self.to.folder());
        let (Some(from), Some(to)) = folders else {
            return Err("Choose both folders");
        };
        if from == to {
            return Err("Choose two different folders");
        }
        let (Some(from), Some(to)) = (target_for(&from), target_for(&to)) else {
            return Err("Choose both folders");
        };
        Ok(Rule {
            from,
            to,
            extensions: parse_extensions(&self.extensions.text()),
            name_contains: self.contains.text().trim().to_owned(),
        })
    }
}

/// `proposed` fills the dialog in; nothing is saved until the user confirms.
pub(super) fn show(anchor: &impl IsA<gtk::Widget>, project: &str, proposed: Option<&Rule>) {
    let layout = modal_layout(
        icons::FOLDER_INPUT,
        &tr("New folder rule"),
        &tr("You see the files first and decide when they move"),
        &tr("Add rule"),
    );
    layout.content.add_css_class("wide");
    let form = RuleForm::new(&layout.body);
    if let Some(rule) = proposed {
        form.fill(rule);
    }
    let error = error_label(&layout.body);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    let (anchor, project) = (anchor.as_ref().downgrade(), project.to_owned());
    layout.confirm.connect_clicked(move |_| {
        let rule = match form.rule() {
            Ok(rule) => rule,
            Err(message) => {
                show_error(&error, message);
                return;
            }
        };
        if let Some(anchor) = anchor.upgrade() {
            super::update(&anchor, &project, move |project| project.rules.push(rule));
        }
        close();
    });
}
