// SPDX-License-Identifier: MIT

pub mod font_catalog;
pub mod icon_packs;
mod install_source;
pub mod integration_catalog;
pub mod meaning_model;
pub mod model_files;
pub mod package_manager;
pub mod pinned_download;
mod release_channel;
pub mod text_recognition;
pub mod update_check;
mod update_install;
pub mod user_fonts;

pub(crate) use strata_fs::services::*;

pub use install_source::{InstallSource, ManagedInstall};
pub use install_source::{ensure_self_managed, installed_executable};
// `best_update`, `rollback_target`, and `ReleaseSummary` are deliberately not
// re-exported here: `rollback_target` is the never-downgrade bypass, and only
// `update_check` (which imports them directly from `release_channel`) has any
// business calling it. Widening this re-export would make that bypass
// reachable from UI code.
pub use release_channel::{BuildKind, Channel, Version};
pub use update_check::{
    ReleaseChoice, ReleaseMetadata, ReleaseNotes, UpdateCheck, check_for_updates,
    fetch_release_notes, fetch_releases, resolve_release_commit,
};
pub use update_install::deb::{INSTALL_ARGUMENT, install_as_root};
pub use update_install::{
    InstallCancel, InstallRequest, UpdateInstall, UpdateMethod, install_update, rollback_path,
    update_method,
};
