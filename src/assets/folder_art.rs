// SPDX-License-Identifier: MIT

//! Draws folders that have more than a plain color and icon. Each look becomes one small
//! SVG kept in the shared icon texture cache, so a listing draws it once per size.

pub(crate) mod color;
mod shapes;
mod svg;

use gtk::{gdk, gio};

use super::{
    GlyphFit, IconTextureKey, cache_icon_texture, cached_icon_texture, fitted_layout,
    folder_symbols::is_folder_symbol, recolor_icon_source, svg_body, texture_from_surface,
    texture_px_for, vector,
};
use crate::model::{FolderLook, FolderSymbol, SymbolKind};
use shapes::ShapeArt;
use svg::{GRID, Palette};

/// Below this a symbol is drawn bolder.
const SMALL_PX: i32 = 28;
const LETTERS_FONT: &str = "Red Hat Display Bold";

pub(crate) struct FolderArt<'a> {
    pub(crate) look: &'a FolderLook,
    pub(crate) symbol: Option<&'a FolderSymbol>,
    /// Used where the look has no color of its own.
    pub(crate) theme_color: &'a str,
    pub(crate) logical_px: i32,
    pub(crate) scale_factor: i32,
}

impl FolderArt<'_> {
    /// `picture` finds a picture by its id. While it is still loading the folder is drawn
    /// without it, and that stand-in is not kept.
    pub(crate) fn texture(
        &self,
        picture: impl FnOnce(&str) -> Option<cairo::ImageSurface>,
    ) -> Option<gdk::Texture> {
        let key = self.cache_key();
        if let Some(texture) = cached_icon_texture(&key) {
            return Some(texture);
        }
        let picture_id = self.symbol.and_then(|symbol| match &symbol.kind {
            SymbolKind::Picture(id) => Some(id.as_str()),
            _ => None,
        });
        let found = picture_id.and_then(picture);
        let pending = picture_id.is_some() && found.is_none();
        let texture = texture_from_surface(&self.draw(found.as_ref(), key.2)?)?;
        Some(if pending {
            texture
        } else {
            cache_icon_texture(key, texture)
        })
    }

    fn small(&self) -> bool {
        self.logical_px < SMALL_PX
    }

    fn cache_key(&self) -> IconTextureKey {
        let look = FolderLook {
            subfolders: false,
            ..self.look.clone()
        };
        let name = format!(
            "folder-art:{}:{}:{}",
            self.small(),
            look.to_preference_string().unwrap_or_default(),
            self.symbol
                .map(FolderSymbol::to_preference_string)
                .unwrap_or_default(),
        );
        (
            name,
            self.theme_color.to_owned(),
            texture_px_for(self.logical_px, self.scale_factor),
        )
    }

    fn draw(
        &self,
        picture: Option<&cairo::ImageSurface>,
        texture_px: i32,
    ) -> Option<cairo::ImageSurface> {
        let art = shapes::art(self.look.shape);
        let palette = Palette::of(self.look, self.theme_color);
        let canvas = Canvas { art, texture_px };
        if let (Some(symbol), Some(picture)) = (self.symbol.filter(|symbol| symbol.whole), picture)
        {
            return whole_picture(picture, symbol, texture_px);
        }
        let mut body = svg::folder(self.look, art, &palette);
        let ink = self
            .symbol
            .and_then(|symbol| symbol.ink.clone())
            .unwrap_or_else(|| palette.ink());
        if let Some(FolderSymbol {
            kind: SymbolKind::Icon(name),
            ..
        }) = self.symbol
            && let Some(icon) = icon_body(name, &ink)
        {
            body.push_str(&svg::symbol(&icon, self.symbol?, art, &ink, self.small()));
        }
        let surface = canvas.render(&body)?;
        if let Some(symbol) = self.symbol {
            match &symbol.kind {
                SymbolKind::Icon(_) => {}
                SymbolKind::Emoji(emoji) => canvas.write(&surface, emoji, "emoji", symbol, &ink)?,
                SymbolKind::Letters(letters) => {
                    canvas.write(&surface, letters, LETTERS_FONT, symbol, &ink)?;
                }
                SymbolKind::Picture(_) => {
                    if let Some(picture) = picture {
                        canvas.cover(&surface, picture, symbol, self.look)?;
                    }
                }
            }
        }
        Some(surface)
    }
}

fn icon_body(name: &str, ink: &str) -> Option<String> {
    if !is_folder_symbol(name) {
        return None;
    }
    let path = format!("/io/github/lgse/Strata/icons/scalable/actions/{name}.svg");
    let data = gio::resources_lookup_data(&path, gio::ResourceLookupFlags::NONE).ok()?;
    let source = recolor_icon_source(std::str::from_utf8(data.as_ref()).ok()?, ink);
    svg_body(&source).map(str::to_owned)
}

struct Canvas {
    art: &'static ShapeArt,
    texture_px: i32,
}

impl Canvas {
    fn render(&self, body: &str) -> Option<cairo::ImageSurface> {
        vector::surface(&svg::document(body), self.texture_px)
    }

    fn grid_context(&self, surface: &cairo::ImageSurface) -> Option<cairo::Context> {
        let context = cairo::Context::new(surface).ok()?;
        let scale = f64::from(self.texture_px) / GRID;
        context.scale(scale, scale);
        Some(context)
    }

    fn write(
        &self,
        surface: &cairo::ImageSurface,
        text: &str,
        font: &'static str,
        symbol: &FolderSymbol,
        ink: &str,
    ) -> Option<()> {
        let context = self.grid_context(surface)?;
        let (x, y, size) = svg::placed(symbol, self.art);
        let fit = GlyphFit {
            font,
            size,
            width: size * 1.25,
            height: size,
        };
        let (layout, extent) = fitted_layout(&context, text, &fit);
        context.translate(x, y);
        context.rotate(f64::from(symbol.angle).to_radians());
        let ink = gdk::RGBA::parse(ink).unwrap_or(gdk::RGBA::WHITE);
        context.set_source_rgb(ink.red().into(), ink.green().into(), ink.blue().into());
        context.move_to(
            -f64::from(extent.x()) - f64::from(extent.width()) / 2.0,
            -f64::from(extent.y()) - f64::from(extent.height()) / 2.0,
        );
        pangocairo::functions::show_layout(&context, &layout);
        Some(())
    }

    /// Fills the folder's front with `picture`, keeping the light of its finish on top.
    fn cover(
        &self,
        surface: &cairo::ImageSurface,
        picture: &cairo::ImageSurface,
        symbol: &FolderSymbol,
        look: &FolderLook,
    ) -> Option<()> {
        let front = self.art.front;
        let mask = self.render(&format!(r##"<path d="{front}" fill="#fff"/>"##))?;
        let filled =
            cairo::ImageSurface::create(cairo::Format::ARgb32, self.texture_px, self.texture_px)
                .ok()?;
        let (left, top, width, height) = self.art.front_box;
        let frame = Frame {
            center: (left + width / 2.0, top + height / 2.0),
            scale: (width / f64::from(picture.width())).max(height / f64::from(picture.height())),
        };
        frame.paint(&self.grid_context(&filled)?, picture, symbol)?;
        let light = self.render(&svg::finish(look.finish, front))?;
        let context = cairo::Context::new(surface).ok()?;
        context.set_source_surface(&filled, 0.0, 0.0).ok()?;
        context.mask_surface(&mask, 0.0, 0.0).ok()?;
        context.set_source_surface(&light, 0.0, 0.0).ok()?;
        context.paint().ok()
    }
}

/// Where a picture lands on the grid, before the user's own placement.
struct Frame {
    center: (f64, f64),
    scale: f64,
}

impl Frame {
    fn paint(
        &self,
        context: &cairo::Context,
        picture: &cairo::ImageSurface,
        symbol: &FolderSymbol,
    ) -> Option<()> {
        let scale = self.scale * f64::from(symbol.size) / 100.0;
        context.translate(
            self.center.0 + f64::from(symbol.x) / 100.0 * GRID,
            self.center.1 + f64::from(symbol.y) / 100.0 * GRID,
        );
        context.rotate(f64::from(symbol.angle).to_radians());
        context.scale(scale, scale);
        context
            .set_source_surface(
                picture,
                -f64::from(picture.width()) / 2.0,
                -f64::from(picture.height()) / 2.0,
            )
            .ok()?;
        context.paint().ok()
    }
}

/// `picture` in place of an icon, as large as fits.
fn whole_picture(
    picture: &cairo::ImageSurface,
    symbol: &FolderSymbol,
    texture_px: i32,
) -> Option<cairo::ImageSurface> {
    const MARGIN: f64 = 4.0;
    let surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, texture_px, texture_px).ok()?;
    let context = cairo::Context::new(&surface).ok()?;
    let grid = f64::from(texture_px) / GRID;
    context.scale(grid, grid);
    let longest = f64::from(picture.width().max(picture.height()).max(1));
    let frame = Frame {
        center: (GRID / 2.0, GRID / 2.0),
        scale: (GRID - MARGIN * 2.0) / longest,
    };
    frame.paint(&context, picture, symbol)?;
    drop(context);
    Some(surface)
}

#[cfg(test)]
mod tests;
