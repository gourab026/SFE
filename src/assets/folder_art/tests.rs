// SPDX-License-Identifier: MIT

use super::{color::Rgb, *};
use crate::model::{FolderFinish, FolderShape, FolderTexture};

fn look(value: &str) -> FolderLook {
    FolderLook::parse(value).expect(value)
}

fn pixels(look: &FolderLook, symbol: Option<&FolderSymbol>) -> Vec<u8> {
    use gtk::gdk::prelude::*;
    let texture = FolderArt {
        look,
        symbol,
        theme_color: "#336699",
        logical_px: 96,
        scale_factor: 1,
    }
    .texture(|_| None)
    .expect("folder art");
    let stride = texture.width() as usize * 4;
    let mut data = vec![0; stride * texture.height() as usize];
    texture.download(&mut data, stride);
    data
}

#[test]
fn every_shape_texture_and_finish_draws_differently() {
    crate::test_support::gtk_test(
        "assets::folder_art::tests::every_shape_texture_and_finish_draws_differently",
        || {
            let mut looks = Vec::new();
            for &shape in FolderShape::ALL {
                looks.push(FolderLook {
                    shape,
                    ..look("blue")
                });
            }
            for &texture in FolderTexture::ALL.iter().skip(1) {
                looks.push(FolderLook {
                    texture,
                    ..look("blue")
                });
            }
            for &finish in FolderFinish::ALL.iter().skip(1) {
                looks.push(FolderLook {
                    finish,
                    ..look("blue")
                });
            }
            for blend in ["down", "across", "diagonal", "radial"] {
                looks.push(look(&format!("blue;end=#ff0000;direction={blend}")));
            }
            let drawn: Vec<_> = looks.iter().map(|look| pixels(look, None)).collect();
            for (index, pixels) in drawn.iter().enumerate() {
                assert!(
                    pixels.iter().any(|&byte| byte != 0),
                    "{:?} is blank",
                    looks[index]
                );
                assert!(
                    !drawn[..index].contains(pixels),
                    "{:?} looks like another",
                    looks[index]
                );
            }
        },
    );
}

#[test]
fn symbols_letters_and_placement_show_and_the_theme_color_is_followed() {
    crate::test_support::gtk_test(
        "assets::folder_art::tests::symbols_letters_and_placement_show_and_the_theme_color_is_followed",
        || {
            let solid = look("theme;shape=solid");
            let bare = pixels(&solid, None);
            let mut seen = vec![bare];
            for value in [
                "strata-star",
                "strata-star;size=150",
                "strata-star;x=10;y=-5",
                "strata-star;angle=45",
                "strata-star;ink=#ff0000",
                "emoji:🚀",
                "text:AB",
            ] {
                let symbol = FolderSymbol::parse(value).expect(value);
                let drawn = pixels(&solid, Some(&symbol));
                assert!(!seen.contains(&drawn), "{value} changes nothing");
                seen.push(drawn);
            }
            assert_ne!(pixels(&solid, None), pixels(&look("red;shape=solid"), None));
        },
    );
}

#[test]
fn a_picture_covers_the_front_or_replaces_the_folder() {
    crate::test_support::gtk_test(
        "assets::folder_art::tests::a_picture_covers_the_front_or_replaces_the_folder",
        || {
            use gtk::gdk::prelude::*;
            let picture = || {
                let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 32, 16)
                    .expect("picture surface");
                let context = cairo::Context::new(&surface).expect("picture context");
                context.set_source_rgb(0.0, 1.0, 0.0);
                context.paint().expect("picture color");
                drop(context);
                surface
            };
            let id = "0a".repeat(16);
            let green_at = |symbol: &str, x: usize, y: usize| {
                let symbol = FolderSymbol::parse(symbol).expect("picture symbol");
                let look = look("red;shape=solid");
                let art = FolderArt {
                    look: &look,
                    symbol: Some(&symbol),
                    theme_color: "#336699",
                    logical_px: 96,
                    scale_factor: 1,
                };
                // Drawing without the picture first must not keep the stand-in.
                art.texture(|_| None).expect("stand-in");
                let ready = art.texture(|_| Some(picture())).expect("with picture");
                let mut data = vec![0; 96 * 96 * 4];
                ready.download(&mut data, 96 * 4);
                let at = (y * 96 + x) * 4;
                u32::from_ne_bytes(data[at..at + 4].try_into().expect("pixel")) == 0xff00_ff00
            };
            let cover = format!("picture:{id}");
            assert!(green_at(&cover, 48, 60), "the front shows the picture");
            assert!(!green_at(&cover, 20, 22), "the tab keeps its color");
            assert!(!green_at(&cover, 2, 2), "outside the folder stays clear");
            let whole = format!("picture:{id};whole");
            assert!(green_at(&whole, 48, 48));
            assert!(!green_at(&whole, 48, 10), "a wide picture keeps its shape");
        },
    );
}

#[test]
fn colors_convert_between_hex_and_hue() {
    for hex in ["#ff0000", "#34d399", "#8b8d98", "#000000", "#ffffff"] {
        let color = Rgb::parse(hex);
        let (hue, saturation, lightness) = color.to_hsl();
        assert_eq!(Rgb::from_hsl(hue, saturation, lightness).hex(), hex);
    }
    assert_eq!(Rgb::parse("#f80").hex(), "#ff8800");
    assert_eq!(Rgb::parse("#ff880080").hex(), "#ff8800");
}
