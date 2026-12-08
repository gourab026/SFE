// SPDX-License-Identifier: MIT
//! `tags:///<colour>`: every listed item that still carries the colour.
//!
//! Items come from SFE's list of coloured items. Each folder is checked
//! through its mount lane within the request's time budget. An item that is
//! gone, or has lost the colour, leaves the list; one on a drive that is
//! unplugged, silent or refuses the read stays listed but is not shown.

use super::*;
use crate::services::file_tags::{self, TagColour, TagError, index};

/// What a check found for one listed item.
enum Checked {
    Shown(Box<FileEntry>),
    /// Gone, or it no longer has the colour: carries its colours now.
    Changed(ColourNow),
    /// Unreadable for now; the list keeps it.
    Kept,
}

type ColourNow = file_tags::ColourSet;

pub(super) fn enumerate(
    request: DirectoryRequest,
    emit: Rc<dyn Fn(DirectoryEvent)>,
    started: Instant,
    id: &str,
) -> LoadHandle {
    let request_id = request.id;
    let colour = TagColour::from_id(id);
    let task = glib::MainContext::default().spawn_local(async move {
        let deadline = started + request.time_budget;
        let (entries, truncated) = match colour {
            Some(colour) => listed_entries(colour, request.include_metadata, deadline).await,
            None => (Vec::new(), false),
        };
        if !entries.is_empty() {
            emit(DirectoryEvent::Batch {
                request_id,
                entries,
            });
        }
        emit(DirectoryEvent::Finished {
            request_id,
            truncated,
            can_trash: None,
            can_delete: None,
        });
    });
    LoadHandle::new(move || task.abort())
}

async fn listed_entries(
    colour: TagColour,
    include_metadata: bool,
    deadline: Instant,
) -> (Vec<FileEntry>, bool) {
    let mut folders: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    for path in index::paths(colour) {
        let folder = path.parent().unwrap_or(Path::new("/")).to_path_buf();
        match folders.iter_mut().find(|(known, _)| *known == folder) {
            Some((_, paths)) => paths.push(path),
            None => folders.push((folder, vec![path])),
        }
    }
    let mut entries = Vec::new();
    let mut changed = false;
    for (folder, paths) in folders {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return (entries, true);
        }
        let checked = mount_lanes::run(&folder, Class::Interactive, move |_| {
            paths
                .into_iter()
                .map(|path| {
                    let checked = check(&path, colour, include_metadata);
                    (path, checked)
                })
                .collect::<Vec<_>>()
        });
        let Ok(Ok(checked)) = glib::future_with_timeout(remaining, checked).await else {
            continue;
        };
        for (path, checked) in checked {
            match checked {
                Checked::Shown(entry) => entries.push(*entry),
                Checked::Changed(colours) => changed |= index::record(&path, colours),
                Checked::Kept => {}
            }
        }
    }
    if changed {
        gio::spawn_blocking(|| {
            if let Err(error) = index::save() {
                tracing::debug!(%error, "colour tag list not saved");
            }
        });
    }
    (entries, false)
}

fn check(path: &Path, colour: TagColour, include_metadata: bool) -> Checked {
    match file_tags::colours::read_colours(path) {
        Ok(colours) if colours.contains(colour) => entry(path, include_metadata)
            .map_or(Checked::Kept, |entry| Checked::Shown(Box::new(entry))),
        Ok(colours) => Checked::Changed(colours),
        Err(TagError::Io(error)) if error.kind() == ErrorKind::NotFound => {
            Checked::Changed(ColourNow::default())
        }
        Err(_) => Checked::Kept,
    }
}

fn entry(path: &Path, include_metadata: bool) -> Option<FileEntry> {
    let attributes = if include_metadata {
        FULL_ATTRIBUTES
    } else {
        LIST_ATTRIBUTES
    };
    let location = Location::local(path);
    let info = gio_file_for_location(&location)
        .query_info(
            attributes,
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            gio::Cancellable::NONE,
        )
        .ok()?;
    Some(entry_from_info(location, info))
}
