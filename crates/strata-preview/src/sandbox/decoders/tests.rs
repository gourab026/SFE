// SPDX-License-Identifier: MIT

use super::*;

const LISTING: &str = "Decoders:
 V..... = Video
 ------
 V....D 012v                 Uncompressed 4:2:2 10-bit
 VF...D webp                 WebP image
 V....D vp8                  On2 VP8 (webp_anim fallback)
";

#[test]
fn decoder_listings_match_whole_decoder_names_only() {
    let with_animation = format!("{LISTING} V.S..D webp_anim            Animated WebP image\n");
    let cases = [
        ("FFmpeg 9 listing", with_animation.as_str(), true),
        ("still WebP only, name in a description", LISTING, false),
        ("empty output", "", false),
    ];
    for (name, listing, expected) in cases {
        assert_eq!(lists_decoder(listing, "webp_anim"), expected, "{name}");
    }
}

#[test]
fn a_codec_needs_a_decoder_that_works_without_special_hardware() {
    let wrappers =
        " V....D hevc_qsv             HEVC video (Intel Quick Sync Video acceleration) (codec hevc)
 V..... hevc_v4l2m2m         V4L2 mem2mem HEVC decoder wrapper (codec hevc)
 V..... hevc_cuvid           Nvidia CUVID HEVC decoder (codec hevc)
";
    let with_wrappers = format!("{LISTING}{wrappers}");
    let with_native = format!(
        "{with_wrappers} VFS..D hevc                 HEVC (High Efficiency Video Coding)\n"
    );
    let with_library = format!(
        "{LISTING} V..... libdav1d             dav1d AV1 decoder by VideoLAN (codec av1)\n"
    );
    for (name, listing, codec, expected) in [
        ("no decoder", LISTING, "hevc", Some(false)),
        ("hardware only", &with_wrappers, "hevc", Some(false)),
        ("native", &with_native, "hevc", Some(true)),
        (
            "library under its own name",
            &with_library,
            "av1",
            Some(true),
        ),
        ("no listing", "", "hevc", None),
    ] {
        assert_eq!(decodes_codec(listing, codec), expected, "{name}");
    }
}
