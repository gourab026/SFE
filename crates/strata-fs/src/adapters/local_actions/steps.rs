// SPDX-License-Identifier: MIT

//! Finds the actions a macro lists, so it runs them as they are saved now.

use crate::model::ActionRuntime;
use crate::services::actions::ActionStoreError;
use crate::services::{ActionAvailability, ActionHandle, ActionProgram};

pub(super) fn resolve(actions: &mut [ActionHandle]) {
    let resolved: Vec<_> = actions
        .iter()
        .enumerate()
        .filter(|(_, action)| action.definition.run.runtime == ActionRuntime::Steps)
        .map(|(index, action)| (index, availability(action, actions)))
        .collect();
    for (index, availability) in resolved {
        actions[index].availability = availability;
    }
}

fn availability(action: &ActionHandle, all: &[ActionHandle]) -> ActionAvailability {
    let steps = &action.definition.run.steps;
    match steps.iter().map(|id| step(id, all)).collect() {
        Ok(steps) => ActionAvailability::Available(ActionProgram::Steps(steps)),
        Err(error) => ActionAvailability::Unavailable {
            reason: error.user_message(),
        },
    }
}

/// An action that is off may be an import nobody has reviewed, so a macro never runs it.
fn step(id: &str, all: &[ActionHandle]) -> Result<ActionHandle, ActionStoreError> {
    let action = all
        .iter()
        .find(|action| action.id() == id)
        .ok_or_else(|| ActionStoreError::MissingStep(id.to_owned()))?;
    let name = || action.name().to_owned();
    if action.definition.run.runtime == ActionRuntime::Steps {
        return Err(ActionStoreError::StepIsMacro(name()));
    }
    if !action.definition.enabled {
        return Err(ActionStoreError::StepTurnedOff(name()));
    }
    if let Some(reason) = action.unavailable_reason() {
        return Err(ActionStoreError::StepUnavailable {
            name: name(),
            reason: reason.to_owned(),
        });
    }
    Ok(action.clone())
}
