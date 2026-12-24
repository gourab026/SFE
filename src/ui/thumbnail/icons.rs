// SPDX-License-Identifier: MIT

//! Fallback icons and the per-path styles (colors, shapes, symbols and pictures) drawn in
//! place of a thumbnail, kept current as they change.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
};

use gtk::{gdk, glib, prelude::*};

use super::{
    super::preferences::{ItemStyle, PreferenceManager},
    ThumbnailSlot, cancel_thumbnail, clear_displayed_thumbnail, pictures, prepare_thumbnail_target,
    viewport,
};
use crate::{
    assets::{
        self, IconContext,
        folder_art::FolderArt,
        icons::{FOLDER, FOLDER_LOCK},
    },
    model::{FolderLook, FolderSymbol, SymbolKind},
};

thread_local! {
    pub(super) static TRACKED_CUSTOMIZED_ICONS: RefCell<HashMap<usize, TrackedCustomizedIcon>> =
        RefCell::new(HashMap::new());
    static TRACKED_CUSTOMIZED_IMAGES: RefCell<HashMap<usize, TrackedCustomizedImage>> =
        RefCell::new(HashMap::new());
    static REFRESHING_CUSTOMIZED_ICONS: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct TrackedCustomizedIcon {
    image: glib::WeakRef<ThumbnailSlot>,
    path: PathBuf,
    icon: String,
    customized: bool,
}

struct TrackedCustomizedImage {
    image: glib::WeakRef<gtk::Image>,
    subject: ImageSubject,
    default_icon: String,
    kind: ImageIconKind,
}

#[derive(Clone)]
enum ImageSubject {
    Path(PathBuf),
    /// A style of no item, tracked while its picture may still be loading.
    Style(ItemStyle),
}

#[derive(Clone, Copy)]
enum ImageIconKind {
    Default,
    Folder,
}

/// The size, scale and context a slot renders its icon at.
#[derive(Clone, Copy)]
struct IconSizing {
    size: i32,
    scale_factor: i32,
    context: IconContext,
}

impl IconSizing {
    fn of(image: &ThumbnailSlot) -> Self {
        Self {
            size: image.icon_pixel_size(),
            scale_factor: image.scale_factor(),
            context: image.icon_context(),
        }
    }

    fn paint(self, icon: &str, color: &str) -> Option<gdk::Texture> {
        assets::sized_icon_paintable(icon, color, self.size, self.scale_factor, self.context)
    }
}

/// The icon a slot shows for an item without a thumbnail.
struct PathIcon {
    texture: Option<gdk::Texture>,
    /// Came from the pixel theme's drawings.
    pixels: bool,
    customized: bool,
}

impl PathIcon {
    fn show(&self, image: &ThumbnailSlot, icon: &str) {
        image.set_fallback(icon, self.texture.as_ref(), self.pixels);
    }
}

/// How an item is drawn: its look and symbol, whether or not it is a folder.
struct Customization {
    look: FolderLook,
    symbol: Option<FolderSymbol>,
    folder: bool,
    set: bool,
}

impl Customization {
    fn of(path: &Path, folder: bool) -> Self {
        let preferences = PreferenceManager::shared();
        let style = if folder {
            preferences.folder_style(path)
        } else {
            preferences.item_style(path)
        };
        Self::from_style(&style, folder)
    }

    fn from_style(style: &ItemStyle, folder: bool) -> Self {
        let (look, symbol) = (style.look(), style.symbol());
        Self {
            set: symbol.is_some() || look.color.is_some() || !look.is_plain(),
            look,
            symbol,
            folder,
        }
    }

    /// The saved color, else `fallback`: the folder color in file views, the
    /// interface color elsewhere.
    fn color_or(&self, fallback: impl FnOnce() -> String) -> String {
        self.look
            .color
            .as_ref()
            .map_or_else(fallback, |color| color.hex().to_owned())
    }

    /// A named icon that takes the place of `fallback`.
    fn icon<'a>(&'a self, fallback: &'a str) -> &'a str {
        match self.symbol.as_ref().map(|symbol| &symbol.kind) {
            Some(SymbolKind::Icon(name)) => name,
            _ => fallback,
        }
    }

    /// What a single named icon cannot show: a drawn folder or a picture.
    fn artwork(
        &self,
        sizing: IconSizing,
        theme_color: impl FnOnce() -> String,
    ) -> Option<gdk::Texture> {
        if self.folder {
            return self.folder_artwork(sizing, theme_color);
        }
        match &self.symbol.as_ref()?.kind {
            SymbolKind::Picture(_) => {
                let symbol = FolderSymbol {
                    whole: true,
                    ..self.symbol.clone()?
                };
                self.draw(sizing, Some(&symbol), &theme_color())
            }
            SymbolKind::Icon(_) | SymbolKind::Letters(_) => None,
        }
    }

    fn folder_artwork(
        &self,
        sizing: IconSizing,
        theme_color: impl FnOnce() -> String,
    ) -> Option<gdk::Texture> {
        let symbol = self.symbol.as_ref();
        if !self.look.is_plain() || symbol.is_some_and(|symbol| !symbol.is_plain()) {
            return self.draw(sizing, symbol, &theme_color());
        }
        assets::sized_folder_decoration_paintable(
            &symbol?.to_preference_string(),
            &self.color_or(theme_color),
            sizing.size,
            sizing.scale_factor,
            sizing.context,
        )
    }

    fn draw(
        &self,
        sizing: IconSizing,
        symbol: Option<&FolderSymbol>,
        theme_color: &str,
    ) -> Option<gdk::Texture> {
        FolderArt {
            look: &self.look,
            symbol,
            theme_color,
            logical_px: sizing.size,
            scale_factor: sizing.scale_factor,
        }
        .texture(pictures::decoded)
    }
}

fn is_folder_icon(icon: &str) -> bool {
    icon == FOLDER || icon == FOLDER_LOCK
}

pub(in crate::ui) fn show_fallback_icon(image: &ThumbnailSlot, icon: &str, size: i32) {
    viewport::cancel_metadata(image.as_ptr() as usize);
    image.set_thumbnail_source(None);
    set_fallback_icon(image, None, icon, size);
}

pub(super) fn set_fallback_icon(
    image: &ThumbnailSlot,
    path: Option<&Path>,
    icon: &str,
    size: i32,
) -> (usize, u64) {
    let ids = prepare_thumbnail_target(image, size);
    clear_displayed_thumbnail(image);
    let drawn = path_icon(path, icon, IconSizing::of(image));
    drawn.show(image, icon);
    if let Some(p) = path {
        register_tracked_icon(image, p, icon, drawn.customized);
    } else {
        TRACKED_CUSTOMIZED_ICONS.with_borrow_mut(|icons| {
            icons.remove(&(image.as_ptr() as usize));
        });
    }
    ids
}

/// A metadata fill can find that a bound folder needs administrator access; a
/// folder the user customized keeps its icon, as a fresh bind would.
pub(in crate::ui) fn show_locked_folder(image: &ThumbnailSlot) {
    if image.fallback_icon().as_deref() != Some(FOLDER) {
        return;
    }
    let customized = TRACKED_CUSTOMIZED_ICONS.with_borrow_mut(|icons| {
        match icons.get_mut(&(image.as_ptr() as usize)) {
            Some(tracked) if tracked.customized => true,
            Some(tracked) => {
                tracked.icon = FOLDER_LOCK.to_owned();
                false
            }
            None => false,
        }
    });
    if customized {
        return;
    }
    path_icon(None, FOLDER_LOCK, IconSizing::of(image)).show(image, FOLDER_LOCK);
}

pub(in crate::ui) fn show_customized_icon(
    image: &ThumbnailSlot,
    path: &Path,
    fallback_icon: &str,
    size: i32,
) {
    viewport::cancel_metadata(image.as_ptr() as usize);
    image.set_thumbnail_source(None);
    set_fallback_icon(image, Some(path), fallback_icon, size);
}

pub(in crate::ui) fn show_customized_icon_image(
    image: &gtk::Image,
    path: &Path,
    fallback_icon: &str,
    size: i32,
) {
    size_image(image, size);
    show_path_icon_image(image, path, fallback_icon, ImageIconKind::Default);
}

/// Leaves sizing alone: the image follows the live interface scale, and a size
/// request taken here would outlast a later text-size change.
pub(in crate::ui) fn show_customized_folder_image(
    image: &gtk::Image,
    path: &Path,
    default_icon: &str,
) {
    show_path_icon_image(image, path, default_icon, ImageIconKind::Folder);
}

fn size_image(image: &gtk::Image, size: i32) {
    let size = assets::fixed_icon_px(size);
    if image.pixel_size() != size {
        image.set_pixel_size(size);
    }
    if image.width_request() != size || image.height_request() != size {
        image.set_size_request(size, size);
    }
}

fn show_path_icon_image(image: &gtk::Image, path: &Path, default_icon: &str, kind: ImageIconKind) {
    let subject = ImageSubject::Path(path.to_path_buf());
    draw_image(image, &subject, default_icon, kind);
    track_image(image, subject, default_icon, kind);
}

fn track_image(image: &gtk::Image, subject: ImageSubject, default_icon: &str, kind: ImageIconKind) {
    TRACKED_CUSTOMIZED_IMAGES.with_borrow_mut(|images| {
        images.retain(|_, tracked| tracked.image.upgrade().is_some());
        images.insert(
            image.as_ptr() as usize,
            TrackedCustomizedImage {
                image: image.downgrade(),
                subject,
                default_icon: default_icon.to_owned(),
                kind,
            },
        );
    });
}

fn path_icon(path: Option<&Path>, fallback_icon: &str, sizing: IconSizing) -> PathIcon {
    let Some(path) = path else {
        return PathIcon {
            texture: sizing.paint(fallback_icon, &assets::entry_icon_color(fallback_icon)),
            pixels: assets::pixel::draws_file(fallback_icon),
            customized: false,
        };
    };
    let customization = Customization::of(path, is_folder_icon(fallback_icon));
    let theme_color = || assets::entry_icon_color(fallback_icon);
    if let Some(artwork) = customization.artwork(sizing, theme_color) {
        return PathIcon {
            texture: Some(artwork),
            pixels: false,
            customized: customization.set,
        };
    }
    let icon = customization.icon(fallback_icon);
    let color = customization.color_or(|| assets::entry_icon_color(icon));
    PathIcon {
        texture: sizing.paint(icon, &color),
        pixels: assets::pixel::draws_file(icon),
        customized: customization.set,
    }
}

fn apply_path_customization(image: &ThumbnailSlot, path: &Path, fallback_icon: &str) -> bool {
    let drawn = path_icon(Some(path), fallback_icon, IconSizing::of(image));
    drawn.show(image, fallback_icon);
    drawn.customized
}

fn draw_image(image: &gtk::Image, subject: &ImageSubject, default_icon: &str, kind: ImageIconKind) {
    let folder = matches!(kind, ImageIconKind::Folder) || is_folder_icon(default_icon);
    let customization = match subject {
        ImageSubject::Path(path) => Customization::of(path, folder),
        ImageSubject::Style(style) => Customization::from_style(style, folder),
    };
    set_customized_image_icon(image, &customization, default_icon, kind);
}

fn set_customized_image_icon(
    image: &gtk::Image,
    customization: &Customization,
    default_icon: &str,
    kind: ImageIconKind,
) {
    let sizing = IconSizing {
        size: image.pixel_size(),
        scale_factor: image.scale_factor(),
        context: IconContext::Interface,
    };
    if let Some(texture) = customization.artwork(sizing, assets::primary_icon_color) {
        assets::set_fixed_icon(image, &texture);
        return;
    }
    let icon = customization.icon(default_icon);
    match (&customization.look.color, kind) {
        (Some(color), _) => assets::set_custom_colored_icon(image, icon, color.hex()),
        (None, ImageIconKind::Default) => assets::set_file_icon(image, icon),
        (None, ImageIconKind::Folder) => assets::set_primary_icon(image, icon),
    }
}

/// Shows a style that belongs to no item yet, such as a choice in Customize.
pub(in crate::ui) fn show_style_image(
    image: &gtk::Image,
    style: &ItemStyle,
    default_icon: &str,
    size: i32,
) {
    size_image(image, size);
    let (subject, kind) = (ImageSubject::Style(style.clone()), ImageIconKind::Default);
    draw_image(image, &subject, default_icon, kind);
    let pictured = style
        .symbol()
        .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Picture(_)));
    if pictured {
        track_image(image, subject, default_icon, kind);
    } else {
        TRACKED_CUSTOMIZED_IMAGES.with_borrow_mut(|images| {
            images.remove(&(image.as_ptr() as usize));
        });
    }
}

pub(in crate::ui) fn refresh_slot_icon(image: &ThumbnailSlot) {
    if image.texture().is_some() {
        return;
    }
    let tracked = TRACKED_CUSTOMIZED_ICONS.with_borrow(|icons| {
        icons
            .get(&(image.as_ptr() as usize))
            .map(|tracked| (tracked.path.clone(), tracked.icon.clone()))
    });
    if let Some((path, icon)) = tracked {
        apply_path_customization(image, &path, &icon);
    } else if let Some(icon) = image.fallback_icon() {
        path_icon(None, &icon, IconSizing::of(image)).show(image, &icon);
    }
}

fn register_tracked_icon(image: &ThumbnailSlot, path: &Path, icon: &str, customized: bool) {
    TRACKED_CUSTOMIZED_ICONS.with_borrow_mut(|icons| {
        icons.insert(
            image.as_ptr() as usize,
            TrackedCustomizedIcon {
                image: image.downgrade(),
                path: path.to_path_buf(),
                icon: icon.to_owned(),
                customized,
            },
        );
    });
}

pub(in crate::ui) fn refresh_customized_icons_within(roots: &[PathBuf]) {
    refresh_tracked_icons(|tracked| roots.iter().any(|root| tracked.path.starts_with(root)));
    refresh_tracked_images(|subject| match subject {
        ImageSubject::Path(path) => roots.iter().any(|root| path.starts_with(root)),
        ImageSubject::Style(_) => false,
    });
}

pub(in crate::ui) fn refresh_all_customized_icons() {
    refresh_tracked_icons(|_| true);
    refresh_tracked_images(|_| true);
}

fn refresh_tracked_images(matches: impl Fn(&ImageSubject) -> bool) {
    let pending = TRACKED_CUSTOMIZED_IMAGES.with_borrow_mut(|images| {
        images.retain(|_, tracked| tracked.image.upgrade().is_some());
        images
            .values()
            .filter(|tracked| matches(&tracked.subject))
            .filter_map(|tracked| {
                Some((
                    tracked.image.upgrade()?,
                    tracked.subject.clone(),
                    tracked.default_icon.clone(),
                    tracked.kind,
                ))
            })
            .collect::<Vec<_>>()
    });
    for (image, subject, default_icon, kind) in pending {
        draw_image(&image, &subject, &default_icon, kind);
    }
}

fn refresh_tracked_icons(matches: impl Fn(&TrackedCustomizedIcon) -> bool) {
    if REFRESHING_CUSTOMIZED_ICONS.with(|busy| busy.replace(true)) {
        return;
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            REFRESHING_CUSTOMIZED_ICONS.with(|busy| busy.set(false));
        }
    }
    let _reset = Reset;
    let pending = TRACKED_CUSTOMIZED_ICONS.with(|icons| {
        icons
            .borrow()
            .values()
            .filter(|tracked| matches(tracked))
            .filter_map(|tracked| {
                let image = tracked.image.upgrade()?;
                image
                    .texture()
                    .is_none()
                    .then(|| (image, tracked.path.clone(), tracked.icon.clone()))
            })
            .collect::<Vec<_>>()
    });
    for (image, path, icon) in pending {
        refresh_tracked_icon(&image, &path, &icon);
    }
}

fn refresh_tracked_icon(image: &ThumbnailSlot, path: &Path, icon: &str) {
    if PreferenceManager::shared().custom_icon(path).is_some() {
        cancel_thumbnail(image.as_ptr() as usize);
    }
    let customized = apply_path_customization(image, path, icon);
    TRACKED_CUSTOMIZED_ICONS.with(|icons| {
        let Ok(mut icons) = icons.try_borrow_mut() else {
            return;
        };
        if let Some(tracked) = icons.get_mut(&(image.as_ptr() as usize)) {
            tracked.customized = customized;
        }
    });
}
