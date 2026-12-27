// SPDX-License-Identifier: MIT

pub mod disk_image;
pub mod font_catalog;
pub mod hand_over;
pub mod icon_packs;
mod install_source;
pub mod integration_catalog;
pub mod meaning_model;
pub mod model_files;
pub mod network_share;
pub mod package_manager;
pub mod pinned_download;
mod release_version;
pub mod text_recognition;
pub mod update_check;
mod update_install;
pub mod user_fonts;
pub mod wallpaper;

pub(crate) use strata_fs::services::*;

pub use install_source::{InstallSource, ManagedInstall, installed_executable, restart_program};
pub use release_version::{BuildKind, Version};
pub use update_check::{
    ReleaseMetadata, ReleaseNotes, UpdateCheck, check_for_updates, fetch_release_notes,
    release_page_url,
};
pub use update_install::deb::{INSTALL_ARGUMENT, install_as_root};
pub use update_install::{InstallCancel, InstallRequest, UpdateInstall, install_update};
