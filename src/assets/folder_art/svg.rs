// SPDX-License-Identifier: MIT

//! Builds the SVG of a folder's body and its bundled symbol.

use std::fmt::Write;

use super::{color::Rgb, shapes::ShapeArt};
use crate::model::{BlendDirection, FolderFinish, FolderLook, FolderSymbol, FolderTexture};

pub(super) const GRID: f64 = 96.0;

/// The colors a folder is drawn in, worked out from its one or two chosen ones.
pub(super) struct Palette {
    base: Rgb,
    end: Option<Rgb>,
}

impl Palette {
    pub(super) fn of(look: &FolderLook, theme_color: &str) -> Self {
        let chosen = look.color.as_ref().map_or(theme_color, |color| color.hex());
        Self {
            base: Rgb::parse(chosen),
            end: look.end.as_deref().map(Rgb::parse),
        }
    }

    /// The tone a symbol has to stand out against.
    pub(super) fn average(&self) -> Rgb {
        self.end.map_or(self.base, |end| self.base.mix(end, 0.5))
    }

    pub(super) fn ink(&self) -> String {
        super::super::contrasting_foreground(&self.average().hex()).to_owned()
    }
}

/// `body` in an SVG document on the 96 × 96 grid.
pub(super) fn document(body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96">{body}</svg>"#
    )
}

pub(super) fn folder(look: &FolderLook, art: &ShapeArt, palette: &Palette) -> String {
    let average = palette.average();
    let (shade, shine) = (
        average.mix(Rgb::BLACK, 0.34).hex(),
        average.mix(Rgb::WHITE, 0.55).hex(),
    );
    let tinted = |details: &str| {
        details
            .replace("{shade}", &shade)
            .replace("{shine}", &shine)
    };
    let mut body = blend(look, palette);
    if !art.back.is_empty() {
        let back = palette.base.mix(Rgb::BLACK, 0.26).hex();
        let _ = write!(body, r#"<path d="{}" fill="{back}"/>"#, art.back);
    }
    body.push_str(&tinted(art.inside));
    let opacity = if look.finish == FolderFinish::Glass {
        0.76
    } else {
        1.0
    };
    let _ = write!(
        body,
        r#"<path d="{}" fill="url(#blend)" fill-opacity="{opacity}"/>"#,
        art.front
    );
    body.push_str(&texture(look.texture, art.front, &shade));
    body.push_str(&finish(look.finish, art.front));
    body.push_str(&tinted(art.details));
    body
}

fn blend(look: &FolderLook, palette: &Palette) -> String {
    let stops = format!(
        r#"<stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/>"#,
        palette.base.hex(),
        palette.end.unwrap_or(palette.base).hex()
    );
    let vector = match look.direction {
        BlendDirection::Radial => {
            return format!(
                r#"<defs><radialGradient id="blend" cx=".5" cy=".5" r=".7">{stops}</radialGradient></defs>"#
            );
        }
        BlendDirection::Down => r#"x1="0" y1="0" x2="0" y2="1""#,
        BlendDirection::Across => r#"x1="0" y1="0" x2="1" y2="0""#,
        BlendDirection::Diagonal => r#"x1="0" y1="0" x2="1" y2="1""#,
    };
    format!(r#"<defs><linearGradient id="blend" {vector}>{stops}</linearGradient></defs>"#)
}

fn texture(texture: FolderTexture, front: &str, shade: &str) -> String {
    let (size, transform, marks) = match texture {
        FolderTexture::Smooth => return String::new(),
        FolderTexture::Stripes => (
            (10, 10),
            "rotate(45)",
            r#"<path d="M0 0h5v10H0Z" fill="{shade}"/>"#,
        ),
        FolderTexture::Dots => (
            (10, 10),
            "",
            r#"<circle cx="5" cy="5" r="2" fill="{shade}"/>"#,
        ),
        FolderTexture::Grid => (
            (12, 12),
            "",
            r#"<path d="M0 .75h12M.75 0v12" stroke="{shade}" stroke-width="1.5"/>"#,
        ),
        FolderTexture::Checks => (
            (10, 10),
            "",
            r#"<path d="M0 0h5v5H0ZM5 5h5v5H5Z" fill="{shade}"/>"#,
        ),
        FolderTexture::Waves => (
            (16, 10),
            "",
            r#"<path d="M0 5q4-5 8 0t8 0" fill="none" stroke="{shade}" stroke-width="2"/>"#,
        ),
        FolderTexture::Wood => (
            (96, 18),
            "",
            r#"<path d="M0 3q24 5 48 0t48 0M0 9q16-4 34 0t62 0M0 15q30 4 52-1t44 1" fill="none" stroke="{shade}" stroke-width="1.6"/>"#,
        ),
    };
    let transform = if transform.is_empty() {
        String::new()
    } else {
        format!(r#" patternTransform="{transform}""#)
    };
    format!(
        r#"<defs><pattern id="texture" width="{}" height="{}" patternUnits="userSpaceOnUse"{transform}>{}</pattern></defs><path d="{front}" fill="url(#texture)" fill-opacity=".42"/>"#,
        size.0,
        size.1,
        marks.replace("{shade}", shade)
    )
}

/// Light on the front panel; also drawn over a cover picture.
pub(super) fn finish(finish: FolderFinish, front: &str) -> String {
    let (stops, rim): (&[(f64, &str, f64)], f64) = match finish {
        FolderFinish::Matte => return String::new(),
        FolderFinish::Satin => (
            &[
                (0.0, "#fff", 0.3),
                (0.5, "#fff", 0.0),
                (0.55, "#000", 0.0),
                (1.0, "#000", 0.18),
            ],
            0.22,
        ),
        FolderFinish::Glass => (
            &[
                (0.0, "#fff", 0.5),
                (0.46, "#fff", 0.16),
                (0.47, "#fff", 0.0),
                (1.0, "#fff", 0.12),
            ],
            0.6,
        ),
        FolderFinish::Metal => (
            &[
                (0.0, "#fff", 0.42),
                (0.2, "#000", 0.06),
                (0.42, "#fff", 0.34),
                (0.66, "#000", 0.2),
                (0.84, "#fff", 0.14),
                (1.0, "#000", 0.2),
            ],
            0.4,
        ),
    };
    let mut light =
        String::from(r#"<defs><linearGradient id="light" x1="0" y1="0" x2="0" y2="1">"#);
    for (offset, color, opacity) in stops {
        let _ = write!(
            light,
            r#"<stop offset="{offset}" stop-color="{color}" stop-opacity="{opacity}"/>"#
        );
    }
    let _ = write!(
        light,
        r##"</linearGradient></defs><path d="{front}" fill="url(#light)"/><path d="{front}" fill="none" stroke="#fff" stroke-opacity="{rim}" stroke-width="1.2"/>"##
    );
    light
}

/// A bundled 24 × 24 icon, given as the inside of its SVG.
pub(super) fn symbol(
    icon: &str,
    symbol: &FolderSymbol,
    art: &ShapeArt,
    ink: &str,
    small: bool,
) -> String {
    let (x, y, size) = placed(symbol, art);
    // A list row leaves a symbol only a few pixels, so it is drawn larger and bolder there.
    let (grow, stroke) = if small { (1.15, 3.2) } else { (1.0, 2.6) };
    format!(
        r#"<g transform="translate({x} {y}) rotate({angle}) scale({scale}) translate(-12 -12)" fill="none" stroke="{ink}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{icon}</g>"#,
        angle = symbol.angle,
        scale = size * grow / 24.0,
    )
}

/// The symbol's center and size on the grid.
pub(super) fn placed(symbol: &FolderSymbol, art: &ShapeArt) -> (f64, f64, f64) {
    let (x, y, size) = art.face;
    (
        x + f64::from(symbol.x) / 100.0 * GRID,
        y + f64::from(symbol.y) / 100.0 * GRID,
        size * f64::from(symbol.size) / 100.0,
    )
}
