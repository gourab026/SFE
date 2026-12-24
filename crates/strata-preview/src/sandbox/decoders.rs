// SPDX-License-Identifier: MIT

//! Decoder capabilities of the FFmpeg the media sandbox runs.

use std::{
    process::{Command, Stdio},
    sync::OnceLock,
};

#[cfg(test)]
mod tests;

pub(crate) const LISTING_ARGUMENTS: [&str; 2] = ["-hide_banner", "-decoders"];

/// Listed by every build that includes them, whether or not the device exists.
const HARDWARE_WRAPPERS: [&str; 6] = [
    "_amf",
    "_cuvid",
    "_mediacodec",
    "_qsv",
    "_rkmpp",
    "_v4l2m2m",
];

/// Animated WebP decoding arrived in FFmpeg 9.0. Asked once per process; the
/// listing comes from a trusted runtime binary given no input.
pub fn decodes_animated_webp() -> bool {
    static DECODES: OnceLock<bool> = OnceLock::new();
    *DECODES.get_or_init(|| listing().is_some_and(|listing| lists_decoder(&listing, "webp_anim")))
}

/// Not cached, so a check repeated after replacing FFmpeg sees the new build.
/// `None` when FFmpeg cannot be asked.
pub fn decodes_hevc() -> Option<bool> {
    decodes_codec(&listing()?, "hevc")
}

fn listing() -> Option<String> {
    let output = Command::new(super::sandbox_tool("ffmpeg")?)
        .args(LISTING_ARGUMENTS)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Whether a decoder listing has a decoder for `codec` that needs no special
/// hardware. `None` when the listing holds no decoders at all.
pub(crate) fn decodes_codec(listing: &str, codec: &str) -> Option<bool> {
    let suffix = format!("(codec {codec})");
    let mut decoders = listing
        .lines()
        .skip_while(|line| !line.trim_start().starts_with("---"))
        .skip(1)
        .filter_map(|line| Some((line.split_whitespace().nth(1)?, line.trim_end())))
        .peekable();
    decoders.peek()?;
    Some(decoders.any(|(name, line)| {
        !HARDWARE_WRAPPERS
            .iter()
            .any(|wrapper| name.ends_with(wrapper))
            && (name == codec || line.ends_with(&suffix))
    }))
}

fn lists_decoder(listing: &str, name: &str) -> bool {
    listing
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(name))
}
