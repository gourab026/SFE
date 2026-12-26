// SPDX-License-Identifier: MIT

use std::cell::{Cell, RefCell};

use gtk::{gdk, gdk::prelude::*, glib, graphene, prelude::*, subclass::prelude::*};

#[cfg(test)]
mod tests;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ThumbnailSlot {
        pub slot: Cell<i32>,
        pub(crate) icon_context: Cell<crate::assets::IconContext>,
        pub content_inset: Cell<i32>,
        pub limit_fallback_height: Cell<bool>,
        /// A thumbnail covers the whole slot, and what sticks out is cut off.
        pub fills: Cell<bool>,
        pub fallback_scale: Cell<f64>,
        pub texture: RefCell<Option<gdk::Texture>>,
        pub(super) thumbnail_source: RefCell<Option<super::super::ThumbnailSource>>,
        pub decoration: RefCell<Option<gdk::Texture>>,
        pub provider_path: RefCell<Option<String>>,
        pub provider_retry: Cell<bool>,
        pub decoration_description: RefCell<Option<String>>,
        pub fallback: RefCell<Option<gdk::Texture>>,
        pub fallback_icon: RefCell<Option<String>>,
        /// The fallback is a pixel drawing, which must not be scaled smoothly.
        pub fallback_pixels: Cell<bool>,
        pub(crate) mark: Cell<crate::ui::browser::ClipboardMark>,
        pub hidden: Cell<bool>,
        pub base_opacity: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ThumbnailSlot {
        const NAME: &'static str = "StrataThumbnailSlot";
        type Type = super::ThumbnailSlot;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for ThumbnailSlot {
        fn dispose(&self) {
            super::super::forget_slot(self.obj().as_ptr() as usize);
            crate::ui::file_providers::forget(self.obj().as_ptr() as usize);
        }
    }

    impl WidgetImpl for ThumbnailSlot {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        fn measure(&self, _orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let size = self.slot.get().max(1);
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let width = f64::from(obj.width());
            let height = f64::from(obj.height());
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            let mark_icon = match self.mark.get() {
                crate::ui::browser::ClipboardMark::None => None,
                crate::ui::browser::ClipboardMark::Copy => Some(crate::assets::icons::COPY),
                crate::ui::browser::ClipboardMark::Cut => Some(crate::assets::icons::SCISSORS),
            };
            let marked = mark_icon.is_some();

            let texture = mark_icon
                .and_then(|name| {
                    crate::assets::sized_icon_paintable(
                        name,
                        &crate::assets::primary_icon_color(),
                        obj.icon_pixel_size(),
                        obj.scale_factor(),
                        obj.icon_context(),
                    )
                })
                .or_else(|| self.texture.borrow().clone())
                .or_else(|| self.fallback.borrow().clone());

            let Some(texture) = texture else {
                return;
            };
            if self.shows_pixel_drawing(mark_icon) {
                crate::assets::pixel::snapshot_file(
                    snapshot,
                    &*obj,
                    &texture,
                    obj.icon_pixel_size(),
                );
                self.snapshot_decoration(snapshot, width, height);
                return;
            }

            snapshot.save();
            let (draw_width, draw_height) = self.drawn_size(&texture, marked);
            snapshot.translate(&graphene::Point::new(
                ((width - draw_width) / 2.0) as f32,
                ((height - draw_height) / 2.0) as f32,
            ));
            snapshot_texture(snapshot, &texture, draw_width, draw_height);
            snapshot.restore();
            self.snapshot_decoration(snapshot, width, height);
        }
    }

    impl ThumbnailSlot {
        /// The room `texture` is fitted into.
        fn drawn_size(&self, texture: &gdk::Texture, marked: bool) -> (f64, f64) {
            let (width, height) = (
                f64::from(self.obj().width()),
                f64::from(self.obj().height()),
            );
            let is_thumbnail = self.texture.borrow().is_some() && !marked;
            if is_thumbnail && self.fills.get() {
                return covering(texture, width, height);
            }
            let scale = if is_thumbnail || marked {
                1.0
            } else {
                self.fallback_scale.get()
            };
            let inset = f64::from(self.content_inset.get())
                .min((width - 1.0) / 2.0)
                .min((height - 1.0) / 2.0);
            (
                (width - 2.0 * inset) * scale,
                (height - 2.0 * inset) * scale,
            )
        }

        fn shows_pixel_drawing(&self, mark_icon: Option<&str>) -> bool {
            mark_icon.map_or_else(
                || self.texture.borrow().is_none() && self.fallback_pixels.get(),
                crate::assets::pixel::draws_file,
            )
        }

        fn snapshot_decoration(&self, snapshot: &gtk::Snapshot, width: f64, height: f64) {
            if let Some(badge) = self.decoration.borrow().as_ref() {
                let size = (width.min(height) * 0.55).clamp(10.0, 24.0) as f32;
                snapshot.append_texture(
                    badge,
                    &graphene::Rect::new(width as f32 - size, height as f32 - size, size, size),
                );
            }
        }
    }
}

fn snapshot_texture(snapshot: &gtk::Snapshot, texture: &gdk::Texture, width: f64, height: f64) {
    let intrinsic_w = f64::from(texture.width().max(0));
    let intrinsic_h = f64::from(texture.height().max(0));
    let (draw_w, draw_h) = if intrinsic_w > 0.0 && intrinsic_h > 0.0 {
        let scale = (width / intrinsic_w).min(height / intrinsic_h);
        (intrinsic_w * scale, intrinsic_h * scale)
    } else {
        (width, height)
    };
    let x = ((width - draw_w) / 2.0) as f32;
    let y = ((height - draw_h) / 2.0) as f32;
    snapshot.append_texture(
        texture,
        &graphene::Rect::new(x, y, draw_w as f32, draw_h as f32),
    );
}

/// The smallest size of `texture` that leaves nothing of `width` by `height` empty.
fn covering(texture: &gdk::Texture, width: f64, height: f64) -> (f64, f64) {
    let own = (f64::from(texture.width()), f64::from(texture.height()));
    if own.0 <= 0.0 || own.1 <= 0.0 {
        return (width, height);
    }
    let scale = (width / own.0).max(height / own.1);
    (own.0 * scale, own.1 * scale)
}

fn folder_height_scale(texture: &gdk::Texture) -> f64 {
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (pixels, stride) = downloader.download_bytes();
    let width = texture.width() as usize;
    let visible = |row: usize| (0..width).any(|column| pixels[row * stride + column * 4 + 3] > 0);
    let height = texture.height() as usize;
    let Some(first) = (0..height).find(|row| visible(*row)) else {
        return 1.0;
    };
    let last = (first..height).rfind(|row| visible(*row)).unwrap_or(first);
    // Lucide's folder ink spans y=2..21, including its stroke, in a 24-unit viewBox.
    (19.0 / 24.0 * height as f64 / (last - first + 1) as f64).min(1.0)
}

thread_local! {
    static FOLDER_HEIGHT_SCALES: RefCell<std::collections::HashMap<usize, (glib::WeakRef<gdk::Texture>, f64)>> =
        RefCell::new(std::collections::HashMap::new());
}

fn cached_folder_height_scale(texture: &gdk::Texture) -> f64 {
    let key = texture.as_ptr() as usize;
    FOLDER_HEIGHT_SCALES.with_borrow_mut(|scales| {
        if let Some((owner, scale)) = scales.get(&key)
            && owner.upgrade().as_ref() == Some(texture)
        {
            return *scale;
        }
        if scales.len() >= 512 {
            scales.retain(|_, (owner, _)| owner.upgrade().is_some());
        }
        let scale = folder_height_scale(texture);
        scales.insert(key, (texture.downgrade(), scale));
        scale
    })
}

fn same_texture(left: Option<&gdk::Texture>, right: Option<&gdk::Texture>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => std::ptr::eq(left.as_ptr(), right.as_ptr()),
        _ => false,
    }
}

glib::wrapper! {
    pub struct ThumbnailSlot(ObjectSubclass<imp::ThumbnailSlot>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ThumbnailSlot {
    pub(crate) fn new(slot: i32) -> Self {
        let widget: Self = glib::Object::new();
        widget.connect_map(|slot| {
            crate::ui::file_providers::remap(slot);
            // Mapping can precede allocation and leave visible requests deferred.
            slot.add_tick_callback(|_, _| {
                super::viewport::schedule_refresh();
                glib::ControlFlow::Break
            });
        });
        widget.connect_unmap(crate::ui::file_providers::unmap);
        widget.connect_scale_factor_notify(super::refresh_slot_icon);
        widget.set_overflow(gtk::Overflow::Hidden);
        widget.add_css_class("file-thumbnail");
        widget.imp().fallback_scale.set(1.0);
        widget.imp().base_opacity.set(1.0);
        widget.set_slot(slot);
        crate::ui::preferences::PreferenceManager::shared().bind_preference(
            &widget,
            |manager| {
                (
                    manager.show_thumbnails(),
                    manager.stl_thumbnails(),
                    manager.network_thumbnails(),
                )
            },
            |widget, _| {
                let slot = widget
                    .downcast_ref::<ThumbnailSlot>()
                    .expect("thumbnail slot");
                super::refresh_slot_thumbnail(slot);
            },
        );
        widget
    }

    pub(crate) fn fill_with_thumbnail(&self) {
        self.imp().fills.set(true);
    }

    pub(super) fn thumbnail_source(&self) -> Option<super::ThumbnailSource> {
        self.imp().thumbnail_source.borrow().clone()
    }

    pub(super) fn set_thumbnail_source(&self, source: Option<super::ThumbnailSource>) {
        self.imp().thumbnail_source.replace(source);
    }

    pub(crate) fn decoration_description(&self) -> Option<String> {
        self.imp().decoration_description.borrow().clone()
    }

    pub(crate) fn provider_path(&self) -> Option<String> {
        self.imp().provider_path.borrow().clone()
    }
    pub(crate) fn set_provider_path(&self, path: Option<String>) {
        self.imp().provider_path.replace(path);
    }
    pub(crate) fn begin_provider_retry(&self) -> bool {
        !self.imp().provider_retry.replace(true)
    }
    pub(crate) fn finish_provider_retry(&self) {
        self.imp().provider_retry.set(false);
    }

    pub(crate) fn set_decoration(&self, texture: Option<&gdk::Texture>, description: Option<&str>) {
        if self.imp().decoration_description.borrow().as_deref() != description {
            self.imp()
                .decoration_description
                .replace(description.map(str::to_owned));
            crate::ui::accessibility::set_description(self, description);
        }
        if same_texture(self.imp().decoration.borrow().as_ref(), texture) {
            return;
        }
        self.imp().decoration.replace(texture.cloned());
        self.queue_draw();
    }

    pub(crate) fn set_slot(&self, size: i32) {
        let size = size.max(1);
        if self.imp().slot.get() == size {
            return;
        }
        self.imp().slot.set(size);
        super::refresh_slot_icon(self);
        self.queue_resize();
    }

    pub(crate) fn icon_context(&self) -> crate::assets::IconContext {
        self.imp().icon_context.get()
    }

    pub(crate) fn set_icon_context(&self, context: crate::assets::IconContext) {
        if self.imp().icon_context.replace(context) != context {
            super::refresh_slot_icon(self);
            self.queue_draw();
        }
    }

    pub(crate) fn icon_pixel_size(&self) -> i32 {
        let size = (self.imp().slot.get() - 2 * self.imp().content_inset.get()).max(1);
        crate::assets::pixel::file_icon_px(size)
    }

    pub(crate) fn fallback_icon(&self) -> Option<String> {
        self.imp().fallback_icon.borrow().clone()
    }

    pub(crate) fn set_content_inset(&self, inset: i32) {
        let inset = inset.max(0);
        if self.imp().content_inset.replace(inset) != inset {
            super::refresh_slot_icon(self);
            self.queue_draw();
        }
    }

    pub(crate) fn limit_fallback_height_to_folder(&self) {
        self.imp().limit_fallback_height.set(true);
    }

    pub(crate) fn set_texture(&self, texture: &gdk::Texture) {
        if same_texture(self.imp().texture.borrow().as_ref(), Some(texture)) {
            return;
        }
        self.imp().texture.replace(Some(texture.clone()));
        self.update_state_opacity();
        self.queue_draw();
    }

    /// `pixels` marks a texture that came from the pixel theme's drawings.
    pub(crate) fn set_fallback(&self, icon: &str, texture: Option<&gdk::Texture>, pixels: bool) {
        self.imp().fallback_pixels.set(pixels);
        if self.imp().texture.borrow().is_none()
            && self.imp().fallback_icon.borrow().as_deref() == Some(icon)
            && same_texture(self.imp().fallback.borrow().as_ref(), texture)
        {
            return;
        }
        self.imp().texture.replace(None);
        let folder = [
            crate::assets::icons::FOLDER,
            crate::assets::icons::FOLDER_LOCK,
        ]
        .contains(&icon);
        let scale = if self.imp().limit_fallback_height.get() && !folder {
            texture.map_or(1.0, cached_folder_height_scale)
        } else {
            1.0
        };
        self.imp().fallback_scale.set(scale);
        self.imp().fallback_icon.replace(Some(icon.to_owned()));
        self.imp().fallback.replace(texture.cloned());
        self.update_state_opacity();
        self.queue_draw();
    }

    pub(crate) fn texture(&self) -> Option<gdk::Texture> {
        self.imp().texture.borrow().clone()
    }

    pub(crate) fn set_mark(&self, mark: crate::ui::browser::ClipboardMark) {
        if self.imp().mark.replace(mark) != mark {
            self.update_state_opacity();
            self.queue_draw();
        }
    }

    pub(crate) fn set_hidden(&self, hidden: bool) {
        if self.imp().hidden.replace(hidden) != hidden {
            self.update_state_opacity();
        }
    }

    pub(crate) fn set_base_opacity(&self, opacity: f64) {
        let opacity = opacity.clamp(0.0, 1.0);
        let current = self.imp().base_opacity.get();
        if (current - opacity).abs() > 1e-4 {
            self.imp().base_opacity.set(opacity);
            self.update_state_opacity();
        }
    }

    fn update_state_opacity(&self) {
        let opacity = if self.imp().hidden.get() {
            0.65
        } else if self.imp().mark.get() != crate::ui::browser::ClipboardMark::None
            || self.imp().texture.borrow().is_some()
        {
            1.0
        } else {
            self.imp().base_opacity.get()
        };
        self.set_opacity(opacity);
    }
}
