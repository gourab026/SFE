// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn resizing_refreshes_fallbacks_without_discarding_decoded_thumbnails() {
    crate::test_support::gtk_test(
        "ui::thumbnail::slot::tests::resizing_refreshes_fallbacks_without_discarding_decoded_thumbnails",
        || {
            let slot = ThumbnailSlot::new(64);
            slot.set_icon_context(crate::assets::IconContext::Grid);
            crate::ui::thumbnail::show_fallback_icon(&slot, crate::assets::icons::FOLDER, 64);
            let small = slot
                .imp()
                .fallback
                .borrow()
                .clone()
                .expect("small fallback");
            slot.set_slot(128);
            let large = slot
                .imp()
                .fallback
                .borrow()
                .clone()
                .expect("large fallback");
            assert_ne!(small, large, "resizing must rerender fallback artwork");
            slot.set_slot(64);
            assert_eq!(slot.imp().fallback.borrow().as_ref(), Some(&small));
            slot.set_texture(&large);
            slot.set_slot(128);
            assert_eq!(slot.texture(), Some(large));
        },
    );
}

#[test]
fn a_covering_picture_keeps_its_shape_and_leaves_nothing_empty() {
    let texture = |width: i32, height: i32| -> gdk::Texture {
        let stride = width as usize * 4;
        let pixels = glib::Bytes::from_owned(vec![0; stride * height as usize]);
        gdk::MemoryTexture::new(width, height, gdk::MemoryFormat::R8g8b8a8, &pixels, stride)
            .upcast()
    };
    for (own, drawn) in [
        ((40, 20), (200.0, 100.0)),
        ((20, 40), (100.0, 200.0)),
        ((10, 10), (100.0, 100.0)),
    ] {
        assert_eq!(covering(&texture(own.0, own.1), 100.0, 100.0), drawn);
    }
}
