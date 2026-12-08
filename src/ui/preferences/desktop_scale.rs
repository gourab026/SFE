// SPDX-License-Identifier: MIT

//! The desktop's text scaling, applied to the interface's root font size.

pub(super) const GTK_DEFAULT_DPI: f64 = 96.0;

pub(super) const GTK_DPI_UNITS: f64 = 1024.0;

thread_local! {
    static DESKTOP_TEXT_SIZE: std::cell::OnceCell<super::TextSize> =
        const { std::cell::OnceCell::new() };
}

/// The desktop's interface font size, read once, before SFE replaces `gtk-font-name`
/// with its own. The built-in default when the desktop names no size.
pub(in crate::ui) fn desktop_text_size() -> super::TextSize {
    DESKTOP_TEXT_SIZE.with(|size| {
        if let Some(size) = size.get() {
            return *size;
        }
        let Some(settings) = gtk::Settings::default() else {
            return super::TextSize::DEFAULT;
        };
        let desktop = settings
            .gtk_font_name()
            .and_then(|name| text_size_from_font_name(&name))
            .unwrap_or(super::TextSize::DEFAULT);
        *size.get_or_init(|| desktop)
    })
}

/// Points convert at GTK's 96 DPI; the desktop's text scaling applies separately.
pub(super) fn text_size_from_font_name(name: &str) -> Option<super::TextSize> {
    let description = gtk::pango::FontDescription::from_string(name);
    let size = f64::from(description.size()) / f64::from(gtk::pango::SCALE);
    if size <= 0.0 {
        return None;
    }
    let pixels = if description.is_size_absolute() {
        size
    } else {
        size * GTK_DEFAULT_DPI / 72.0
    };
    Some(super::TextSize::new(pixels.round() as u32))
}

pub(in crate::ui) fn desktop_text_scale_factor() -> f64 {
    gtk::Settings::default()
        .map(|settings| text_scale_factor_from_xft_dpi(settings.gtk_xft_dpi()))
        .unwrap_or(1.0)
}

pub(super) fn text_scale_factor_from_xft_dpi(xft_dpi: i32) -> f64 {
    if xft_dpi <= 0 {
        return 1.0;
    }
    f64::from(xft_dpi) / (GTK_DEFAULT_DPI * GTK_DPI_UNITS)
}

pub(in crate::ui) fn snapped_root_font_px(root_font_px: u32, scale_factor: f64) -> f64 {
    if !scale_factor.is_finite() || scale_factor <= 0.0 {
        return f64::from(root_font_px);
    }
    // CSS px bypass Xft DPI. Apply desktop text scaling here, once; GTK applies
    // the surface's monitor scale independently. Keep hinted glyph rows whole.
    (f64::from(root_font_px) * scale_factor).round()
}
