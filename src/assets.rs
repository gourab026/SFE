// SPDX-License-Identifier: MIT

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    ffi::CString,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{gdk, gio, glib, prelude::*};

pub(crate) mod folder_art;
pub(crate) mod folder_symbols;
pub(crate) mod pixel;
mod vector;

pub mod icons {
    pub const ARROW_DOWN: &str = "strata-arrow-down";
    pub const ARROW_DOWN_WIDE_NARROW: &str = "strata-arrow-down-wide-narrow";
    pub const ARROW_LEFT: &str = "strata-arrow-left";
    pub const ARROW_RIGHT: &str = "strata-arrow-right";
    pub const ARROW_UP: &str = "strata-arrow-up";
    pub const ARROW_UP_NARROW_WIDE: &str = "strata-arrow-up-narrow-wide";
    pub const APP_WINDOW: &str = "strata-app-window";
    pub const BLOCKS: &str = "strata-blocks";
    pub const CHECK: &str = "strata-check";
    pub const CIRCLE_CHECK: &str = "strata-circle-check";
    pub const CIRCLE_X: &str = "strata-circle-x";
    pub const TAG: &str = "strata-tag";
    pub const TAG_DOT: &str = "strata-tag-dot";
    pub const CHECK_ON_PRIMARY: &str = "strata-check-on-primary";
    pub const CHEVRON_DOWN: &str = "strata-chevron-down";
    pub const CHEVRON_RIGHT: &str = "strata-chevron-right";
    pub const CLOCK: &str = "strata-clock";
    pub const CLIPBOARD_PASTE: &str = "strata-clipboard-paste";
    pub const CLOUD: &str = "strata-cloud";
    pub const COPY: &str = "strata-copy";
    pub const COPY_PLUS: &str = "strata-copy-plus";
    pub const COG: &str = "strata-cog";
    pub const CORNER_DOWN_LEFT: &str = "strata-corner-down-left";
    pub const DISC: &str = "strata-disc";
    pub const DOCUMENTS: &str = "strata-file-text";
    pub const DOWNLOADS: &str = "strata-download";
    pub const EJECT: &str = "strata-eject";
    pub const EYE: &str = "strata-eye";
    pub const EYE_OFF: &str = "strata-eye-off";
    pub const EXTERNAL_LINK: &str = "strata-external-link";
    pub const FILE_ARCHIVE: &str = "strata-file-archive";
    pub const FILE_AUDIO: &str = "strata-audio-lines";
    pub const FILE_CODE: &str = "strata-file-code";
    pub const FILE_SPREADSHEET: &str = "strata-file-spreadsheet";
    pub const FILE_TERMINAL: &str = "strata-file-terminal";
    pub const FILE_PLUS: &str = "strata-file-plus";
    pub const FILE_TYPE: &str = "strata-file-type";
    pub const FOLDER: &str = "strata-folder";
    pub const FOLDER_ARCHIVE: &str = "strata-folder-archive";
    pub const FOLDER_INPUT: &str = "strata-folder-input";
    pub const FOLDER_LOCK: &str = "strata-folder-lock";
    pub const FOLDER_OPEN: &str = "strata-folder-open";
    pub const FOLDER_OUTPUT: &str = "strata-folder-output";
    pub const FOLDER_PLUS: &str = "strata-folder-plus";
    pub const GIT_BRANCH: &str = "strata-git-branch";
    pub const GIT_COMMIT: &str = "strata-git-commit-horizontal";
    pub const HARD_DRIVE: &str = "strata-hard-drive";
    pub const INFO: &str = "strata-info";
    pub const GLOBE: &str = "strata-globe";
    pub const CODE_XML: &str = "strata-code-xml";
    pub const BUG: &str = "strata-bug";
    pub const STRATA_LOGO: &str = "strata-logo";
    pub const BOX: &str = "strata-box";
    pub const SCALE: &str = "strata-scale";
    pub const ELLIPSIS: &str = "strata-ellipsis";
    pub const CORNER_DOWN_RIGHT: &str = "strata-corner-down-right";
    pub const FUNNEL: &str = "strata-funnel";
    pub const ROTATE_CW: &str = "strata-rotate-cw";
    pub const ROTATE_CCW: &str = "strata-rotate-ccw";
    pub const BLUETOOTH: &str = "strata-bluetooth";
    pub const COLUMNS: &str = "strata-columns";
    pub const COLUMNS_2: &str = "strata-columns-2";
    pub const GRID_2X2: &str = "strata-grid-2x2";
    pub const ROWS_2: &str = "strata-rows-2";
    pub const SQUARE: &str = "strata-square";
    pub const ICONS: &str = "strata-icons";
    pub const HOME: &str = "strata-house";
    pub const LIBRARY: &str = "strata-library";
    pub const LIST: &str = "strata-list";
    pub const LINK: &str = "strata-link";
    pub const LIST_CHECKS: &str = "strata-list-checks";
    pub const LOCK: &str = "strata-lock";
    pub const LOCK_OPEN: &str = "strata-lock-open";
    pub const KEY: &str = "strata-key";
    pub const KEY_ROUND: &str = "strata-key-round";
    pub const KEYBOARD: &str = "strata-keyboard";
    pub const MONITOR: &str = "strata-monitor";
    pub const NETWORK: &str = "strata-network";
    pub const PALETTE: &str = "strata-palette";
    pub const PANEL_LEFT: &str = "strata-panel-left-symbolic";
    pub const PAUSE: &str = "strata-pause";
    pub const PACKAGE_OPEN: &str = "strata-package-open";
    pub const PACKAGE_PLUS: &str = "strata-package-plus";
    pub const PENCIL: &str = "strata-pencil";
    pub const PIN: &str = "strata-pin";
    pub const PLAY: &str = "strata-play";
    pub const MAXIMIZE: &str = "strata-maximize";
    pub const MINIMIZE: &str = "strata-minimize";
    pub const SKIP_BACK: &str = "strata-skip-back";
    pub const SKIP_FORWARD: &str = "strata-skip-forward";
    pub const MINUS: &str = "strata-minus";
    pub const MINUS_SYMBOLIC: &str = "strata-minus-symbolic";
    pub const MUSIC: &str = "strata-music-2";
    pub const PLUS: &str = "strata-plus";
    pub const PLUS_SYMBOLIC: &str = "strata-plus-symbolic";
    pub const PRESENTATION: &str = "strata-presentation";
    pub const PRINTER: &str = "strata-printer";
    pub const MAIL: &str = "strata-mail";
    pub const PICTURES: &str = "strata-image";
    pub const ROUTE: &str = "strata-route";
    pub const SCAN_ATTENTION: &str = "strata-scan-attention-symbolic";
    pub const SCAN_CLEAN: &str = "strata-scan-clean-symbolic";
    pub const SCAN_PROBLEM: &str = "strata-scan-problem-symbolic";
    pub const SCAN_RUNNING: &str = "strata-scan-running-symbolic";
    pub const SCAN_WAITING: &str = "strata-scan-waiting-symbolic";
    pub const SCISSORS: &str = "strata-scissors";
    pub const SEARCH: &str = "strata-search";
    pub const SEND_HORIZONTAL: &str = "strata-send-horizontal";
    pub const SENTRINT: &str = "strata-sentrint";
    pub const SETTINGS: &str = "strata-settings";
    pub const SETTINGS_2: &str = "strata-settings-2";
    pub const REFRESH: &str = "strata-refresh";
    pub const SHREDDER: &str = "strata-shredder";
    pub const SLIDERS: &str = "strata-sliders-horizontal";
    pub const SMARTPHONE: &str = "strata-smartphone";
    pub const STETHOSCOPE: &str = "strata-stethoscope";
    pub const TERMINAL: &str = "strata-terminal";
    pub const TRASH: &str = "strata-trash";
    pub const TRIANGLE_ALERT: &str = "strata-triangle-alert";
    pub const UNDO_2: &str = "strata-undo-2";
    pub const UNPLUG: &str = "strata-unplug";
    pub const VIDEOS: &str = "strata-video";
    pub const VOLUME_2: &str = "strata-volume-2";
    pub const VOLUME_X: &str = "strata-volume-x";
    pub const WRENCH: &str = "strata-wrench";
    pub const X: &str = "strata-x";
}

const FONT_VERSION: &str = "2.304-rh1-source1";
const ICON_TEXTURE_PX: i32 = 96;
const ICON_TEXTURE_CACHE_LIMIT: usize = 256;

/// File icons from catppuccin/vscode-icons keep their own palette instead of the theme accent.
pub const CATPPUCCIN_ICON_PREFIX: &str = "strata-ctp-";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum CatppuccinFlavor {
    #[default]
    Mocha,
    Latte,
}

impl CatppuccinFlavor {
    pub fn for_dark_background(dark: bool) -> Self {
        if dark { Self::Mocha } else { Self::Latte }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Mocha => "mocha",
            Self::Latte => "latte",
        }
    }

    fn palette(self) -> &'static [(&'static str, &'static str); 16] {
        match self {
            Self::Mocha => &CATPPUCCIN_MOCHA,
            Self::Latte => &CATPPUCCIN_LATTE,
        }
    }
}

const CATPPUCCIN_MOCHA: [(&str, &str); 16] = [
    ("rosewater", "#f5e0dc"),
    ("flamingo", "#f2cdcd"),
    ("pink", "#f5c2e7"),
    ("mauve", "#cba6f7"),
    ("red", "#f38ba8"),
    ("maroon", "#eba0ac"),
    ("peach", "#fab387"),
    ("yellow", "#f9e2af"),
    ("green", "#a6e3a1"),
    ("teal", "#94e2d5"),
    ("sky", "#89dceb"),
    ("sapphire", "#74c7ec"),
    ("blue", "#89b4fa"),
    ("lavender", "#b4befe"),
    ("text", "#cdd6f4"),
    ("overlay1", "#7f849c"),
];

const CATPPUCCIN_LATTE: [(&str, &str); 16] = [
    ("rosewater", "#dc8a78"),
    ("flamingo", "#dd7878"),
    ("pink", "#ea76cb"),
    ("mauve", "#8839ef"),
    ("red", "#d20f39"),
    ("maroon", "#e64553"),
    ("peach", "#fe640b"),
    ("yellow", "#df8e1d"),
    ("green", "#40a02b"),
    ("teal", "#179299"),
    ("sky", "#04a5e5"),
    ("sapphire", "#209fb5"),
    ("blue", "#1e66f5"),
    ("lavender", "#7287fd"),
    ("text", "#4c4f69"),
    ("overlay1", "#8c8fa1"),
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum IconContext {
    #[default]
    Interface,
    Grid,
}
const JETBRAINS_MONO: &[u8] = include_bytes!("../data/fonts/JetBrainsMono[wght].ttf");
const RED_HAT_TEXT: &[u8] = include_bytes!("../data/fonts/RedHatText[wght].ttf");
const RED_HAT_DISPLAY: &[u8] = include_bytes!("../data/fonts/RedHatDisplay[wght].ttf");
const SOURCE_SANS: &[u8] = include_bytes!("../data/fonts/SourceSans3[wght].ttf");
const SOURCE_CODE: &[u8] = include_bytes!("../data/fonts/SourceCodePro[wght].ttf");
const COZETTE: &[u8] = include_bytes!("../data/fonts/CozetteVector.ttf");

/// Interface icon sizes (docs/settings-controls/design.md): status marks inside text,
/// icons in buttons and inline with text, and navigation or row-leading icons.
pub const STATUS_ICON_PX: i32 = 14;
pub const CHROME_ICON_PX: i32 = 16;
pub const NAV_ICON_PX: i32 = 18;
pub const TOOLBAR_ICON_PX: i32 = 20;

struct PrimaryIcon {
    image: glib::WeakRef<gtk::Image>,
    name: String,
    /// Stands for a file, whose kind has its own color in the pixel themes.
    file: bool,
}

impl PrimaryIcon {
    fn draw(&self, image: &gtk::Image, color: &str) {
        let file = self
            .file
            .then(|| pixel::PixelIcon::for_file(image, &self.name));
        if let Some(icon) = file.flatten() {
            image.set_paintable(Some(&icon));
        } else {
            apply_primary_icon(image, &self.name, color);
        }
    }
}

thread_local! {
    static INTERFACE_ICON_SCALE: Cell<f64> = const { Cell::new(1.0) };
    static INTERFACE_ICONS: RefCell<Vec<(glib::WeakRef<gtk::Image>, i32)>> = const { RefCell::new(Vec::new()) };
    static PRIMARY_ICON_COLOR: RefCell<String> = RefCell::new("#8bc9eb".to_owned());
    static ENTRY_ICON_COLORS: RefCell<(String, String)> =
        RefCell::new(("#8bc9eb".to_owned(), "#8bc9eb".to_owned()));
    static PRIMARY_ICONS: RefCell<Vec<PrimaryIcon>> = const { RefCell::new(Vec::new()) };
    static TEXT_ICON_COLOR: RefCell<String> = RefCell::new("#e6edf3".to_owned());
    static TEXT_ICONS: RefCell<Vec<PrimaryIcon>> = const { RefCell::new(Vec::new()) };
    static DANGER_ICON_COLOR: RefCell<String> = RefCell::new("#e5484d".to_owned());
    static DANGER_ICONS: RefCell<Vec<PrimaryIcon>> = const { RefCell::new(Vec::new()) };
    static ON_ACCENT_ICON_COLOR: RefCell<String> = RefCell::new("#0b1015".to_owned());
    static ON_ACCENT_ICONS: RefCell<Vec<PrimaryIcon>> = const { RefCell::new(Vec::new()) };
    static CUSTOM_COLOR_ICONS: RefCell<Vec<(PrimaryIcon, String)>> = const { RefCell::new(Vec::new()) };
    static ICON_TEXTURES: RefCell<IconTextureCache> = RefCell::new(IconTextureCache::default());
    static CATPPUCCIN_FLAVOR: Cell<CatppuccinFlavor> = const { Cell::new(CatppuccinFlavor::Mocha) };
    static CATPPUCCIN_THEME_COLORS: Cell<bool> = const { Cell::new(false) };
    static INTERFACE_ICON_PACK: RefCell<Option<Rc<InterfaceIconPack>>> = const { RefCell::new(None) };
}

/// A downloaded icon pack's SVGs by Strata icon name, without the `strata-` prefix.
pub struct InterfaceIconPack {
    pub id: String,
    pub icons: HashMap<String, String>,
}

/// Draws interface icons from `pack` where it has them; `None` restores Lucide. Call before
/// the icon colors so the accent refresh re-renders the icons already on screen.
pub fn set_interface_icon_pack(pack: Option<InterfaceIconPack>) {
    INTERFACE_ICON_PACK.with(|current| current.replace(pack.map(Rc::new)));
}

#[cfg(test)]
pub fn interface_icon_pack_id() -> Option<String> {
    INTERFACE_ICON_PACK.with(|current| current.borrow().as_ref().map(|pack| pack.id.clone()))
}

/// The pack's version of `name` with its `currentColor` drawn in `color`, if it has one.
fn pack_icon_source(name: &str, color: &str) -> Option<(String, String)> {
    if pixel::is_active() {
        return None;
    }
    let short = name.strip_prefix("strata-")?;
    INTERFACE_ICON_PACK.with(|current| {
        let current = current.borrow();
        let pack = current.as_ref()?;
        let source = pack.icons.get(short)?;
        Some((pack.id.clone(), source.replace("currentColor", color)))
    })
}

/// Call before the icon colors so the accent refresh re-renders file icons in the new flavor.
pub fn set_catppuccin_flavor(flavor: CatppuccinFlavor) {
    CATPPUCCIN_FLAVOR.set(flavor);
}

/// Renders every Catppuccin palette color as the accent instead; same ordering rule as the flavor.
pub fn set_catppuccin_theme_colors(enabled: bool) {
    CATPPUCCIN_THEME_COLORS.set(enabled);
}

pub fn prepare() -> Result<(), Box<dyn std::error::Error>> {
    let _startup = crate::util::ui_thread::allow(crate::util::ui_thread::Exception::Startup);
    gio::resources_register_include!("strata.gresource")?;

    let font_directory = glib::user_cache_dir()
        .join(strata_core::product::DIR_NAME)
        .join("fonts")
        .join(FONT_VERSION);
    fs::create_dir_all(&font_directory)?;

    let mut fonts = Vec::new();
    for (name, bytes) in [
        ("JetBrainsMono.ttf", JETBRAINS_MONO),
        ("RedHatText.ttf", RED_HAT_TEXT),
        ("RedHatDisplay.ttf", RED_HAT_DISPLAY),
        ("SourceSans3.ttf", SOURCE_SANS),
        ("SourceCodePro.ttf", SOURCE_CODE),
        ("CozetteVector.ttf", COZETTE),
    ] {
        let path = font_directory.join(name);
        write_if_changed(&path, bytes)?;
        fonts.push(path);
    }
    let font_root = crate::services::user_fonts::directory();
    let mut user_fonts = crate::services::user_fonts::installed(&font_root);
    user_fonts.extend(crate::services::user_fonts::installed(
        &crate::services::font_catalog::directory(&font_root),
    ));
    register_application_fonts(fonts, user_fonts)?;

    Ok(())
}

pub fn register_icon_theme() {
    if let Some(display) = gdk::Display::default() {
        gtk::IconTheme::for_display(&display).add_resource_path("/io/github/lgse/Strata/icons");
    }
    // Desktop shells resolve the window icon by matching the application ID to a
    // desktop entry, but GTK also needs the name to expose the bundled icon on its
    // own surfaces and on compositors that accept a toplevel icon.
    gtk::Window::set_default_icon_name(strata_core::product::ICON_NAME);
}

pub fn primary_icon(name: &str, pixel_size: i32) -> gtk::Image {
    let image = blank_icon(pixel_size);
    set_primary_icon(&image, name);
    image
}

/// Keeps the room of an icon that is set later, if at all.
pub fn blank_icon(pixel_size: i32) -> gtk::Image {
    let image = gtk::Image::new();
    register_interface_icon(&image, pixel_size);
    image
}

pub fn set_interface_icon_scale(scale: f64) {
    INTERFACE_ICON_SCALE.set(scale);
    INTERFACE_ICONS.with(|icons| {
        icons.borrow_mut().retain(|(weak, base)| {
            let Some(image) = weak.upgrade() else {
                return false;
            };
            image.set_pixel_size(interface_icon_px(*base));
            true
        });
    });
}

fn interface_icon_px(base: i32) -> i32 {
    let scale = INTERFACE_ICON_SCALE.get();
    if pixel::is_active() {
        return pixel::slot_px(base, scale);
    }
    (f64::from(base) * scale).round().max(1.0) as i32
}

/// The size of an icon that does not follow the text size, as the active theme draws it.
pub fn fixed_icon_px(base: i32) -> i32 {
    if pixel::is_active() {
        pixel::slot_px(base, 1.0)
    } else {
        base
    }
}

/// Applies a text scale and, with file colors, the pixel drawings. The icon colors, set
/// after it, redraw the icons already on screen.
pub fn set_interface_icons(scale: f64, pixel_colors: Option<pixel::FileColors>) {
    let pixels = pixel_colors.is_some();
    let switched = pixel::set_active(pixel_colors);
    if switched {
        pixel::replace_named_icons(pixels);
    }
    set_interface_icon_scale(scale);
    if switched {
        redraw_custom_colored_icons();
    }
}

fn redraw_custom_colored_icons() {
    CUSTOM_COLOR_ICONS.with_borrow_mut(|icons| {
        icons.retain(|(icon, color)| {
            let Some(image) = icon.image.upgrade() else {
                return false;
            };
            apply_primary_icon(&image, &icon.name, color);
            true
        });
    });
}

fn register_interface_icon(image: &gtk::Image, base: i32) {
    image.set_pixel_size(interface_icon_px(base));
    INTERFACE_ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        icons.retain(|(image, _)| image.upgrade().is_some());
        icons.push((image.downgrade(), base));
    });
    image.connect_scale_factor_notify(|image| {
        // Pixel drawings look up the scale each time they are drawn.
        let paintable = image.paintable();
        if paintable.is_some_and(|icon| icon.is::<pixel::PixelIcon>()) {
            return;
        }
        for (registry, color) in [
            (&PRIMARY_ICONS, primary_icon_color()),
            (
                &TEXT_ICONS,
                TEXT_ICON_COLOR.with(|color| color.borrow().clone()),
            ),
            (
                &DANGER_ICONS,
                DANGER_ICON_COLOR.with(|color| color.borrow().clone()),
            ),
            (
                &ON_ACCENT_ICONS,
                ON_ACCENT_ICON_COLOR.with(|color| color.borrow().clone()),
            ),
        ] {
            let name = registry.with(|icons| {
                icons
                    .borrow()
                    .iter()
                    .find(|icon| icon.image.upgrade().as_ref() == Some(image))
                    .map(|icon| icon.name.clone())
            });
            if let Some(name) = name {
                apply_primary_icon(image, &name, &color);
                break;
            }
        }
    });
}

pub fn text_icon(name: &str, pixel_size: i32) -> gtk::Image {
    let image = gtk::Image::new();
    register_interface_icon(&image, pixel_size);
    let color = TEXT_ICON_COLOR.with(|color| color.borrow().clone());
    apply_primary_icon(&image, name, &color);
    TEXT_ICONS.with(|icons| register_icon(icons, &image, name));
    image
}

pub fn set_text_icon_color(color: &str) {
    TEXT_ICON_COLOR.with(|current| current.replace(color.to_owned()));
    TEXT_ICONS.with(|icons| recolor_registered_icons(icons, color));
}

pub fn chrome_icon(name: &str) -> gtk::Image {
    button_icon(name, CHROME_ICON_PX)
}

/// The larger icons of the window's one row of tools.
pub fn toolbar_icon(name: &str) -> gtk::Image {
    button_icon(name, TOOLBAR_ICON_PX)
}

fn button_icon(name: &str, pixel_size: i32) -> gtk::Image {
    let image = gtk::Image::new();
    image.add_css_class("chrome-icon");
    register_interface_icon(&image, pixel_size);
    set_primary_icon(&image, name);
    // Fill stretches paintables when desktop themes allocate extra button space.
    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    image
}

/// GTK names spin button steps after the desktop icon theme; the bundled
/// symbolic icons still follow each button's CSS color and state.
pub fn use_bundled_spin_icons(root: &impl IsA<gtk::Widget>) {
    let root = root.as_ref();
    let spin = root.is::<gtk::SpinButton>();
    let mut child = root.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if !spin {
            use_bundled_spin_icons(&widget);
        } else if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.has_css_class("up") {
                button.set_icon_name(icons::PLUS_SYMBOLIC);
            } else if button.has_css_class("down") {
                button.set_icon_name(icons::MINUS_SYMBOLIC);
            }
        }
    }
}

pub fn set_primary_icon(image: &gtk::Image, name: &str) {
    forget_custom_color(image);
    let color = PRIMARY_ICON_COLOR.with(|color| color.borrow().clone());
    apply_primary_icon(image, name, &color);
    PRIMARY_ICONS.with(|icons| register_icon(icons, image, name));
}

/// An icon that stands for a file outside the file views: like any primary icon, but in
/// the color of its kind while a pixel theme is on.
pub fn file_icon(name: &str, pixel_size: i32) -> gtk::Image {
    let image = gtk::Image::new();
    register_interface_icon(&image, pixel_size);
    set_file_icon(&image, name);
    image
}

pub fn set_file_icon(image: &gtk::Image, name: &str) {
    set_primary_icon(image, name);
    let color = primary_icon_color();
    PRIMARY_ICONS.with_borrow_mut(|icons| {
        if let Some(icon) = icons
            .iter_mut()
            .find(|icon| icon.image.upgrade().as_ref() == Some(image))
        {
            icon.file = true;
            icon.draw(image, &color);
        }
    });
}

pub fn set_primary_icon_color(color: &str) {
    PRIMARY_ICON_COLOR.with(|current| current.replace(color.to_owned()));
    PRIMARY_ICONS.with(|icons| recolor_registered_icons(icons, color));
}

pub fn remove_primary_icon(image: &gtk::Image) {
    PRIMARY_ICONS.with(|icons| {
        icons
            .borrow_mut()
            .retain(|icon| icon.image.upgrade().as_ref() != Some(image));
    });
}

pub fn set_custom_colored_icon(image: &gtk::Image, name: &str, color: &str) {
    remove_primary_icon(image);
    forget_custom_color(image);
    apply_primary_icon(image, name, color);
    let icon = PrimaryIcon {
        image: image.downgrade(),
        name: name.to_owned(),
        file: false,
    };
    CUSTOM_COLOR_ICONS.with_borrow_mut(|icons| icons.push((icon, color.to_owned())));
}

fn forget_custom_color(image: &gtk::Image) {
    CUSTOM_COLOR_ICONS.with_borrow_mut(|icons| {
        icons.retain(|(icon, _)| {
            icon.image
                .upgrade()
                .is_some_and(|registered| registered != *image)
        });
    });
}

/// Shows a finished texture that does not follow the theme's accent.
pub fn set_fixed_icon(image: &gtk::Image, texture: &gdk::Texture) {
    remove_primary_icon(image);
    forget_custom_color(image);
    image.set_paintable(Some(texture));
}

/// Colors for folder and file icons in file views; callers repaint those views after.
pub fn set_entry_icon_colors(folder: &str, file: &str) {
    ENTRY_ICON_COLORS.with(|colors| colors.replace((folder.to_owned(), file.to_owned())));
}

/// The color a file view draws `icon` in when the user has not colored it.
pub fn entry_icon_color(icon: &str) -> String {
    if let Some(color) = pixel::file_color(icon) {
        return color;
    }
    ENTRY_ICON_COLORS.with(|colors| {
        let (folder, file) = &*colors.borrow();
        if icon.starts_with(icons::FOLDER) {
            folder.clone()
        } else {
            file.clone()
        }
    })
}

pub fn primary_icon_color() -> String {
    PRIMARY_ICON_COLOR.with(|color| color.borrow().clone())
}

pub fn danger_icon(name: &str, pixel_size: i32) -> gtk::Image {
    let image = gtk::Image::new();
    register_interface_icon(&image, pixel_size);
    let color = DANGER_ICON_COLOR.with(|color| color.borrow().clone());
    apply_primary_icon(&image, name, &color);
    DANGER_ICONS.with(|icons| register_icon(icons, &image, name));
    image
}

pub fn set_danger_icon_color(color: &str) {
    DANGER_ICON_COLOR.with(|current| current.replace(color.to_owned()));
    DANGER_ICONS.with(|icons| recolor_registered_icons(icons, color));
}

/// An icon on an accent fill, such as inside a primary button.
pub fn on_accent_icon(name: &str, pixel_size: i32) -> gtk::Image {
    let image = gtk::Image::new();
    register_interface_icon(&image, pixel_size);
    let color = ON_ACCENT_ICON_COLOR.with(|color| color.borrow().clone());
    apply_primary_icon(&image, name, &color);
    ON_ACCENT_ICONS.with(|icons| register_icon(icons, &image, name));
    image
}

pub fn set_on_accent_icon_color(color: &str) {
    ON_ACCENT_ICON_COLOR.with(|current| current.replace(color.to_owned()));
    ON_ACCENT_ICONS.with(|icons| recolor_registered_icons(icons, color));
}

fn register_icon(icons: &RefCell<Vec<PrimaryIcon>>, image: &gtk::Image, name: &str) {
    let mut icons = icons.borrow_mut();
    icons.retain(|icon| icon.image.upgrade().is_some());
    if let Some(icon) = icons
        .iter_mut()
        .find(|icon| icon.image.upgrade().as_ref() == Some(image))
    {
        icon.name = name.to_owned();
        icon.file = false;
        return;
    }
    let image_ref = glib::WeakRef::new();
    image_ref.set(Some(image));
    icons.push(PrimaryIcon {
        image: image_ref,
        name: name.to_owned(),
        file: false,
    });
}

fn recolor_registered_icons(icons: &RefCell<Vec<PrimaryIcon>>, color: &str) {
    icons.borrow_mut().retain(|icon| {
        let Some(image) = icon.image.upgrade() else {
            return false;
        };
        icon.draw(&image, color);
        true
    });
}

fn apply_primary_icon(image: &gtk::Image, name: &str, color: &str) {
    if let Some(icon) = pixel::PixelIcon::new(image, name, color) {
        image.set_paintable(Some(&icon));
        return;
    }
    let texture_px = if image.has_css_class("chrome-icon") {
        texture_px_for_pixel_size(image.pixel_size())
            .max(image.pixel_size().saturating_mul(image.scale_factor()))
            .clamp(24, 768)
    } else {
        ICON_TEXTURE_PX
            .max(image.pixel_size().saturating_mul(image.scale_factor()))
            .clamp(24, 768)
    };
    if let Some(texture) = interface_icon_texture_at(name, color, texture_px, image.pixel_size()) {
        image.set_paintable(Some(&texture));
    } else {
        image.set_icon_name(Some(name));
    }
}

fn texture_px_for_pixel_size(pixel_size: i32) -> i32 {
    // Avoid excessive downsampling of toolbar strokes while supporting 2× displays.
    if pixel_size > 0 {
        pixel_size.saturating_mul(2).clamp(24, 768)
    } else {
        ICON_TEXTURE_PX
    }
}

fn texture_px_for(logical_px: i32, scale_factor: i32) -> i32 {
    ICON_TEXTURE_PX
        .max(logical_px.saturating_mul(scale_factor))
        .clamp(24, 768)
}

pub(crate) fn sized_icon_paintable(
    name: &str,
    color: &str,
    logical_px: i32,
    scale_factor: i32,
    context: IconContext,
) -> Option<gdk::Texture> {
    if let Some(texture) = pixel::file_texture(name, color, logical_px, scale_factor) {
        return Some(texture);
    }
    let texture_px = texture_px_for(logical_px, scale_factor);
    primary_icon_texture_at(name, color, texture_px, logical_px, context)
}

fn primary_icon_texture_at(
    name: &str,
    color: &str,
    texture_px: i32,
    logical_px: i32,
    context: IconContext,
) -> Option<gdk::Texture> {
    if name.starts_with(CATPPUCCIN_ICON_PREFIX) {
        return catppuccin_icon_texture_at(name, color, texture_px, logical_px, context);
    }
    if name == icons::STRATA_LOGO {
        return texture_from_svg(name, color, texture_px, || {
            let data = gio::resources_lookup_data(
                "/io/github/lgse/Strata/brand/strata-logo-white.svg",
                gio::ResourceLookupFlags::NONE,
            )
            .ok()?;
            Some(
                std::str::from_utf8(data.as_ref())
                    .ok()?
                    .replace("#ffffff", color),
            )
        });
    }
    let icon = SizedIcon {
        name,
        color,
        texture_px,
        logical_px,
        context,
    };
    texture_from_svg(
        &stroke_cache_name(name, logical_px, context),
        color,
        texture_px,
        || {
            let path = format!("/io/github/lgse/Strata/icons/scalable/actions/{name}.svg");
            let data = gio::resources_lookup_data(&path, gio::ResourceLookupFlags::NONE).ok()?;
            let source = recolor_icon_source(std::str::from_utf8(data.as_ref()).ok()?, color);
            Some(icon.finish(source))
        },
    )
}

/// An interface widget's icon: the chosen pack's version where it has one. File listings
/// and folder decorations keep the bundled icons so one listing never mixes two sets.
fn interface_icon_texture_at(
    name: &str,
    color: &str,
    texture_px: i32,
    logical_px: i32,
) -> Option<gdk::Texture> {
    let context = IconContext::Interface;
    let Some((pack, source)) = pack_icon_source(name, color) else {
        return primary_icon_texture_at(name, color, texture_px, logical_px, context);
    };
    let icon = SizedIcon {
        name,
        color,
        texture_px,
        logical_px,
        context,
    };
    let cache_name = format!("{pack}:{}", stroke_cache_name(name, logical_px, context));
    texture_from_svg(&cache_name, color, texture_px, || Some(icon.finish(source)))
}

struct SizedIcon<'a> {
    name: &'a str,
    color: &'a str,
    texture_px: i32,
    logical_px: i32,
    context: IconContext,
}

impl SizedIcon<'_> {
    fn finish(&self, mut source: String) -> String {
        if self.name == icons::FOLDER {
            source = source.replacen(
                "fill=\"none\"",
                &format!("fill=\"{}\" fill-opacity=\"0.15\"", self.color),
                1,
            );
        }
        let source = compensate_icon_strokes(source, self.logical_px, self.context);
        svg_at_texture_size(source, self.texture_px)
    }
}

fn catppuccin_icon_texture_at(
    name: &str,
    color: &str,
    texture_px: i32,
    logical_px: i32,
    context: IconContext,
) -> Option<gdk::Texture> {
    let flavor = CATPPUCCIN_FLAVOR.get();
    let themed = CATPPUCCIN_THEME_COLORS.get();
    let palette = if themed {
        format!("accent:{color}")
    } else {
        flavor.name().to_owned()
    };
    texture_from_svg(
        &stroke_cache_name(name, logical_px, context),
        &palette,
        texture_px,
        || {
            let path = format!("/io/github/lgse/Strata/icons/catppuccin/{name}.svg");
            let data = gio::resources_lookup_data(&path, gio::ResourceLookupFlags::NONE).ok()?;
            let mut source = std::str::from_utf8(data.as_ref()).ok()?.to_owned();
            for (variable, hex) in flavor.palette() {
                let replacement = if themed { color } else { hex };
                source = source.replace(&format!("var(--vscode-ctp-{variable})"), replacement);
            }
            if themed {
                // Tint the outlines the same way the folder icon is tinted.
                source = source.replace(
                    "fill=\"none\"",
                    &format!("fill=\"{color}\" fill-opacity=\"0.15\""),
                );
            }
            Some(scale_catppuccin_strokes(
                source,
                icon_stroke_factor(logical_px, context) * catppuccin_stroke_weight(context),
            ))
        },
    )
}

/// Catppuccin draws 1-unit strokes on a 16-unit grid where Lucide draws 2 on 24, so the
/// file icons read a quarter lighter than the folder beside them; match Lucide on cards.
fn catppuccin_stroke_weight(context: IconContext) -> f64 {
    match context {
        IconContext::Interface => 1.0,
        IconContext::Grid => 4.0 / 3.0,
    }
}

fn scale_catppuccin_strokes(source: String, factor: f64) -> String {
    if factor == 1.0 {
        return source;
    }
    const MARKER: &str = "stroke-width=\"";
    let mut scaled = String::with_capacity(source.len());
    let mut rest = source.as_str();
    while let Some(start) = rest.find(MARKER) {
        let value_start = start + MARKER.len();
        let Some(length) = rest[value_start..].find('"') else {
            break;
        };
        let value = &rest[value_start..value_start + length];
        scaled.push_str(&rest[..value_start]);
        match value.parse::<f64>() {
            Ok(width) => scaled.push_str(&(width * factor).to_string()),
            Err(_) => scaled.push_str(value),
        }
        rest = &rest[value_start + length..];
    }
    scaled.push_str(rest);
    // Upstream icons rely on the SVG default width of 1 unless they set their own.
    scaled.replacen("<svg ", &format!("<svg stroke-width=\"{factor}\" "), 1)
}

fn stroke_cache_name(name: &str, logical_px: i32, context: IconContext) -> String {
    let context = match context {
        IconContext::Interface if logical_px <= 64 => return name.to_owned(),
        IconContext::Interface => "interface",
        IconContext::Grid => "grid",
    };
    format!("{name}:{context}:stroke-size:{logical_px}")
}

fn icon_stroke_factor(logical_px: i32, context: IconContext) -> f64 {
    let weight = match context {
        IconContext::Interface => 1.0,
        IconContext::Grid => 0.5,
    };
    // Logical size controls perceived weight; raster resolution only controls sharpness.
    weight * (64.0 / f64::from(logical_px.max(64))).powf(0.35)
}

fn compensate_icon_strokes(source: String, logical_px: i32, context: IconContext) -> String {
    let factor = icon_stroke_factor(logical_px, context);
    source
        .replace(
            "stroke-width=\"2\"",
            &format!("stroke-width=\"{}\"", 2.0 * factor),
        )
        .replace(
            "stroke-width=\"2.7\"",
            &format!("stroke-width=\"{}\"", 2.7 * factor),
        )
}

pub(crate) fn sized_folder_decoration_paintable(
    decoration: &str,
    color: &str,
    logical_px: i32,
    scale_factor: i32,
    context: IconContext,
) -> Option<gdk::Texture> {
    let texture_px = texture_px_for(logical_px, scale_factor);
    let folder_data = gio::resources_lookup_data(
        "/io/github/lgse/Strata/icons/scalable/actions/strata-folder.svg",
        gio::ResourceLookupFlags::NONE,
    )
    .ok()?;
    let folder = std::str::from_utf8(folder_data.as_ref()).ok()?;
    let mut source = svg_at_texture_size(recolor_icon_source(folder, color), texture_px).replacen(
        "fill=\"none\"",
        &format!("fill=\"{color}\" fill-opacity=\"0.92\""),
        1,
    );
    let foreground = contrasting_foreground(color);
    let path = format!("/io/github/lgse/Strata/icons/scalable/actions/{decoration}.svg");
    let data = gio::resources_lookup_data(&path, gio::ResourceLookupFlags::NONE).ok()?;
    let badge = std::str::from_utf8(data.as_ref()).ok()?;
    let body = svg_body(badge)?;
    let overlay = format!(
        r#"<g transform="translate(5.5 6.8) scale(.54)" fill="none" stroke="{foreground}" stroke-width="2.7" stroke-linecap="round" stroke-linejoin="round">{body}</g>"#,
    );
    source = source.replacen("</svg>", &format!("{overlay}</svg>"), 1);
    texture_from_svg(
        &stroke_cache_name(
            &format!("folder-decoration:{decoration}"),
            logical_px,
            context,
        ),
        color,
        texture_px,
        || Some(compensate_icon_strokes(source, logical_px, context)),
    )
}

/// Text in `font`, shrunk from `size` until it fits `width` and `height`.
struct GlyphFit {
    font: &'static str,
    size: f64,
    width: f64,
    height: f64,
}

fn fitted_layout(
    context: &cairo::Context,
    text: &str,
    fit: &GlyphFit,
) -> (gtk::pango::Layout, gtk::pango::Rectangle) {
    let layout = pangocairo::functions::create_layout(context);
    let mut font = gtk::pango::FontDescription::from_string(fit.font);
    font.set_absolute_size(fit.size * f64::from(gtk::pango::SCALE));
    layout.set_font_description(Some(&font));
    layout.set_text(text);

    let (mut ink, _) = layout.pixel_extents();
    let width = f64::from(ink.width().max(1));
    let height = f64::from(ink.height().max(1));
    let scale = (fit.width / width).min(fit.height / height).min(1.0);
    if scale < 1.0 {
        font.set_absolute_size(fit.size * scale * f64::from(gtk::pango::SCALE));
        layout.set_font_description(Some(&font));
        ink = layout.pixel_extents().0;
    }
    (layout, ink)
}

fn contrasting_foreground(color: &str) -> &'static str {
    let Some(rgb) = color.strip_prefix('#').filter(|hex| hex.len() >= 6) else {
        return "#f8fafc";
    };
    let Ok(red) = u8::from_str_radix(&rgb[0..2], 16) else {
        return "#f8fafc";
    };
    let Ok(green) = u8::from_str_radix(&rgb[2..4], 16) else {
        return "#f8fafc";
    };
    let Ok(blue) = u8::from_str_radix(&rgb[4..6], 16) else {
        return "#f8fafc";
    };
    let luminance = u32::from(red) * 299 + u32::from(green) * 587 + u32::from(blue) * 114;
    if luminance > 150_000 {
        "#172033"
    } else {
        "#f8fafc"
    }
}

fn svg_body(source: &str) -> Option<&str> {
    let start = source.find('>')? + 1;
    let end = source.rfind("</svg>")?;
    source.get(start..end)
}

fn svg_at_texture_size(source: String, texture_px: i32) -> String {
    source
        .replacen("width=\"24\"", &format!("width=\"{texture_px}\""), 1)
        .replacen("height=\"24\"", &format!("height=\"{texture_px}\""), 1)
}

fn texture_from_svg(
    cache_name: &str,
    color: &str,
    texture_px: i32,
    source: impl FnOnce() -> Option<String>,
) -> Option<gdk::Texture> {
    let key = (cache_name.to_owned(), color.to_owned(), texture_px);
    if let Some(texture) = cached_icon_texture(&key) {
        return Some(texture);
    }
    let surface = vector::surface(&source()?, texture_px)?;
    Some(cache_icon_texture(key, texture_from_surface(&surface)?))
}

fn texture_from_surface(surface: &cairo::ImageSurface) -> Option<gdk::Texture> {
    let mut bytes = None;
    surface
        .with_data(|data| bytes = Some(glib::Bytes::from_owned(data.to_vec())))
        .ok()?;
    let format = if cfg!(target_endian = "little") {
        gdk::MemoryFormat::B8g8r8a8Premultiplied
    } else {
        gdk::MemoryFormat::A8r8g8b8Premultiplied
    };
    Some(
        gdk::MemoryTexture::new(
            surface.width(),
            surface.height(),
            format,
            &bytes?,
            surface.stride() as usize,
        )
        .upcast(),
    )
}

type IconTextureKey = (String, String, i32);

struct CachedIconTexture {
    texture: gdk::Texture,
    generation: u64,
}

#[derive(Default)]
struct IconTextureCache {
    entries: HashMap<IconTextureKey, CachedIconTexture>,
    recent: VecDeque<(IconTextureKey, u64)>,
    generation: u64,
}

impl IconTextureCache {
    fn get(&mut self, key: &IconTextureKey) -> Option<gdk::Texture> {
        let cached = self.entries.get_mut(key)?;
        self.generation = self.generation.saturating_add(1);
        cached.generation = self.generation;
        self.recent.push_back((key.clone(), self.generation));
        let texture = cached.texture.clone();
        self.compact_recent();
        Some(texture)
    }

    fn insert(&mut self, key: IconTextureKey, texture: gdk::Texture) -> gdk::Texture {
        self.generation = self.generation.saturating_add(1);
        let generation = self.generation;
        self.entries.insert(
            key.clone(),
            CachedIconTexture {
                texture: texture.clone(),
                generation,
            },
        );
        self.recent.push_back((key, generation));
        while self.entries.len() > ICON_TEXTURE_CACHE_LIMIT {
            let Some((oldest_key, oldest_generation)) = self.recent.pop_front() else {
                break;
            };
            if self
                .entries
                .get(&oldest_key)
                .is_some_and(|cached| cached.generation == oldest_generation)
            {
                self.entries.remove(&oldest_key);
            }
        }
        self.compact_recent();
        texture
    }

    #[cfg(test)]
    fn clear(&mut self) {
        self.entries.clear();
        self.recent.clear();
        self.generation = 0;
    }

    fn compact_recent(&mut self) {
        if self.recent.len() > ICON_TEXTURE_CACHE_LIMIT * 4 {
            self.recent.retain(|(key, generation)| {
                self.entries
                    .get(key)
                    .is_some_and(|cached| cached.generation == *generation)
            });
        }
    }
}

fn cached_icon_texture(key: &IconTextureKey) -> Option<gdk::Texture> {
    ICON_TEXTURES.with(|textures| textures.borrow_mut().get(key))
}

fn cache_icon_texture(key: IconTextureKey, texture: gdk::Texture) -> gdk::Texture {
    ICON_TEXTURES.with(|textures| textures.borrow_mut().insert(key, texture))
}

fn recolor_icon_source(source: &str, color: &str) -> String {
    source
        .replace("#8bc9eb", color)
        .replace("#22d3ee", color)
        .replace("#2e3436", color)
}

fn write_if_changed(path: &Path, contents: &[u8]) -> io::Result<()> {
    let is_current = fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_file() && metadata.len() == contents.len() as u64)
        .unwrap_or(false);

    if !is_current {
        crate::storage::atomic_write(path, contents)?;
    }

    Ok(())
}

#[expect(
    unsafe_code,
    reason = "Fontconfig exposes application-font registration only through its C FFI"
)]
fn register_application_fonts(
    bundled: Vec<PathBuf>,
    user: Vec<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: This no-argument Fontconfig call returns a borrowed process-global
    // configuration. We check it for null before passing it to any other FFI call.
    let config = unsafe { fontconfig_sys::FcConfigGetCurrent() };
    if config.is_null() {
        return Err("Fontconfig did not provide a current configuration".into());
    }

    let bundled_count = bundled.len();
    for (index, path) in bundled.into_iter().chain(user).enumerate() {
        let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
            tracing::warn!(path = %path.display(), "skipped a font file with an unusable path");
            continue;
        };

        // SAFETY: `config` was checked above. `name` is a valid, NUL-terminated C string
        // that remains alive for the call, and Fontconfig copies rather than retains it.
        let registered =
            unsafe { fontconfig_sys::FcConfigAppFontAddFile(config, name.as_ptr().cast()) };
        if registered == 0 {
            if index < bundled_count {
                return Err("Fontconfig could not register a bundled font".into());
            }
            tracing::warn!(path = %path.display(), "Fontconfig could not load a user font");
        }
    }

    // SAFETY: `config` is the same checked process-global configuration. Registration
    // runs during single-threaded startup before GTK/Pango creates the application's map.
    let rebuilt = unsafe { fontconfig_sys::FcConfigBuildFonts(config) };
    if rebuilt == 0 {
        return Err("Fontconfig could not rebuild the application font set".into());
    }

    Ok(())
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{
    custom_colored_icon_paintable, folder_decoration_paintable, primary_icon_paintable,
};
