// SPDX-License-Identifier: MIT

//! Colour tags in the interface: the palette, the dots on file rows, and a
//! cache of each shown item's colours. Colours are read in the background
//! through the mount lanes, so a slow drive leaves its rows without dots
//! instead of stalling the window.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gio, glib, prelude::*};

pub(crate) use crate::services::file_tags::{ColourSet, TagColour};
use crate::{
    adapters::mount_lanes::{self, Class},
    services::file_tags,
};

/// A cached answer older than this is read again when its row is shown.
const FRESH_FOR: Duration = Duration::from_secs(15);
const CACHE_LIMIT: usize = 8192;
const BATCH_LIMIT: usize = 512;
const FLUSH_DELAY: Duration = Duration::from_millis(30);
/// Changes to the list of coloured items are written after this quiet spell.
const SAVE_DELAY: Duration = Duration::from_millis(1500);

/// Soft shades for dark themes, deeper ones for light themes, in `TagColour::ALL` order.
const DARK: [&str; 7] = [
    "#f2777a", "#f99157", "#ffcc66", "#99cc99", "#6699cc", "#cc99cc", "#999999",
];
const LIGHT: [&str; 7] = [
    "#c82829", "#f5871f", "#c99e00", "#718c00", "#4271ae", "#8959a8", "#8e908c",
];

type ListListener = Rc<dyn Fn(ColourSet) -> bool>;

#[derive(Default)]
struct Hub {
    light: Cell<bool>,
    cache: RefCell<HashMap<PathBuf, (ColourSet, Instant)>>,
    /// Each dots widget and the item it shows, keyed by the widget's address.
    bound: RefCell<HashMap<usize, (glib::WeakRef<gtk::Box>, PathBuf)>>,
    pending: RefCell<Vec<PathBuf>>,
    in_flight: RefCell<HashSet<PathBuf>>,
    flush_scheduled: Cell<bool>,
    save_scheduled: Cell<bool>,
    /// Told which colours' lists changed; one returning `false` is dropped.
    listeners: RefCell<Vec<ListListener>>,
}

thread_local! {
    static HUB: Hub = Hub::default();
}

/// Theme colours for the stylesheet, as `@strata_tag_<id>`.
pub(crate) fn palette_css(light: bool) -> String {
    TagColour::ALL
        .into_iter()
        .zip(if light { LIGHT } else { DARK })
        .map(|(colour, hex)| format!("@define-color strata_tag_{} {hex};\n", colour.id()))
        .collect()
}

pub(crate) fn set_light_theme(light: bool) {
    HUB.with(|hub| hub.light.set(light));
}

/// The colour's shade in the current theme, for icons drawn outside CSS.
pub(crate) fn hex(colour: TagColour) -> &'static str {
    let light = HUB.with(|hub| hub.light.get());
    (if light { LIGHT } else { DARK })[colour as usize]
}

const NEW: &str = "has-new-file";

/// An empty strip for a row; `bind` fills it.
pub(crate) fn dots() -> gtk::Box {
    let dots = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dots.add_css_class("tag-dots");
    dots.set_valign(gtk::Align::Center);
    dots.set_visible(false);
    dots
}

/// Shows `path`'s colours in `dots`, reading them when the cache has no fresh answer.
pub(crate) fn bind(dots: &gtk::Box, path: Option<&Path>) {
    let key = dots.as_ptr() as usize;
    let Some(path) = path else {
        HUB.with(|hub| hub.bound.borrow_mut().remove(&key));
        mark_new(dots, false);
        show(dots, ColourSet::default());
        return;
    };
    mark_new(dots, crate::ui::new_files::is_new(path));
    let weak = glib::WeakRef::new();
    weak.set(Some(dots));
    let cached = HUB.with(|hub| {
        hub.bound
            .borrow_mut()
            .insert(key, (weak, path.to_path_buf()));
        hub.cache.borrow().get(path).copied()
    });
    show(dots, cached.map(|(colours, _)| colours).unwrap_or_default());
    if cached.is_none_or(|(_, at)| at.elapsed() >= FRESH_FOR) {
        request(path.to_path_buf());
    }
}

fn mark_new(dots: &gtk::Box, new: bool) {
    if new {
        dots.add_css_class(NEW);
    } else {
        dots.remove_css_class(NEW);
    }
}

/// The last colours read for `path`, if any.
pub(crate) fn cached(path: &Path) -> Option<ColourSet> {
    HUB.with(|hub| hub.cache.borrow().get(path).map(|(colours, _)| *colours))
}

fn show(dots: &gtk::Box, colours: ColourSet) {
    while let Some(child) = dots.first_child() {
        dots.remove(&child);
    }
    let new = dots.has_css_class(NEW);
    if new {
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("tag-dot");
        dot.add_css_class("new-file");
        dot.set_valign(gtk::Align::Center);
        dots.append(&dot);
    }
    for colour in colours.iter() {
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("tag-dot");
        dot.add_css_class(&format!("tag-{}", colour.id()));
        dot.set_valign(gtk::Align::Center);
        dots.append(&dot);
    }
    dots.set_visible(new || !colours.is_empty());
    let names: Vec<String> = new
        .then_some("New since your last visit")
        .into_iter()
        .chain(colours.iter().map(TagColour::name))
        .map(crate::i18n::tr)
        .collect();
    crate::ui::accessibility::set_label(dots, &names.join(", "));
}

fn request(path: PathBuf) {
    HUB.with(|hub| {
        if hub.in_flight.borrow().contains(&path) {
            return;
        }
        let mut pending = hub.pending.borrow_mut();
        if !pending.contains(&path) {
            pending.push(path);
        }
        if !hub.flush_scheduled.replace(true) {
            glib::timeout_add_local_once(FLUSH_DELAY, flush);
        }
    });
}

fn flush() {
    let batch: Vec<PathBuf> = HUB.with(|hub| {
        hub.flush_scheduled.set(false);
        let mut pending = hub.pending.borrow_mut();
        let take = pending.len().min(BATCH_LIMIT);
        let batch: Vec<PathBuf> = pending.drain(..take).collect();
        if !pending.is_empty() {
            hub.flush_scheduled.set(true);
            glib::timeout_add_local_once(FLUSH_DELAY, flush);
        }
        hub.in_flight.borrow_mut().extend(batch.iter().cloned());
        batch
    });
    for (folder, paths) in by_folder(batch) {
        glib::spawn_future_local(read_folder(folder, paths));
    }
}

fn by_folder(paths: Vec<PathBuf>) -> HashMap<PathBuf, Vec<PathBuf>> {
    let mut folders: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    for path in paths {
        let folder = path.parent().unwrap_or(Path::new("/")).to_path_buf();
        folders.entry(folder).or_default().push(path);
    }
    folders
}

async fn read_folder(folder: PathBuf, paths: Vec<PathBuf>) {
    let asked = paths.clone();
    let read = mount_lanes::run(&folder, Class::Background, move |_| {
        paths
            .into_iter()
            .map(|path| {
                let colours = file_tags::colours::read_colours(&path).ok();
                (path, colours)
            })
            .collect::<Vec<_>>()
    })
    .await;
    HUB.with(|hub| {
        let mut in_flight = hub.in_flight.borrow_mut();
        for path in &asked {
            in_flight.remove(path);
        }
    });
    for (path, colours) in read.unwrap_or_default() {
        if let Some(colours) = colours {
            remember(&path, colours);
        }
    }
}

/// Stores `colours` for `path` and redraws every row showing it.
fn remember(path: &Path, colours: ColourSet) {
    let (rows, before) = HUB.with(|hub| {
        let mut cache = hub.cache.borrow_mut();
        if cache.len() >= CACHE_LIMIT {
            cache.retain(|_, (_, at)| at.elapsed() < FRESH_FOR);
        }
        let before = cache
            .insert(path.to_path_buf(), (colours, Instant::now()))
            .map(|(colours, _)| colours)
            .unwrap_or_default();
        let mut bound = hub.bound.borrow_mut();
        bound.retain(|_, (weak, _)| weak.upgrade().is_some());
        let rows: Vec<gtk::Box> = bound
            .values()
            .filter(|(_, shown)| shown == path)
            .filter_map(|(weak, _)| weak.upgrade())
            .collect();
        (rows, before)
    });
    for row in rows {
        show(&row, colours);
    }
    if file_tags::index::record(path, colours) {
        let mut touched = colours;
        for colour in before.iter() {
            touched.insert(colour);
        }
        list_changed(touched);
    }
}

/// Runs `listener` whenever the list of coloured items changes, with the
/// colours whose lists changed, until it returns `false`.
pub(crate) fn connect_list_changed(listener: impl Fn(ColourSet) -> bool + 'static) {
    HUB.with(|hub| hub.listeners.borrow_mut().push(Rc::new(listener)));
}

/// Colours with at least one listed item.
pub(crate) fn in_use() -> ColourSet {
    file_tags::index::in_use()
}

fn list_changed(touched: ColourSet) {
    let listeners = HUB.with(|hub| {
        if !hub.save_scheduled.replace(true) {
            glib::timeout_add_local_once(SAVE_DELAY, save_list);
        }
        hub.listeners.borrow().clone()
    });
    let dropped: Vec<_> = listeners
        .iter()
        .filter(|listener| !listener(touched))
        .cloned()
        .collect();
    if !dropped.is_empty() {
        HUB.with(|hub| {
            hub.listeners
                .borrow_mut()
                .retain(|kept| !dropped.iter().any(|gone| Rc::ptr_eq(kept, gone)));
        });
    }
}

fn save_list() {
    HUB.with(|hub| hub.save_scheduled.set(false));
    glib::spawn_future_local(async {
        let saved = gio::spawn_blocking(file_tags::index::save).await;
        if let Ok(Err(error)) = saved {
            tracing::warn!(%error, "could not save the list of colour-tagged items");
        }
    });
}

/// Adds `colour` to every item in `paths`, or removes it, keeping their other
/// tags; `done` receives how many items could not be changed.
pub(crate) fn set_colour(
    paths: Vec<PathBuf>,
    colour: TagColour,
    on: bool,
    done: impl FnOnce(usize) + 'static,
) {
    let asked = paths.len();
    glib::spawn_future_local(async move {
        let Ok(results) = gio::spawn_blocking(move || {
            paths
                .into_iter()
                .map(|path| {
                    let result = file_tags::colours::set_colour(&path, colour, on);
                    (path, result)
                })
                .collect::<Vec<_>>()
        })
        .await
        else {
            done(asked);
            return;
        };
        let mut failed = 0;
        for (path, result) in results {
            match result {
                Ok(colours) => remember(&path, colours),
                Err(_) => failed += 1,
            }
        }
        done(failed);
    });
}

#[cfg(test)]
mod tests;
