// SPDX-License-Identifier: MIT

use gtk::{gdk, gio, prelude::*};

use super::{
    Drawing, FileColors, GRID, PixelIcon, Placement, device_px, enclosed,
    entry::{self, Kind},
};
use crate::{
    assets::{icons, primary_icon, set_interface_icons},
    test_support::{gtk_test, texture_has_visible_pixels},
};

fn file_colors() -> FileColors {
    FileColors {
        background: "#000000".to_owned(),
        kinds: Kind::ALL.map(|kind| {
            let shade = 0x20 + 0x10 * kind as u8;
            (format!("#{shade:02x}ff00"), format!("#{shade:02x}0000"))
        }),
    }
}

fn alphas(texture: &gdk::Texture) -> Vec<u8> {
    let stride = texture.width() as usize * 4;
    let mut pixels = vec![0; stride * texture.height() as usize];
    texture.download(&mut pixels, stride);
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| (u32::from_ne_bytes(*pixel) >> 24) as u8)
        .collect()
}

#[test]
fn every_bundled_drawing_has_ink_and_no_soft_edge_at_any_size() {
    gtk_test(
        "assets::pixel::tests::every_bundled_drawing_has_ink_and_no_soft_edge_at_any_size",
        || {
            let drawings = gio::resources_enumerate_children(
                "/io/github/lgse/Strata/icons/pixelarticons",
                gio::ResourceLookupFlags::NONE,
            )
            .expect("bundled drawings");
            assert!(!drawings.is_empty());
            for file in &drawings {
                let name = file.replacen("strata-px-", "strata-", 1);
                let name = name.trim_end_matches(".svg");
                for device in [12, 24, 36, 48, 72] {
                    let drawn = Drawing::plain(name, "#eeeae2")
                        .and_then(|drawing| drawing.texture(device, false))
                        .expect("drawing");
                    assert_eq!(drawn.width(), device);
                    let alphas = alphas(&drawn);
                    assert!(alphas.contains(&255), "{name} is empty at {device}");
                    assert!(
                        alphas.iter().all(|alpha| matches!(alpha, 0 | 255)),
                        "{name} is soft at {device}"
                    );
                }
            }
        },
    );
}

#[test]
fn icons_use_the_largest_even_size_that_fits_each_screen_scale() {
    for (slot, scale, device) in [
        (24.0, 1.0, 24),
        (24.0, 1.25, 24),
        (24.0, 1.5, 36),
        (24.0, 1.75, 36),
        (24.0, 2.0, 48),
        (16.0, 1.0, 12),
        (16.0, 1.25, 12),
        (16.0, 1.5, 24),
        (16.0, 2.0, 24),
        (6.0, 1.0, 12),
        // Large file icons only use sizes at which each square is equally wide.
        (64.0, 1.0, 48),
        (72.0, 1.25, 72),
    ] {
        assert_eq!(device_px(slot, scale), device, "{slot} at {scale}");
    }
}

#[test]
fn icons_between_two_device_pixels_move_onto_one() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
        for step in 0..40 {
            let placement = Placement {
                center: (20.0 + f64::from(step) * 0.5, 33.0 + f64::from(step)),
                scale,
            };
            let side = f64::from(device_px(24.0, scale)) / scale;
            let (dx, dy) = placement.nudge(side);
            for (center, offset) in [(placement.center.0, dx), (placement.center.1, dy)] {
                let edge = (center - side / 2.0 + offset) * scale;
                assert!((edge - edge.round()).abs() < 1e-6, "{edge} at {scale}");
                assert!((offset * scale).abs() < 0.52, "moved {offset} at {scale}");
            }
        }
    }
}

#[test]
fn an_icon_without_a_pixel_drawing_keeps_its_lucide_shape() {
    gtk_test(
        "assets::pixel::tests::an_icon_without_a_pixel_drawing_keeps_its_lucide_shape",
        || {
            set_interface_icons(1.0, Some(file_colors()));
            let known = primary_icon(icons::SEARCH, 18).paintable().expect("icon");
            assert!(known.is::<PixelIcon>());
            let fallback = primary_icon("strata-rocket", 18)
                .paintable()
                .and_downcast::<gdk::Texture>()
                .expect("Lucide texture");
            assert!(texture_has_visible_pixels(&fallback));
        },
    );
}

#[test]
fn only_space_that_a_drawing_closes_off_is_filled() {
    let mut ring = [[false; GRID]; GRID];
    for step in 4..=10 {
        for (y, x) in [(4, step), (10, step), (step, 4), (step, 10)] {
            ring[y][x] = true;
        }
    }
    let filled = enclosed(&ring);
    assert!(filled[7][7]);
    assert!(!filled[4][4], "the outline keeps its own color");
    assert!(!filled[0][0]);

    ring[7][4] = false;
    assert!(!enclosed(&ring)[7][7], "an open drawing stays unfilled");
}

#[test]
fn every_file_type_icon_has_a_pixel_drawing_of_its_kind() {
    gtk_test(
        "assets::pixel::tests::every_file_type_icon_has_a_pixel_drawing_of_its_kind",
        || {
            for (icon, kind) in [
                (icons::FOLDER, Kind::Folder),
                (icons::DOCUMENTS, Kind::Document),
                (icons::PICTURES, Kind::Picture),
                (icons::VIDEOS, Kind::Video),
                (icons::MUSIC, Kind::Audio),
                (icons::FILE_ARCHIVE, Kind::Archive),
                (icons::FILE_CODE, Kind::Code),
                ("strata-ctp-markdown", Kind::Document),
                ("strata-ctp-java-jar", Kind::Archive),
                ("strata-ctp-bash", Kind::Code),
                ("strata-ctp-prisma", Kind::Code),
                ("strata-ctp-json", Kind::Code),
                ("strata-ctp-rust", Kind::Code),
            ] {
                let (drawing, found) = entry::drawing(icon).expect("file type");
                assert_eq!(found, kind, "{icon}");
                assert!(super::has_drawing(drawing), "{icon} is drawn as {drawing}");
            }
        },
    );
}

#[test]
fn a_color_the_user_gave_a_folder_replaces_the_themes_outline_and_fill() {
    let colors = file_colors();
    let own = colors.outline(Kind::Folder).to_owned();
    assert_eq!(colors.fill(Kind::Folder, &own), colors.kinds[0].1);
    assert_eq!(colors.fill(Kind::Folder, "#ff0000"), "#3d0000");
}
