// SPDX-License-Identifier: MIT

//! Folders and files: startup folder and tabs, folder colors and icons, devices, drops, dates, and updates.

use super::*;

impl PreferenceManager {
    pub fn folder_peeking(&self) -> bool {
        self.preferences.borrow().folder_peeking
    }

    pub fn set_folder_peeking(&self, enabled: bool) {
        self.preferences.borrow_mut().folder_peeking = enabled;
        self.save_preferences();
    }

    /// The saved value of the symbol this item itself was given.
    pub fn custom_icon(&self, path: &Path) -> Option<String> {
        let style = self.item_style(path);
        style.symbol()?;
        style.icon
    }

    pub fn watch_network_folders(&self) -> bool {
        self.preferences.borrow().watch_network_folders
    }

    pub fn set_watch_network_folders(&self, enabled: bool) {
        self.preferences.borrow_mut().watch_network_folders = enabled;
        self.save_preferences();
    }

    pub fn verify_copies(&self) -> bool {
        self.preferences.borrow().verify_copies
    }

    pub fn set_verify_copies(&self, enabled: bool) {
        self.preferences.borrow_mut().verify_copies = enabled;
        self.save_preferences();
    }

    pub fn notify_when_finished(&self) -> bool {
        self.preferences.borrow().notify_when_finished
    }

    pub fn set_notify_when_finished(&self, enabled: bool) {
        self.preferences.borrow_mut().notify_when_finished = enabled;
        self.save_preferences();
    }

    pub fn watch_folder_rules(&self) -> bool {
        self.preferences.borrow().watch_folder_rules
    }

    pub fn set_watch_folder_rules(&self, enabled: bool) {
        self.preferences.borrow_mut().watch_folder_rules = enabled;
        self.save_preferences();
    }

    pub fn git_in_projects(&self) -> bool {
        self.preferences.borrow().git_in_projects
    }

    pub fn set_git_in_projects(&self, enabled: bool) {
        self.preferences.borrow_mut().git_in_projects = enabled;
        self.save_preferences();
    }

    pub(crate) fn new_file_dots(&self) -> NewFileDots {
        self.preferences.borrow().new_file_dots
    }

    pub(crate) fn set_new_file_dots(&self, dots: NewFileDots) {
        self.preferences.borrow_mut().new_file_dots = dots;
        self.save_preferences();
    }

    pub(crate) fn hidden_menu_rows(&self) -> Vec<String> {
        self.preferences.borrow().hidden_menu_rows.clone()
    }

    pub(crate) fn set_hidden_menu_rows(&self, rows: Vec<String>) {
        self.preferences.borrow_mut().hidden_menu_rows = rows;
        self.save_preferences();
    }

    pub fn learn_from_moves(&self) -> bool {
        self.preferences.borrow().learn_from_moves
    }

    pub fn set_learn_from_moves(&self, enabled: bool) {
        self.preferences.borrow_mut().learn_from_moves = enabled;
        self.save_preferences();
    }

    pub fn swipe_navigation(&self) -> bool {
        self.preferences.borrow().swipe_navigation
    }

    pub fn set_swipe_navigation(&self, enabled: bool) {
        self.preferences.borrow_mut().swipe_navigation = enabled;
        self.save_preferences();
    }

    pub fn welcomed(&self) -> bool {
        self.preferences.borrow().welcomed
    }

    pub fn set_welcomed(&self, enabled: bool) {
        self.preferences.borrow_mut().welcomed = enabled;
        self.save_preferences();
    }

    pub fn expand_folders(&self) -> bool {
        self.preferences.borrow().expand_folders
    }

    pub fn set_expand_folders(&self, enabled: bool) {
        self.preferences.borrow_mut().expand_folders = enabled;
        self.save_preferences();
    }

    pub fn copy_one_at_a_time(&self) -> bool {
        self.preferences.borrow().copy_one_at_a_time
    }

    pub fn set_copy_one_at_a_time(&self, enabled: bool) {
        self.preferences.borrow_mut().copy_one_at_a_time = enabled;
        self.save_preferences();
    }

    /// Whether List view shows how much space folders take instead of their item count.
    pub fn folder_sizes(&self) -> bool {
        self.preferences.borrow().folder_sizes
    }

    pub fn set_folder_sizes(&self, enabled: bool) {
        self.preferences.borrow_mut().folder_sizes = enabled;
        self.save_preferences();
    }

    /// Whether the sidebar's Trash menu offers Free up space.
    pub fn free_up_space(&self) -> bool {
        self.preferences.borrow().free_up_space
    }

    pub fn set_free_up_space(&self, enabled: bool) {
        self.preferences.borrow_mut().free_up_space = enabled;
        self.save_preferences();
    }

    /// Whether a drive's menu offers Recover deleted files.
    pub fn recover_deleted_files(&self) -> bool {
        self.preferences.borrow().recover_deleted_files
    }

    pub fn set_recover_deleted_files(&self, enabled: bool) {
        self.preferences.borrow_mut().recover_deleted_files = enabled;
        self.save_preferences();
    }

    /// Whether Send to offers sending files to a phone on the same network.
    pub fn send_to_phone(&self) -> bool {
        self.preferences.borrow().send_to_phone
    }

    pub fn set_send_to_phone(&self, enabled: bool) {
        self.preferences.borrow_mut().send_to_phone = enabled;
        self.save_preferences();
    }

    /// Whether a folder's menu offers sharing it on the network.
    pub fn share_on_network(&self) -> bool {
        self.preferences.borrow().share_on_network
    }

    pub fn set_share_on_network(&self, enabled: bool) {
        self.preferences.borrow_mut().share_on_network = enabled;
        self.save_preferences();
    }

    /// Whether SFE offers security scans. While off, nothing of them runs.
    pub fn security_scans(&self) -> bool {
        self.preferences.borrow().security_scans
    }

    pub fn set_security_scans(&self, enabled: bool) {
        self.preferences.borrow_mut().security_scans = enabled;
        self.save_preferences();
    }

    /// Whether jump to folder also lists the folders zoxide ranks.
    pub fn zoxide_folders(&self) -> bool {
        self.preferences.borrow().zoxide_folders
    }

    pub fn set_zoxide_folders(&self, enabled: bool) {
        self.preferences.borrow_mut().zoxide_folders = enabled;
        self.save_preferences();
    }

    pub fn default_directory(&self) -> Option<PathBuf> {
        self.preferences.borrow().default_directory.clone()
    }

    pub fn set_default_directory(&self, path: Option<PathBuf>) {
        self.preferences.borrow_mut().default_directory = path;
        self.save_preferences();
    }

    pub fn previous_folder_app(&self) -> Option<String> {
        self.preferences.borrow().previous_folder_app.clone()
    }

    pub fn set_previous_folder_app(&self, app: Option<String>) {
        self.preferences.borrow_mut().previous_folder_app = app;
        self.save_preferences();
    }

    pub fn restore_tabs(&self) -> bool {
        self.preferences.borrow().restore_tabs
    }

    pub fn set_restore_tabs(&self, enabled: bool) {
        self.preferences.borrow_mut().restore_tabs = enabled;
        if !enabled {
            super::super::tabs_session::remove();
        }
        self.save_preferences();
    }

    pub(in crate::ui) fn device_label(&self, device_id: &str) -> Option<String> {
        self.preferences
            .borrow()
            .device_labels
            .get(device_id)
            .filter(|label| !label.trim().is_empty() && is_storable_label(label))
            .cloned()
    }

    pub(in crate::ui) fn set_device_label(&self, device_id: &str, label: &str) {
        let label = label.trim();
        if device_id.is_empty() || !is_storable_label(label) {
            return;
        }
        {
            let mut preferences = self.preferences.borrow_mut();
            if label.is_empty() {
                preferences.device_labels.remove(device_id);
            } else {
                preferences
                    .device_labels
                    .insert(device_id.to_owned(), label.to_owned());
            }
        }
        self.save_preferences();
    }

    pub(in crate::ui) fn send_to_recent_destinations(&self, device_id: &str) -> Vec<PathBuf> {
        self.preferences
            .borrow()
            .send_to_recent_destinations
            .get(device_id)
            .cloned()
            .unwrap_or_default()
    }

    pub(in crate::ui) fn remember_send_to_destination(
        &self,
        device_id: &str,
        relative_path: &Path,
        remove_relative_path: Option<&Path>,
    ) {
        if !is_valid_send_to_relative_path(relative_path) {
            return;
        }
        {
            let mut preferences = self.preferences.borrow_mut();
            let recent = preferences
                .send_to_recent_destinations
                .entry(device_id.to_owned())
                .or_default();
            recent.retain(|path| {
                path != relative_path && Some(path.as_path()) != remove_relative_path
            });
            recent.insert(0, relative_path.to_path_buf());
            recent.truncate(SEND_TO_RECENT_DESTINATIONS_LIMIT);
        }
        self.save_preferences();
    }

    pub fn open_folder_after_drop(&self) -> bool {
        self.preferences.borrow().open_folder_after_drop
    }

    pub fn set_open_folder_after_drop(&self, enabled: bool) {
        self.preferences.borrow_mut().open_folder_after_drop = enabled;
        self.save_preferences();
    }

    pub fn date_format(&self) -> crate::util::DateFormat {
        crate::util::DateFormat::parse(&self.preferences.borrow().date_format)
    }

    pub fn set_date_format(&self, format: crate::util::DateFormat) {
        if self.date_format() == format {
            return;
        }
        self.preferences.borrow_mut().date_format = format.as_str().to_owned();
        crate::util::set_date_format(format);
        self.save_preferences();
    }

    pub fn cross_volume_drop_strategy(&self) -> CrossVolumeDropStrategy {
        CrossVolumeDropStrategy::parse(&self.preferences.borrow().cross_volume_drop_strategy)
    }

    pub fn set_cross_volume_drop_strategy(&self, strategy: CrossVolumeDropStrategy) {
        if self.cross_volume_drop_strategy() == strategy {
            return;
        }
        self.preferences.borrow_mut().cross_volume_drop_strategy = strategy.as_str().to_owned();
        self.save_preferences();
    }

    pub fn checks_for_updates(&self) -> bool {
        self.preferences.borrow().check_for_updates
    }

    pub fn set_checks_for_updates(&self, enabled: bool) {
        self.preferences.borrow_mut().check_for_updates = enabled;
        self.save_preferences();
    }
}

/// Device labels are short single-line names.
fn is_storable_label(label: &str) -> bool {
    label.chars().count() <= 255 && !label.chars().any(char::is_control)
}
