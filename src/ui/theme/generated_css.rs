// SPDX-License-Identifier: MIT

//! Stylesheets generated from the theme tokens and density preferences.

use super::ThemeTokens;

/// One inset for every bar so the header, tab strip, sidebar rows, and Miller and
/// preview headers grow together and stay aligned. Padding and `margin-left` only,
/// so `sizing`'s `min-height` and fixed button widths still hold. The sidebar toggle
/// keeps its static margin, which lines it up with the sidebar icons below it.
pub(super) fn frame_density_css(inset: u8) -> String {
    if inset == 0 {
        return String::new();
    }
    // Miller headers keep their two extra bottom pixels that balance the top indicator.
    let column_header_bottom = inset + 2;
    format!(
        "headerbar.browser-header, .tab-strip, .mode-pane-header, .preview-header, .sidebar-row {{ padding-top: {inset}px; padding-bottom: {inset}px; }}\n\
         .directory-column .column-header {{ padding-top: {inset}px; padding-bottom: {column_header_bottom}px; }}\n\
         headerbar.browser-header button.header-action, headerbar.browser-header menubutton.header-action > button, .tab-strip button.header-action, .tab-strip menubutton.header-action > button, .directory-column .column-header button.column-header-action, .directory-column .column-header menubutton.column-header-action > button, .mode-pane-header button.column-header-action, .mode-pane-header menubutton.column-header-action > button, .mode-pane-header .list-navigation-button, .preview-header .preview-header-action {{ margin-left: {inset}px; }}\n"
    )
}

pub(super) fn toolbar_control_px(scale: f64) -> f64 {
    (36.0 * scale).round()
}

/// The window's one row of tools, whose targets are larger than a pane header's.
fn toolbar_css(scale: f64) -> String {
    let row = (52.0 * scale).round();
    let button = toolbar_control_px(scale);
    // The path field draws its border outside this height.
    let field = button - 2.0;
    let window_button = (32.0 * scale).round();
    format!(
        "headerbar.toolbar-row, headerbar.toolbar-row > windowhandle > box {{ min-height: {row}px; }}\n\
         headerbar.toolbar-row .sidebar-toggle, headerbar.toolbar-row button.header-action, headerbar.toolbar-row menubutton.header-action > button {{ min-width: {button}px; min-height: {button}px; }}\n\
         headerbar.toolbar-row .path-field {{ min-height: {field}px; }}\n\
         headerbar.toolbar-row .path-field button.header-action {{ min-height: {field}px; }}\n\
         headerbar.toolbar-row button.window-button {{ min-width: {window_button}px; min-height: {window_button}px; }}\n"
    )
}

/// The size of an icon-only button. Pixel icons keep their own size, so it is at least
/// large enough for them.
pub(super) fn control_px(root_font_px: f64, pixel_icons: bool) -> f64 {
    let scale = root_font_px / 13.0;
    let size = (24.0 * scale).round();
    if pixel_icons {
        size.max(f64::from(crate::assets::pixel::slot_px(17, scale)) + 8.0)
    } else {
        size
    }
}

/// `root_font_px` sizes the controls; `text_px` is the same size as the face draws text.
pub(super) fn tokens_css(
    tokens: &ThemeTokens,
    root_font_px: f64,
    text_px: f64,
    pixel_icons: bool,
) -> String {
    let scale = root_font_px / 13.0;
    let header = (40.0 * scale).round();
    // Column headers add six pixels of padding and three extra border pixels.
    let column_header = header - 9.0;
    let icon = |base: f64| {
        if pixel_icons {
            f64::from(crate::assets::pixel::slot_px(base as i32, scale))
        } else {
            (base * scale).round()
        }
    };
    let control = control_px(root_font_px, pixel_icons);
    // Sidebar icons are centred in control-sized boxes; headings start where the icons do.
    let sidebar_heading_inset = (control - icon(17.0)) / 2.0;
    // The spinner keeps its fixed size, so this centres it on the scaled action icon.
    let sidebar_spinner_inset = (icon(14.0) - 14.0) / 2.0 + 1.0;
    let browser_header = (control + 8.0).max(36.0);
    // Miller headers keep their three-pixel indicator, bottom border and balancing inset.
    let browser_column_header = browser_header - 6.0;
    let sizing = format!(
        "headerbar, headerbar > windowhandle > box, .mode-pane-header, .preview-header {{ min-height: {header}px; }}\n.column-header {{ min-height: {column_header}px; }}\nheaderbar .sidebar-toggle, button.header-action, menubutton.header-action > button, .preview-header-action, button.column-header-action, menubutton.column-header-action > button {{ min-width: {control}px; min-height: {control}px; }}\n.file-operation-card button.progress-card-action {{ min-width: 0; min-height: 0; }}\n.tab-strip, headerbar.browser-header, headerbar.browser-header > windowhandle > box, .mode-pane-header, .preview-header {{ min-height: {browser_header}px; }}\n.directory-column .column-header {{ min-height: {browser_column_header}px; }}\n.mode-pane-header .list-navigation-button, .sidebar-row > box > image, .sidebar-update > box > image, .sidebar-device-action {{ min-width: {control}px; min-height: {control}px; }}\n.sidebar-heading-chevron {{ min-height: {control}px; }}\n.sidebar-heading {{ padding-left: {sidebar_heading_inset}px; }}\n.sidebar-device-spinner {{ margin-right: {sidebar_spinner_inset}px; }}\n"
    );
    let colors = format!(
        "@define-color strata_bg {};\n@define-color strata_surface {};\n@define-color strata_text {};\n@define-color strata_accent {};\n@define-color strata_danger {};\n@define-color strata_muted {};\n@define-color strata_highlight {};\n@define-color strata_border {};\n@define-color strata_dim_text {};\n@define-color strata_on_accent {};\n@define-color strata_control {};\nwindow, popover, popover.background {{ font-size: {text_px:.6}px; }}\n",
        tokens.background,
        tokens.surface,
        tokens.text,
        tokens.accent,
        tokens.danger,
        tokens.muted,
        tokens.highlight,
        tokens.border,
        tokens.dim_text,
        on_accent(tokens),
        control_fill(tokens),
    );
    let light = is_light(tokens);
    crate::ui::tag_colours::set_light_theme(light);
    colors
        + &component_colors_css(tokens)
        + &super::day_colors::css(tokens)
        + &super::scan_colors::css(tokens)
        + &crate::ui::tag_colours::palette_css(light)
        + &sizing
        + &toolbar_css(scale)
}

/// Whether the theme is light: its background is brighter than its text.
pub(super) fn is_light(tokens: &ThemeTokens) -> bool {
    let lightness = |color: &str| contrast(color, "#000000").unwrap_or(0.0);
    lightness(&tokens.background) > lightness(&tokens.text)
}

/// Text on a fill, such as a primary button, at WCAG AA contrast.
const ON_FILL_CONTRAST: f64 = 4.5;

pub(super) fn on_accent(tokens: &ThemeTokens) -> String {
    text_on(&tokens.accent, tokens)
}

/// The theme's background or text color, whichever contrasts more with `fill`.
/// When neither reaches [`ON_FILL_CONTRAST`], the one nearer the better pole, black
/// or white, moves toward it until it does; the better pole always reaches 4.5:1.
pub(super) fn text_on(fill: &str, tokens: &ThemeTokens) -> String {
    let score = |color: &str| contrast(color, fill).unwrap_or(0.0);
    let (background, text) = (score(&tokens.background), score(&tokens.text));
    let theme_color = if background >= text {
        &tokens.background
    } else {
        &tokens.text
    };
    if background.max(text) >= ON_FILL_CONTRAST || contrast(fill, fill).is_none() {
        return theme_color.clone();
    }
    let pole = if score("#000000") >= score("#ffffff") {
        "#000000"
    } else {
        "#ffffff"
    };
    let nearer_pole = |color: &str| contrast(color, pole).unwrap_or(f64::MAX);
    let start = if nearer_pole(&tokens.background) <= nearer_pole(&tokens.text) {
        &tokens.background
    } else {
        &tokens.text
    };
    (1..=64)
        .map(|step| super::blend(start, pole, f64::from(step) / 64.0))
        .find(|color| score(color) >= ON_FILL_CONTRAST)
        .unwrap_or_else(|| pole.to_owned())
}

/// Fill for fields and dropdowns. Dark themes keep their muted color; light themes use
/// the page background, so fields read as white wells with a border rather than grey
/// blocks, and their text keeps the theme's full contrast.
pub(super) fn control_fill(tokens: &ThemeTokens) -> &str {
    if is_light(tokens) {
        &tokens.background
    } else {
        &tokens.muted
    }
}

/// WCAG contrast ratio; `None` when either color does not parse.
pub(super) fn contrast(left: &str, right: &str) -> Option<f64> {
    let luminance = |color: &str| {
        let [red, green, blue] = super::parse_rgb_channels(color)?.map(|channel| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        Some(red * 0.2126 + green * 0.7152 + blue * 0.0722)
    };
    let (left, right) = (luminance(left)?, luminance(right)?);
    Some((left.max(right) + 0.05) / (left.min(right) + 0.05))
}

/// Each component color falls back to the expression the stylesheet used before it
/// existed, so themes that leave them unset look exactly as they did.
fn component_colors_css(tokens: &ThemeTokens) -> String {
    [
        ("strata_folder_icon", &tokens.folder_icon, "@strata_accent"),
        ("strata_file_icon", &tokens.file_icon, "@strata_accent"),
        (
            "strata_selection",
            &tokens.selection,
            "alpha(@strata_accent, 0.22)",
        ),
        (
            "strata_drop_target",
            &tokens.drop_target,
            "alpha(@strata_highlight, 0.72)",
        ),
        (
            "strata_control_border",
            &tokens.control_border,
            "transparent",
        ),
    ]
    .into_iter()
    .map(|(name, value, fallback)| {
        format!(
            "@define-color {name} {};\n",
            value.as_deref().unwrap_or(fallback)
        )
    })
    .collect()
}
