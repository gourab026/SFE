// SPDX-License-Identifier: MIT

//! Turns a PNG and keeps what it says about itself: colours, resolution, text and EXIF.

use std::{fs, io::Cursor, path::Path};

use image::{
    DynamicImage, ImageDecoder, ImageEncoder,
    codecs::png::{CompressionType, FilterType, PngDecoder, PngEncoder},
    metadata::Orientation,
};

use crate::services::{
    image_conversion::MAX_PIXELS,
    image_rotation::{Turn, upright},
};

use super::image_conversion::limits;

const SIGNATURE: usize = 8;
const DAMAGED: &str = "The picture is damaged or uses unsupported picture data";
const TOO_LARGE: &str = "The picture is too large to rotate";

/// Chunks that stay true once the picture is turned and stored in another pixel format.
const KEPT: [&[u8; 4]; 11] = [
    b"cICP", b"mDCV", b"cLLI", b"iCCP", b"sRGB", b"gAMA", b"cHRM", b"pHYs", b"tEXt", b"zTXt",
    b"iTXt",
];

pub(super) fn run(input: &Path, turn: Turn) -> Result<Vec<u8>, String> {
    let source = fs::read(input).map_err(|error| error.to_string())?;
    let decoder = PngDecoder::with_limits(Cursor::new(&source), limits()).map_err(refused)?;
    if decoder.is_apng().map_err(refused)? {
        return Err("Animated pictures can't be rotated".to_owned());
    }
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(TOO_LARGE.to_owned());
    }
    let picture = turned(decoder, turn)?;
    let mut bytes = Vec::new();
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Default, FilterType::Adaptive)
        .write_image(
            picture.as_bytes(),
            picture.width(),
            picture.height(),
            picture.color().into(),
        )
        .map_err(refused)?;
    let rotated = with_kept_chunks(&bytes, &source).ok_or(DAMAGED)?;
    if rotated.len() as u64 > crate::sandbox::MAX_OUTPUT_BYTES {
        return Err(TOO_LARGE.to_owned());
    }
    Ok(rotated)
}

fn turned(mut decoder: PngDecoder<Cursor<&Vec<u8>>>, turn: Turn) -> Result<DynamicImage, String> {
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(refused)?;
    picture.apply_orientation(orientation);
    Ok(match turn {
        Turn::Left => picture.rotate270(),
        Turn::Right => picture.rotate90(),
    })
}

fn refused(error: image::ImageError) -> String {
    match error {
        image::ImageError::Limits(_) => TOO_LARGE,
        _ => DAMAGED,
    }
    .to_owned()
}

struct Chunk<'a> {
    kind: &'a [u8],
    data: &'a [u8],
    whole: &'a [u8],
}

fn chunks(png: &[u8]) -> impl Iterator<Item = Chunk<'_>> {
    let mut rest = png.get(SIGNATURE..).unwrap_or_default();
    std::iter::from_fn(move || {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?);
        let end = usize::try_from(len).ok()?.checked_add(12)?;
        let whole = rest.get(..end)?;
        rest = &rest[end..];
        Some(Chunk {
            kind: &whole[4..8],
            data: &whole[8..end - 4],
            whole,
        })
    })
}

fn chunk(kind: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let mut chunk = u32::try_from(data.len()).ok()?.to_be_bytes().to_vec();
    chunk.extend(kind);
    chunk.extend(data);
    let mut crc = flate2::Crc::new();
    crc.update(&chunk[4..]);
    chunk.extend(crc.sum().to_be_bytes());
    Some(chunk)
}

/// The encoded picture with the kept chunks of `source` right behind its header.
fn with_kept_chunks(encoded: &[u8], source: &[u8]) -> Option<Vec<u8>> {
    let mut rotated = encoded.get(..SIGNATURE)?.to_vec();
    let mut encoded = chunks(encoded);
    rotated.extend(encoded.next()?.whole);
    for kept in chunks(source) {
        match kept.kind {
            // Pixels per unit, across and then down.
            b"pHYs" if kept.data.len() == 9 => {
                let (across, down) = (&kept.data[..4], &kept.data[4..8]);
                let swapped = [down, across, &kept.data[8..]].concat();
                rotated.extend(chunk(b"pHYs", &swapped)?);
            }
            b"eXIf" => rotated.extend(chunk(b"eXIf", &upright(kept.data))?),
            kind if KEPT.iter().any(|known| known.as_slice() == kind) => {
                rotated.extend(kept.whole);
            }
            _ => {}
        }
    }
    for picture in
        encoded.filter(|chunk| matches!(chunk.kind, b"IDAT" | b"IEND" | b"PLTE" | b"tRNS"))
    {
        rotated.extend(picture.whole);
    }
    Some(rotated)
}

#[cfg(test)]
mod tests;
