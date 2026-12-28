// SPDX-License-Identifier: MIT

//! Photos under a folder that show nearly the same picture, such as a burst or a
//! smaller copy. They are compared by their thumbnails.

use std::{
    io::Cursor,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use image_hasher::{HashAlg, Hasher, HasherConfig, ImageHash};

use super::duplicates::{self, Copy, Progress};
use crate::{
    adapters::thumbnail_cache,
    sandbox::{Cancellation, ParseOperation, browser, raw_metadata},
};

pub const MAX_GROUPS: usize = 500;
/// Beyond this many, comparing them all takes too long.
pub const MAX_PHOTOS: usize = 20_000;
const HASH_EDGE: u32 = 16;
/// Of the 256 bits of a hash, how many may differ.
const MAX_DISTANCE: u32 = 30;
/// A picture with less contrast than this looks like every other plain one.
const LEAST_CONTRAST: f64 = 4.0;
const THREADS: usize = 4;
const MAX_EDGE: u32 = 512;

#[derive(Debug, Default)]
pub struct Report {
    /// Largest groups first; the photos in one are the oldest first.
    pub groups: Vec<Vec<Copy>>,
    pub truncated: bool,
    pub unreadable: usize,
}

/// A small PNG of a photo.
type Thumbnail<'a> = &'a (dyn Fn(&Copy) -> Option<Vec<u8>> + Sync);

/// `None` when `cancel` is set.
pub fn scan(
    root: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(Progress),
) -> Option<Report> {
    let cancellation = Cancellation::from(cancel.clone());
    scan_with(
        root,
        cancel,
        &|photo| render(photo, &cancellation),
        progress,
    )
}

fn render(photo: &Copy, cancellation: &Cancellation) -> Option<Vec<u8>> {
    let modified = photo.modified_seconds();
    if let Some(cached) = thumbnail_cache::lookup(&photo.path, modified) {
        return Some(cached);
    }
    let operation = if raw_metadata::is_raw(&photo.path) {
        ParseOperation::ThumbnailRaw
    } else {
        ParseOperation::ThumbnailImage
    };
    let png = browser::thumbnail(&photo.path, operation, cancellation)
        .ok()?
        .png;
    thumbnail_cache::store(&photo.path, modified, &png);
    Some(png)
}

fn scan_with(
    root: &Path,
    cancel: &AtomicBool,
    thumbnail: Thumbnail<'_>,
    progress: &mut dyn FnMut(Progress),
) -> Option<Report> {
    let mut report = Report::default();
    let mut photos = duplicates::list(root, cancel, &mut report.unreadable, progress)?;
    photos.retain(|photo| is_photo(&photo.path));
    photos.sort_by(|left, right| {
        let key = |photo: &Copy| (photo.modified_seconds(), photo.path.clone());
        key(left).cmp(&key(right))
    });
    report.truncated = photos.len() > MAX_PHOTOS;
    photos.truncate(MAX_PHOTOS);
    let hashes = hash_all(&photos, cancel, thumbnail, progress)?;
    let mut hashed = Vec::new();
    for (photo, looks) in photos.into_iter().zip(hashes) {
        match looks {
            Looks::Like(hash) => hashed.push((photo, hash)),
            Looks::Plain => {}
            Looks::Unreadable => report.unreadable += 1,
        }
    }
    report.groups = group(hashed, cancel)?;
    report.truncated |= report.groups.len() > MAX_GROUPS;
    report.groups.truncate(MAX_GROUPS);
    Some(report)
}

fn is_photo(path: &Path) -> bool {
    raw_metadata::is_raw(path)
        || path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                let extension = extension.to_ascii_lowercase();
                [
                    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "heic", "heif",
                    "avif", "jxl",
                ]
                .contains(&extension.as_str())
            })
}

enum Looks {
    Like(ImageHash),
    Plain,
    Unreadable,
}

/// The result has one entry for each photo, in the same order.
fn hash_all(
    photos: &[Copy],
    cancel: &AtomicBool,
    thumbnail: Thumbnail<'_>,
    progress: &mut dyn FnMut(Progress),
) -> Option<Vec<Looks>> {
    let hasher = HasherConfig::new()
        .hash_size(HASH_EDGE, HASH_EDGE)
        .hash_alg(HashAlg::Gradient)
        .to_hasher();
    let next = AtomicUsize::new(0);
    let hashes = Mutex::new(Vec::with_capacity(photos.len()));
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            let (next, hashes, hasher, sender) = (&next, &hashes, &hasher, sender.clone());
            scope.spawn(move || {
                while !cancel.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(photo) = photos.get(index) else {
                        break;
                    };
                    let looks = thumbnail(photo)
                        .and_then(|png| decode(&png))
                        .map_or(Looks::Unreadable, |picture| looks_of(&picture, hasher));
                    if let Ok(mut hashes) = hashes.lock() {
                        hashes.push((index, looks));
                    }
                    let _ = sender.send(());
                }
            });
        }
        drop(sender);
        for (done, ()) in receiver.iter().enumerate() {
            progress(Progress::Comparing {
                done: done + 1,
                total: photos.len(),
            });
        }
    });
    let mut hashes = hashes.into_inner().ok()?;
    hashes.sort_by_key(|(index, _)| *index);
    (hashes.len() == photos.len()).then(|| hashes.into_iter().map(|(_, looks)| looks).collect())
}

/// A thumbnail can come from another program's cache, so its size is limited.
fn decode(png: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    reader.limits(limits);
    reader.decode().ok()
}

fn looks_of(picture: &DynamicImage, hasher: &Hasher) -> Looks {
    let grey = picture.to_luma8();
    let count = f64::from(grey.width() * grey.height()).max(1.0);
    let mean = grey.iter().map(|value| f64::from(*value)).sum::<f64>() / count;
    let spread = grey
        .iter()
        .map(|value| (f64::from(*value) - mean).powi(2))
        .sum::<f64>();
    if (spread / count).sqrt() < LEAST_CONTRAST {
        return Looks::Plain;
    }
    Looks::Like(hasher.hash_image(&grey))
}

/// Each photo joins the first group whose oldest photo it resembles, so a group can't
/// drift from one picture to a different one.
fn group(photos: Vec<(Copy, ImageHash)>, cancel: &AtomicBool) -> Option<Vec<Vec<Copy>>> {
    let mut groups: Vec<(ImageHash, Vec<Copy>)> = Vec::new();
    for (photo, hash) in photos {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        match groups
            .iter_mut()
            .find(|(first, _)| first.dist(&hash) <= MAX_DISTANCE)
        {
            Some((_, alike)) => alike.push(photo),
            None => groups.push((hash, vec![photo])),
        }
    }
    let mut groups: Vec<_> = groups
        .into_iter()
        .map(|(_, alike)| alike)
        .filter(|alike| alike.len() > 1)
        .collect();
    groups.sort_by_key(|alike| std::cmp::Reverse(alike.len()));
    Some(groups)
}

#[cfg(test)]
mod tests;
