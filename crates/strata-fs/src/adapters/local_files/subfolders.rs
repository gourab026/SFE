// SPDX-License-Identifier: MIT

//! Finds the photos and videos below a native folder.

use super::*;
use crate::{
    adapters::local_operations::list_folder,
    services::{ListedFolder, is_photo_or_video, listed_kind},
};

pub(super) fn enumerate(
    request: SubfolderRequest,
    emit: Rc<dyn Fn(SubfolderListing)>,
) -> LoadHandle {
    let Some(root) = request.location.native_path().map(Path::to_path_buf) else {
        emit(SubfolderListing::default());
        return LoadHandle::new(|| {});
    };
    let abandoned = CancelOnDrop(gio::Cancellable::new());
    let task = glib::MainContext::default().spawn_local(async move {
        let cancellable = abandoned.0.clone();
        let lane = root.clone();
        let search = mount_lanes::run(&lane, Class::Interactive, move |progress| {
            let search = Search {
                deadline: Instant::now().checked_add(request.time_budget),
                mounts: mount_watch::latest(),
                request,
                cancellable,
                progress,
            };
            search.run(root)
        });
        emit(search.await.unwrap_or_else(|_| SubfolderListing {
            truncated: true,
            ..SubfolderListing::default()
        }));
        drop(abandoned);
    });
    LoadHandle::new(move || task.abort())
}

struct Search<'a> {
    request: SubfolderRequest,
    cancellable: gio::Cancellable,
    deadline: Option<Instant>,
    mounts: MountTable,
    progress: &'a Progress,
}

impl Search<'_> {
    fn stops(&self) -> bool {
        self.cancellable.is_cancelled()
            || self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
    }

    fn run(&self, root: PathBuf) -> SubfolderListing {
        let mut found = SubfolderListing::default();
        let real = root.canonicalize().unwrap_or_else(|_| root.clone());
        let drive = self.mounts.mount_point_for(&real);
        let mut pending = VecDeque::from([root.clone()]);
        while let Some(folder) = pending.pop_front() {
            let own = folder == root;
            let mut subfolders = Vec::new();
            let stamp = (!own && found.folders.len() < self.request.max_stamps)
                .then(|| read_stamp(&folder, self.progress).ok())
                .flatten();
            // A folder that cannot be read is left out; the others still count.
            let listed = self.list(&folder, &mut subfolders, (!own).then_some(&mut found));
            self.progress.answered(&listed);
            if !own && listed.is_ok() {
                found.folders.push(ListedFolder {
                    location: Location::local(folder.clone()),
                    stamp,
                });
            }
            if found.truncated || self.stops() {
                found.truncated = true;
                break;
            }
            subfolders.retain(|path| {
                let below = path.strip_prefix(&root).unwrap_or(path);
                self.mounts.mount_point_for(&real.join(below)) == drive
            });
            // Cameras name folders by date, so the newest come first.
            subfolders.sort_unstable_by(|left, right| right.cmp(left));
            pending.extend(subfolders);
        }
        found
    }

    fn list(
        &self,
        folder: &Path,
        subfolders: &mut Vec<PathBuf>,
        mut photos: Option<&mut SubfolderListing>,
    ) -> Result<(), rustix::io::Errno> {
        let hidden_names = native_hidden_names(folder);
        self.progress.begin_reading();
        list_folder(folder, &mut |chunk| {
            self.progress.beat();
            for (name, file_type) in chunk {
                if self.stops() {
                    return ControlFlow::Break(());
                }
                if is_hidden_name(&name, &hidden_names) {
                    continue;
                }
                let path = folder.join(&name);
                match file_type {
                    FileType::Directory => subfolders.push(path),
                    FileType::RegularFile if is_photo_or_video(&path) => {
                        let Some(photos) = photos.as_deref_mut() else {
                            continue;
                        };
                        if photos.entries.len() >= self.request.max_entries {
                            photos.truncated = true;
                            return ControlFlow::Break(());
                        }
                        photos.entries.push(self.entry(path, name));
                    }
                    _ => {}
                }
            }
            ControlFlow::Continue(())
        })
    }

    fn entry(&self, path: PathBuf, name: OsString) -> FileEntry {
        let kind = listed_kind(FileType::RegularFile, &path);
        let mut entry = bare_entry(path, name, kind, false);
        if self.request.include_metadata {
            self.progress
                .answered(&fill_native_entry_metadata(&mut entry));
        }
        entry
    }
}

#[cfg(test)]
mod tests;
