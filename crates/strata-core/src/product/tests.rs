// SPDX-License-Identifier: MIT

use std::path::Component;

use super::{APPLICATION_ID, CHOOSER_APPLICATION_ID, DIR_NAME};
use crate::storage;

#[test]
fn config_and_state_dirs_use_sfe_name() {
    for directory in [storage::config_directory(), storage::state_directory()] {
        assert!(directory.ends_with(DIR_NAME), "{}", directory.display());
        assert!(
            !directory
                .components()
                .any(|component| component == Component::Normal("strata".as_ref())),
            "{}",
            directory.display()
        );
    }
}

#[test]
fn application_ids_differ_from_strata() {
    assert_ne!(APPLICATION_ID, "io.github.lgse.Strata");
    assert!(CHOOSER_APPLICATION_ID.starts_with(APPLICATION_ID));
}
