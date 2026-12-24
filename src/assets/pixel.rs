// SPDX-License-Identifier: MIT

//! Icons of the pixel themes: Pixelarticons drawn square by square on whole device
//! pixels, so no edge is ever smoothed.

use std::cell::RefCell;

use gtk::{gdk, gio, glib, graphene, gsk, prelude::*, subclass::prelude::*};

use super::{IconTextureKey, cache_icon_texture, cached_icon_texture, vector};

pub(crate) mod entry;
use entry::Kind;

const RESOURCES: &str = "/io/github/lgse/Strata/icons/pixelarticons/strata-px-";
/// The drawings of icons that GTK looks up by name, such as spin button steps.
const NAMED_ICONS: &str = "/io/github/lgse/Strata/icons/pixel-theme";
/// Upstream draws on this grid, nearly always in squares two units wide.
const GRID: usize = 24;
/// Any multiple of this many device pixels keeps every line of a drawing equally wide.
const STEP: i32 = 12;
const SMALL_SLOT: i32 = 16;
const SLOT: i32 = 24;
/// From this size on, the squares of a drawing are drawn one device pixel apart.
const APART_FROM: f64 = 48.0;
/// How much of a color the user gave a folder goes into its filled part.
const CUSTOM_FILL: f64 = 0.24;

/// The outline and fill of each kind of file, and the background they were chosen for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileColors {
    pub background: String,
    /// In the order of `Kind::ALL`.
    pub kinds: [(String, String); Kind::ALL.len()],
}

impl FileColors {
    fn outline(&self, kind: Kind) -> &str {
        &self.kinds[kind as usize].0
    }

    fn fill(&self, kind: Kind, outline: &str) -> String {
        let (own, fill) = &self.kinds[kind as usize];
        if own == outline {
            return fill.clone();
        }
        mixed(outline, &self.background, CUSTOM_FILL).unwrap_or_else(|| fill.clone())
    }
}

fn mixed(color: &str, background: &str, share: f64) -> Option<String> {
    let (color, background) = (
        gdk::RGBA::parse(color).ok()?,
        gdk::RGBA::parse(background).ok()?,
    );
    let channel = |over: f32, under: f32| {
        let value = f64::from(over) * share + f64::from(under) * (1.0 - share);
        (value * 255.0).round() as u8
    };
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        channel(color.red(), background.red()),
        channel(color.green(), background.green()),
        channel(color.blue(), background.blue()),
    ))
}

thread_local! {
    static ACTIVE: RefCell<Option<FileColors>> = const { RefCell::new(None) };
    static FOLLOWED_SURFACES: RefCell<Vec<glib::WeakRef<gdk::Surface>>> =
        const { RefCell::new(Vec::new()) };
}

/// Whether the drawings themselves were switched on or off.
pub(super) fn set_active(colors: Option<FileColors>) -> bool {
    let active = colors.is_some();
    ACTIVE.replace(colors).is_some() != active
}

pub(crate) fn is_active() -> bool {
    ACTIVE.with_borrow(Option::is_some)
}

/// The outline color of the kind of file `icon` stands for, while a pixel theme is on.
pub(super) fn file_color(icon: &str) -> Option<String> {
    let kind = entry::drawing(icon).map_or(Kind::Document, |(_, kind)| kind);
    ACTIVE.with_borrow(|colors| Some(colors.as_ref()?.outline(kind).to_owned()))
}

pub(super) fn replace_named_icons(active: bool) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);
    let mut paths: Vec<_> = theme
        .resource_path()
        .iter()
        .map(ToString::to_string)
        .collect();
    paths.retain(|path| path != NAMED_ICONS);
    if active {
        paths.insert(0, NAMED_ICONS.to_owned());
    }
    let paths: Vec<_> = paths.iter().map(String::as_str).collect();
    theme.set_resource_path(&paths);
}

/// The logical size that replaces an icon size written for Lucide, whose strokes can be
/// drawn at any size. Text scaling only takes effect in steps that stay sharp.
pub(crate) fn slot_px(base: i32, text_scale: f64) -> i32 {
    let slot = match base {
        ..=12 => SMALL_SLOT,
        _ => ((base + STEP / 2) / STEP * STEP).max(SLOT),
    };
    let steps = ((text_scale * 2.0).floor() / 2.0).max(1.0);
    (f64::from(slot) * steps) as i32
}

/// The largest sharp size, in device pixels, that fits `logical` at `scale`.
fn device_px(logical: f64, scale: f64) -> i32 {
    let step = if logical >= APART_FROM {
        GRID as i32
    } else {
        STEP
    };
    ((logical * scale + 0.01) as i32 / step * step).max(step)
}

type Squares = [[bool; GRID]; GRID];

fn squares(name: &str) -> Option<Squares> {
    let short = name.strip_prefix("strata-")?;
    let data = gio::resources_lookup_data(
        &format!("{RESOURCES}{short}.svg"),
        gio::ResourceLookupFlags::NONE,
    )
    .ok()?;
    let mut surface = vector::surface(std::str::from_utf8(&data).ok()?, GRID as i32)?;
    let stride = surface.stride() as usize;
    let pixels = surface.data().ok()?;
    let mut squares = [[false; GRID]; GRID];
    for (y, row) in squares.iter_mut().enumerate() {
        for (x, filled) in row.iter_mut().enumerate() {
            let start = y * stride + x * 4;
            let argb = u32::from_ne_bytes(pixels[start..start + 4].try_into().ok()?);
            *filled = argb >> 24 > 127;
        }
    }
    Some(squares)
}

fn has_drawing(name: &str) -> bool {
    name.strip_prefix("strata-").is_some_and(|short| {
        gio::resources_get_info(
            &format!("{RESOURCES}{short}.svg"),
            gio::ResourceLookupFlags::NONE,
        )
        .is_ok()
    })
}

/// The empty squares that no path of empty squares connects with the outside.
fn enclosed(ink: &Squares) -> Squares {
    let mut outside = [[false; GRID]; GRID];
    let last = GRID - 1;
    let mut open: Vec<_> = (0..GRID)
        .flat_map(|step| [(0, step), (last, step), (step, 0), (step, last)])
        .collect();
    while let Some((y, x)) = open.pop() {
        if ink[y][x] || outside[y][x] {
            continue;
        }
        outside[y][x] = true;
        open.extend([
            (y.saturating_sub(1), x),
            ((y + 1).min(last), x),
            (y, x.saturating_sub(1)),
            (y, (x + 1).min(last)),
        ]);
    }
    let mut enclosed = *ink;
    for (y, row) in enclosed.iter_mut().enumerate() {
        for (x, square) in row.iter_mut().enumerate() {
            *square = !ink[y][x] && !outside[y][x];
        }
    }
    enclosed
}

struct Block {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
}

/// The two by two squares a drawing is made of. An odd last line joins its neighbor.
fn blocks(mut squares: Squares) -> Vec<Block> {
    let length = |filled: &dyn Fn(usize) -> bool| match (0..4).take_while(|at| filled(*at)).count()
    {
        3 => 3,
        run => run.min(2),
    };
    let mut blocks = Vec::new();
    for y in 0..GRID {
        for x in 0..GRID {
            if !squares[y][x] {
                continue;
            }
            let is_filled =
                |squares: &Squares, y: usize, x: usize| y < GRID && x < GRID && squares[y][x];
            let width = length(&|at| is_filled(&squares, y, x + at));
            let mut height = length(&|at| is_filled(&squares, y + at, x));
            while !(y..y + height).all(|y| (x..x + width).all(|x| squares[y][x])) {
                height -= 1;
            }
            for row in &mut squares[y..y + height] {
                row[x..x + width].fill(false);
            }
            blocks.push(Block {
                x,
                y,
                width,
                height,
            });
        }
    }
    blocks
}

struct Canvas {
    size: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    fn paint(&mut self, squares: &Squares, color: &str, apart: bool) -> Option<()> {
        let color = gdk::RGBA::parse(color).ok()?;
        let channel = |value: f32| (value * 255.0).round() as u8;
        let ink = [color.red(), color.green(), color.blue(), color.alpha()].map(channel);
        if apart {
            self.paint_apart(squares, ink);
            return Some(());
        }
        let source = |position: usize| (2 * position + 1) * GRID / (2 * self.size);
        for (index, pixel) in self.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if squares[source(index / self.size)][source(index % self.size)] {
                *pixel = ink;
            }
        }
        Some(())
    }

    fn paint_apart(&mut self, squares: &Squares, ink: [u8; 4]) {
        let unit = self.size / GRID;
        for block in blocks(*squares) {
            for y in block.y * unit..(block.y + block.height) * unit - 1 {
                for x in block.x * unit..(block.x + block.width) * unit - 1 {
                    let start = (y * self.size + x) * 4;
                    self.pixels[start..start + 4].copy_from_slice(&ink);
                }
            }
        }
    }
}

/// One drawing in its colors, before it has a size.
#[derive(Clone, Default)]
struct Drawing {
    name: String,
    outline: String,
    fill: Option<String>,
}

impl Drawing {
    /// An icon of the interface: an outline in one color.
    fn plain(name: &str, color: &str) -> Option<Self> {
        let name = if has_drawing(name) {
            name
        } else {
            entry::drawing(name)?.0
        };
        Some(Self {
            name: name.to_owned(),
            outline: color.to_owned(),
            fill: None,
        })
    }

    /// An icon of a file view. File types are filled; anything else is an outline.
    fn file(name: &str, color: &str) -> Option<Self> {
        let Some((drawing, kind)) = entry::drawing(name) else {
            return Self::plain(name, color);
        };
        let fill = ACTIVE.with_borrow(|colors| Some(colors.as_ref()?.fill(kind, color)))?;
        Some(Self {
            name: drawing.to_owned(),
            outline: color.to_owned(),
            fill: Some(fill),
        })
    }

    fn texture(&self, device: i32, apart: bool) -> Option<gdk::Texture> {
        let key: IconTextureKey = (
            format!("pixel:{}:{apart}", self.name),
            format!("{}:{:?}", self.outline, self.fill),
            device,
        );
        if let Some(texture) = cached_icon_texture(&key) {
            return Some(texture);
        }
        let outline = squares(&self.name)?;
        let size = usize::try_from(device).ok()?;
        let mut canvas = Canvas {
            size,
            pixels: vec![0; size * size * 4],
        };
        if let Some(fill) = &self.fill {
            canvas.paint(&enclosed(&outline), fill, apart)?;
        }
        canvas.paint(&outline, &self.outline, apart)?;
        let texture = gdk::MemoryTexture::new(
            device,
            device,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(canvas.pixels),
            size * 4,
        );
        Some(cache_icon_texture(key, texture.upcast()))
    }
}

/// Whether a file view shows `icon` as a pixel drawing, which needs `snapshot_file`.
pub(crate) fn draws_file(icon: &str) -> bool {
    is_active() && (entry::drawing(icon).is_some() || has_drawing(icon))
}

/// The pixel theme's version of a file view icon, if one is on and has it.
pub(super) fn file_texture(
    name: &str,
    color: &str,
    logical_px: i32,
    scale_factor: i32,
) -> Option<gdk::Texture> {
    if !is_active() {
        return None;
    }
    let logical = f64::from(logical_px);
    let device = device_px(logical, f64::from(scale_factor));
    Drawing::file(name, color)?.texture(device, logical >= APART_FROM)
}

/// The size of a file view icon, which must not fall below one full drawing.
pub(crate) fn file_icon_px(logical_px: i32) -> i32 {
    if is_active() {
        logical_px.max(SLOT)
    } else {
        logical_px
    }
}

/// Draws a `file_texture` for a slot of `logical_px` in the middle of `widget`.
pub(crate) fn snapshot_file(
    snapshot: &gtk::Snapshot,
    widget: &impl IsA<gtk::Widget>,
    texture: &gdk::Texture,
    logical_px: i32,
) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let size = (f64::from(widget.width()), f64::from(widget.height()));
    let spot = Spot::of(Some(widget), size, f64::from(logical_px));
    snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Nearest, &spot.bounds);
}

/// Makes one unit of `context` one device pixel, starting at a whole one, for a drawing
/// that fills `widget`. Returns how many device pixels a logical one has.
pub(crate) fn use_device_pixels(
    widget: &impl IsA<gtk::Widget>,
    context: &gtk::cairo::Context,
) -> f64 {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let placement = Placement::of(widget);
    let scale = placement.as_ref().map_or_else(
        || f64::from(widget.scale_factor()),
        |placement| placement.scale,
    );
    let size = (f64::from(widget.width()), f64::from(widget.height()));
    let (x, y) = placement.map_or((0.0, 0.0), |placement| placement.offset(size));
    context.translate(x, y);
    context.scale(1.0 / scale, 1.0 / scale);
    scale
}

/// The whole device pixels an icon is drawn on.
struct Spot {
    device: i32,
    bounds: graphene::Rect,
}

impl Spot {
    fn of(widget: Option<&gtk::Widget>, (width, height): (f64, f64), slot: f64) -> Self {
        let placement = widget.and_then(Placement::of);
        let scale = placement.as_ref().map_or_else(
            || widget.map_or(1.0, |widget| f64::from(widget.scale_factor())),
            |placement| placement.scale,
        );
        let device = device_px(slot, scale);
        let side = f64::from(device) / scale;
        let (dx, dy) = placement.map_or((0.0, 0.0), |placement| placement.nudge(side));
        Self {
            device,
            bounds: graphene::Rect::new(
                ((width - side) / 2.0 + dx) as f32,
                ((height - side) / 2.0 + dy) as f32,
                side as f32,
                side as f32,
            ),
        }
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PixelIcon {
        pub(super) image: glib::WeakRef<gtk::Image>,
        pub(super) drawing: RefCell<Drawing>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PixelIcon {
        const NAME: &'static str = "StrataPixelIcon";
        type Type = super::PixelIcon;
        type Interfaces = (gdk::Paintable,);
    }

    impl ObjectImpl for PixelIcon {}

    impl PaintableImpl for PixelIcon {
        fn intrinsic_aspect_ratio(&self) -> f64 {
            1.0
        }

        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                return;
            };
            let image = self.image.upgrade();
            let slot = image
                .as_ref()
                .map(gtk::Image::pixel_size)
                .filter(|size| *size > 0)
                .map_or(width.min(height), |size| {
                    f64::from(size).min(width).min(height)
                });
            let widget = image
                .as_ref()
                .map(|image| image.upcast_ref::<gtk::Widget>());
            let spot = Spot::of(widget, (width, height), slot);
            if let Some(texture) = self
                .drawing
                .borrow()
                .texture(spot.device, slot >= APART_FROM)
            {
                snapshot.append_scaled_texture(&texture, gsk::ScalingFilter::Nearest, &spot.bounds);
            }
        }
    }
}

glib::wrapper! {
    /// Draws at the exact device size of the surface its image is on.
    pub struct PixelIcon(ObjectSubclass<imp::PixelIcon>)
        @implements gdk::Paintable;
}

impl PixelIcon {
    /// The pixel theme's drawing of `name`, if one is on and has it.
    pub(super) fn new(image: &gtk::Image, name: &str, color: &str) -> Option<Self> {
        let drawing = is_active().then(|| Drawing::plain(name, color))??;
        Some(Self::on(image, drawing))
    }

    /// The same for an image that stands for a file, in the colors of its kind.
    pub(super) fn for_file(image: &gtk::Image, name: &str) -> Option<Self> {
        let drawing = Drawing::file(name, &file_color(name)?)?;
        Some(Self::on(image, drawing))
    }

    fn on(image: &gtk::Image, drawing: Drawing) -> Self {
        let icon: Self = glib::Object::new();
        icon.imp().image.set(Some(image));
        icon.imp().drawing.replace(drawing);
        icon
    }

    /// The same drawing for another image, which may sit on another surface.
    fn for_image(&self, image: &gtk::Image) -> Self {
        Self::on(image, self.imp().drawing.borrow().clone())
    }

    fn texture(&self, logical_px: i32, scale_factor: i32) -> Option<gdk::Texture> {
        let logical = f64::from(logical_px);
        let device = device_px(logical, f64::from(scale_factor));
        self.imp()
            .drawing
            .borrow()
            .texture(device, logical >= APART_FROM)
    }
}

/// Shows `source`'s icon in an image that GTK created for a menu item.
pub(crate) fn mirror_icon(source: &gtk::Image, image: &gtk::Image) {
    let Some(paintable) = source.paintable() else {
        return;
    };
    match paintable.downcast::<PixelIcon>() {
        Ok(icon) => image.set_paintable(Some(&icon.for_image(image))),
        Err(paintable) => {
            if let Ok(texture) = paintable.downcast::<gdk::Texture>() {
                image.set_from_gicon(&texture);
            }
        }
    }
}

/// The icon an image shows as a plain picture, for menu models that only carry those.
pub(crate) fn icon_texture(image: &gtk::Image) -> Option<gdk::Texture> {
    match image.paintable()?.downcast::<PixelIcon>() {
        Ok(icon) => icon.texture(image.pixel_size(), image.scale_factor()),
        Err(paintable) => paintable.downcast().ok(),
    }
}

/// Where an icon's center lies on its surface, and how many device pixels a unit has.
struct Placement {
    center: (f64, f64),
    scale: f64,
}

impl Placement {
    fn of(widget: &gtk::Widget) -> Option<Self> {
        let native = widget.native()?;
        let surface = native.surface()?;
        follow_scale(&surface);
        let point = |x: f32, y: f32| widget.compute_point(&native, &graphene::Point::new(x, y));
        let (width, height) = (widget.width() as f32, widget.height() as f32);
        let center = point(width / 2.0, height / 2.0)?;
        // A turned or scaled icon cannot be moved onto the pixel grid by an offset.
        let edge = point(width / 2.0 + 1.0, height / 2.0)?;
        if (edge.x() - center.x() - 1.0).abs() > 0.001 || (edge.y() - center.y()).abs() > 0.001 {
            return None;
        }
        let (left, top) = native.surface_transform();
        Some(Self {
            center: (left + f64::from(center.x()), top + f64::from(center.y())),
            scale: surface.scale(),
        })
    }

    /// The offset that puts a square of `side` units on whole device pixels.
    fn nudge(&self, side: f64) -> (f64, f64) {
        self.offset((side, side))
    }

    fn offset(&self, (width, height): (f64, f64)) -> (f64, f64) {
        let offset = |center: f64, side: f64| {
            let start = (center - side / 2.0) * self.scale;
            // Halves would jump between two pixels as rounding errors change sign.
            ((start - 0.01).round() - start) / self.scale
        };
        (offset(self.center.0, width), offset(self.center.1, height))
    }
}

fn redraw(widget: &gtk::Widget) {
    widget.queue_draw();
    let mut child = widget.first_child();
    while let Some(widget) = child {
        redraw(&widget);
        child = widget.next_sibling();
    }
}

/// GTK keeps an unchanged widget's drawing when only the fractional scale changes.
fn follow_scale(surface: &gdk::Surface) {
    FOLLOWED_SURFACES.with_borrow_mut(|surfaces| {
        surfaces.retain(|known| known.upgrade().is_some());
        if surfaces
            .iter()
            .any(|known| known.upgrade().as_ref() == Some(surface))
        {
            return;
        }
        surfaces.push(surface.downgrade());
        surface.connect_scale_notify(|surface| {
            if let Some(native) = gtk::Native::for_surface(surface) {
                redraw(native.upcast_ref());
            }
        });
    });
}

#[cfg(test)]
mod tests;
