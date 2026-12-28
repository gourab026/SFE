// SPDX-License-Identifier: MIT

//! Defaults for settings a file omits.

use super::*;
pub(super) use strata_desktop::window_controls::default_window_buttons_visible as default_window_buttons;

impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: "theme".to_owned(),
            theme: "sfe-tide".to_owned(),
            legacy_omarchy_variant: None,
            omarchy_variants: HashMap::new(),
            folder_peeking: false,
            single_click_previews: true,
            columns_mirror_selection: true,
            columns_show_sizes: true,
            render_documents_by_default: true,
            hardware_accelerated_video_previews: None,
            video_preview_backend: default_video_preview_backend(),
            search_open_files_directly: false,
            search_exclusions: Vec::new(),
            picture_text_search: false,
            picture_text_folders: default_picture_text_folders(),
            meaning_search: false,
            meaning_search_folders: default_meaning_search_folders(),
            search_time_limit: default_search_time_limit(),
            search_entry_limit: default_search_entry_limit(),
            type_to_search: true,
            type_to_jump: true,
            arrow_navigation_scoped: false,
            tenxer_mode: false,
            filter_include_subfolders: true,
            show_keybinding_hints: true,
            window_show_close: default_window_buttons(),
            window_show_minimize: default_window_buttons(),
            window_show_maximize: default_window_buttons(),
            reduce_motion: false,
            element_glow: true,
            effect_glitch: false,
            effect_particles: false,
            file_icon_colors: FileIconColors::default(),
            browser_mode: default_browser_mode(),
            browser_density: default_browser_density(),
            browser_density_custom_px: default_density_custom_px(),
            frame_density: default_frame_density(),
            frame_density_custom_px: default_density_custom_px(),
            group_by_type: false,
            columns_file_clicks: default_file_clicks(),
            columns_folder_clicks: default_folder_clicks(),
            icons_file_clicks: default_file_clicks(),
            icons_folder_clicks: default_double_clicks(),
            list_file_clicks: default_file_clicks(),
            list_folder_clicks: default_double_clicks(),
            sidebar_order: default_sidebar_order(),
            sidebar_show_home: true,
            sidebar_show_trash: true,
            sidebar_show_network: true,
            sidebar_show_recent: true,
            sidebar_show_desktop: true,
            sidebar_show_documents: true,
            sidebar_show_downloads: true,
            sidebar_show_music: true,
            sidebar_show_pictures: true,
            sidebar_show_videos: true,
            sidebar_show_overview: true,
            start_in_overview: true,
            sidebar_expanded: true,
            sidebar_pinned_collapsed: true,
            sidebar_sections: Default::default(),
            sidebar_section_order: Vec::new(),
            sidebar_devices_collapsed: true,
            sidebar_tags_collapsed: true,
            sidebar_projects_collapsed: true,
            sidebar_compact: false,
            show_hidden: false,
            text_size: None,
            legacy_text_size: None,
            corner_roundness: CornerRoundness::default(),
            interface_font: None,
            interface_icon_pack: None,
            interface_renderer: InterfaceRenderer::default(),
            language: crate::i18n::Language::default(),
            folders_first: true,
            sort_key: default_sort_key(),
            sort_direction: default_sort_direction(),
            natural_sort: true,
            case_sensitive_sort: false,
            check_for_updates: true,
            preview_muted: false,
            preview_volume: default_full_volume(),
            preview_text_wrap: true,
            unit_system: UnitSystem::Metric,
            preview_autoplay: false,
            preview_video_start: 0,
            watch_network_folders: true,
            verify_copies: false,
            notify_when_finished: true,
            learn_from_moves: true,
            new_file_dots: NewFileDots::default(),
            hidden_menu_rows: Vec::new(),
            welcomed: false,
            swipe_navigation: true,
            expand_folders: true,
            watch_folder_rules: true,
            git_in_projects: true,
            copy_one_at_a_time: false,
            folder_sizes: false,
            free_up_space: false,
            recover_deleted_files: false,
            send_to_phone: false,
            share_on_network: false,
            security_scans: false,
            zoxide_folders: true,
            thumbnail_workers: crate::sandbox::browser::default_worker_limit(),
            show_thumbnails: true,
            stl_thumbnails: false,
            network_thumbnails: false,
            icons_thumbnail_size: default_icons_thumbnail_size(),
            chooser_column_width: None,
            browser_column_width: None,
            cross_volume_drop_strategy: default_cross_volume_drop_strategy(),
            open_folder_after_drop: false,
            date_format: default_date_format(),
            default_directory: None,
            previous_folder_app: None,
            restore_tabs: true,
            remember_folder_views: true,
            folder_colors: HashMap::new(),
            custom_icons: HashMap::new(),
            folder_styles: BTreeMap::new(),
            folder_rules: BTreeMap::new(),
            send_to_recent_destinations: HashMap::new(),
            device_labels: HashMap::new(),
            chooser_list_columns: None,
            browser_list_columns: None,
            list_column_order: default_list_column_order(),
            list_hidden_columns: Vec::new(),
            list_shown_columns: Vec::new(),
            keymap: KeymapOverrides::default(),
        }
    }
}

/// The Pictures folder, when the desktop names one.
pub(super) fn default_picture_text_folders() -> Vec<String> {
    glib::user_special_dir(glib::UserDirectory::Pictures)
        .and_then(|path| path.to_str().map(str::to_owned))
        .into_iter()
        .collect()
}

/// The Documents folder, when the desktop names one.
pub(super) fn default_meaning_search_folders() -> Vec<String> {
    glib::user_special_dir(glib::UserDirectory::Documents)
        .and_then(|path| path.to_str().map(str::to_owned))
        .into_iter()
        .collect()
}

pub(super) fn default_enabled() -> bool {
    true
}

pub(super) fn default_browser_mode() -> String {
    "columns".to_owned()
}

pub(super) fn default_video_preview_backend() -> String {
    "automatic".to_owned()
}

pub(super) fn default_browser_density() -> String {
    "compact".to_owned()
}

pub(super) fn default_frame_density() -> String {
    "compact".to_owned()
}

/// Only read when the matching density is `"custom"`.
pub(super) fn default_density_custom_px() -> u8 {
    0
}

pub(super) fn default_file_clicks() -> u8 {
    2
}

pub(super) fn default_folder_clicks() -> u8 {
    1
}

pub(super) fn default_double_clicks() -> u8 {
    2
}

pub(super) fn default_sidebar_order() -> Vec<String> {
    vec![
        "overview".to_owned(),
        "home".to_owned(),
        "trash".to_owned(),
        "network".to_owned(),
        "recent".to_owned(),
        "desktop".to_owned(),
        "documents".to_owned(),
        "downloads".to_owned(),
        "music".to_owned(),
        "pictures".to_owned(),
        "videos".to_owned(),
    ]
}

pub(super) fn default_search_time_limit() -> u32 {
    SearchLimits::default()
        .time_budget
        .and_then(|budget| u32::try_from(budget.as_secs()).ok())
        .unwrap_or(0)
}

pub(super) fn default_search_entry_limit() -> u32 {
    SearchLimits::default()
        .max_entries
        .and_then(|entries| u32::try_from(entries).ok())
        .unwrap_or(0)
}

pub(super) fn default_sort_key() -> String {
    "name".to_owned()
}

pub(super) fn default_sort_direction() -> String {
    "ascending".to_owned()
}

pub(super) fn default_full_volume() -> f64 {
    1.0
}

pub(super) fn default_icons_thumbnail_size() -> i32 {
    64
}

pub(super) fn default_date_format() -> String {
    crate::util::DateFormat::default().as_str().to_owned()
}

pub(super) fn default_cross_volume_drop_strategy() -> String {
    CrossVolumeDropStrategy::Ask.as_str().to_owned()
}

pub(super) fn default_natural_sort() -> bool {
    true
}
