// SPDX-License-Identifier: MIT

//! Pictures used as folder icons. SFE keeps a small PNG copy of each, made by the same
//! sandboxed decoders as thumbnails, so the original can move or be deleted.

use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use gtk::{gio, glib};
use sha2::{Digest, Sha256};

use super::kind::{render_thumbnail, thumbnail_kind};
use crate::{sandbox::Cancellation, storage, ui::preferences::PreferenceManager};

const FILE_LIMIT: u64 = 4 * 1024 * 1024;
const MAX_EDGE: u32 = 1024;
/// Decoded pictures are only needed until the folders showing them are drawn.
const DECODED_LIMIT: usize = 48;
/// Another SFE window may have just added a picture it has not saved a use for yet.
const UNUSED_GRACE: Duration = Duration::from_secs(24 * 60 * 60);
const COVER_NAMES: [&str; 6] = ["cover", "folder", "poster", "front", "album", "artwork"];
const COVER_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
const COVER_SEARCH_LIMIT: usize = 2_000;

thread_local! {
    static DECODED: RefCell<VecDeque<(String, Picture)>> = const { RefCell::new(VecDeque::new()) };
    static REFRESH_SCHEDULED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone)]
enum Picture {
    Loading,
    Missing,
    Ready(cairo::ImageSurface),
}

fn directory() -> PathBuf {
    glib::user_data_dir()
        .join(strata_core::product::DIR_NAME)
        .join("folder-pictures")
}

fn file(root: &Path, id: &str) -> PathBuf {
    root.join(format!("{id}.png"))
}

/// Decodes `source` in the sandbox and keeps the result, returning its id. Blocks.
fn import(root: &Path, source: &Path) -> Result<String, String> {
    let kind = thumbnail_kind(source).ok_or("not a supported picture")?;
    let png = render_thumbnail(source, kind, &Cancellation::default())?.png;
    if decode(&png).is_none() {
        return Err("the decoded picture is unusable".into());
    }
    keep(root, &png).map_err(|error| error.to_string())
}

fn keep(root: &Path, png: &[u8]) -> io::Result<String> {
    let mut id = hex::encode(Sha256::digest(png));
    id.truncate(32);
    fs::create_dir_all(root)?;
    storage::atomic_write(&file(root, &id), png)?;
    Ok(id)
}

/// A picture the folder itself offers as its cover. Blocks.
fn find_cover(folder: &Path) -> Option<PathBuf> {
    let mut best: Option<(usize, PathBuf)> = None;
    for entry in fs::read_dir(folder)
        .ok()?
        .take(COVER_SEARCH_LIMIT)
        .flatten()
    {
        let path = entry.path();
        let Some(rank) = cover_rank(&path) else {
            continue;
        };
        if best.as_ref().is_none_or(|(found, _)| rank < *found) && path.is_file() {
            best = Some((rank, path));
        }
    }
    best.map(|(_, path)| path)
}

fn cover_rank(path: &Path) -> Option<usize> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !COVER_EXTENSIONS.contains(&extension.as_str()) {
        return None;
    }
    let stem = path.file_stem()?.to_str()?.to_ascii_lowercase();
    COVER_NAMES.iter().position(|name| *name == stem)
}

/// Deletes kept pictures nothing uses any more.
fn prune(root: &Path, used: &HashSet<String>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let unused = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|id| !used.contains(id));
        let settled = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|modified| {
                SystemTime::now()
                    .duration_since(modified)
                    .is_ok_and(|age| age > UNUSED_GRACE)
            });
        if unused && settled && path.extension().is_some_and(|extension| extension == "png") {
            let _ = fs::remove_file(path);
        }
    }
}

/// Copies a picture the user chose and calls `done` with its id.
pub(in crate::ui) fn add(source: PathBuf, done: impl FnOnce(Result<String, String>) + 'static) {
    let used = PreferenceManager::shared().pictures_in_use();
    glib::spawn_future_local(async move {
        let added = gio::spawn_blocking(move || {
            let root = directory();
            prune(&root, &used);
            import(&root, &source)
        })
        .await
        .unwrap_or_else(|_| Err("the picture worker stopped".into()));
        done(added);
    });
}

/// Finds and keeps the cover picture of each folder that has one.
pub(in crate::ui) fn add_covers(
    folders: Vec<PathBuf>,
    done: impl FnOnce(Vec<(PathBuf, String)>) + 'static,
) {
    glib::spawn_future_local(async move {
        let added = gio::spawn_blocking(move || {
            let root = directory();
            folders
                .into_iter()
                .filter_map(|folder| {
                    let id = import(&root, &find_cover(&folder)?).ok()?;
                    Some((folder, id))
                })
                .collect()
        })
        .await
        .unwrap_or_default();
        done(added);
    });
}

/// Premultiplied native-endian ARGB rows, as Cairo keeps them.
struct Pixels {
    width: i32,
    height: i32,
    data: Vec<u8>,
}

impl Pixels {
    fn into_surface(self) -> Option<cairo::ImageSurface> {
        cairo::ImageSurface::create_for_data(
            self.data,
            cairo::Format::ARgb32,
            self.width,
            self.height,
            self.width * 4,
        )
        .ok()
    }
}

fn decode(png: &[u8]) -> Option<Pixels> {
    let mut reader = image::ImageReader::with_format(io::Cursor::new(png), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    reader.limits(limits);
    let picture = reader.decode().ok()?.into_rgba8();
    let (width, height) = (
        picture.width().try_into().ok()?,
        picture.height().try_into().ok()?,
    );
    let mut data = picture.into_raw();
    for pixel in data.as_chunks_mut::<4>().0 {
        let [red, green, blue, alpha] = *pixel;
        let premultiplied = |part: u8| ((u32::from(part) * u32::from(alpha) + 127) / 255) as u8;
        let argb = u32::from_be_bytes([
            alpha,
            premultiplied(red),
            premultiplied(green),
            premultiplied(blue),
        ]);
        *pixel = argb.to_ne_bytes();
    }
    Some(Pixels {
        width,
        height,
        data,
    })
}

/// The decoded picture, or `None` while it loads or when it is gone. Icons showing it are
/// redrawn once it arrives.
pub(super) fn decoded(id: &str) -> Option<cairo::ImageSurface> {
    let known = DECODED.with_borrow(|pictures| {
        pictures
            .iter()
            .find(|(known, _)| known == id)
            .map(|(_, picture)| picture.clone())
    });
    match known {
        Some(Picture::Ready(surface)) => Some(surface),
        Some(Picture::Loading | Picture::Missing) => None,
        None => {
            remember(id, Picture::Loading);
            load(id.to_owned());
            None
        }
    }
}

fn remember(id: &str, picture: Picture) {
    DECODED.with_borrow_mut(|pictures| {
        pictures.retain(|(known, _)| known != id);
        pictures.push_back((id.to_owned(), picture));
        // A picture still loading has a listing waiting for it.
        while pictures.len() > DECODED_LIMIT {
            let Some(index) = pictures
                .iter()
                .position(|(_, picture)| !matches!(picture, Picture::Loading))
            else {
                break;
            };
            pictures.remove(index);
        }
    });
}

fn load(id: String) {
    glib::spawn_future_local(async move {
        let path = file(&directory(), &id);
        let pixels =
            gio::spawn_blocking(move || decode(&storage::read_untrusted(&path, FILE_LIMIT).ok()?))
                .await
                .ok()
                .flatten();
        let surface = pixels.and_then(Pixels::into_surface);
        remember(&id, surface.map_or(Picture::Missing, Picture::Ready));
        schedule_refresh();
    });
}

fn schedule_refresh() {
    if REFRESH_SCHEDULED.replace(true) {
        return;
    }
    glib::idle_add_local_once(|| {
        REFRESH_SCHEDULED.set(false);
        super::refresh_all_customized_icons();
    });
}

#[cfg(test)]
mod tests;
