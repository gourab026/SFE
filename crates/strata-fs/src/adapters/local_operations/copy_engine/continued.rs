// SPDX-License-Identifier: MIT

//! Copies that go on after they were cut off. Files earlier runs wrote are taken from their
//! hidden folders, and count as copied only once they hold what their source holds.

use super::*;
use crate::adapters::local_operations::journal::Journal;

/// Allows for clocks that differ between a drive and this computer.
const CLOCK_LEEWAY: i64 = 5;

/// Where a copy writes down how far one item got, and what earlier runs left of it.
#[derive(Clone)]
pub(in crate::adapters::local_operations) struct ItemRecord {
    pub journal: Arc<Journal>,
    pub item: usize,
    pub stages: Arc<[OsString]>,
    /// Nothing written since then can have been lost on its way to the drive.
    pub trusted_since: Option<i64>,
    pub continued: bool,
}

/// An item as a copy found it at the destination.
pub(super) struct Found<'a> {
    pub(super) dir: &'a Arc<OwnedFd>,
    pub(super) name: &'a OsStr,
    pub(super) stat: &'a EntryStat,
}

pub(super) enum Compared {
    Copy(Published),
    /// It held nothing its source doesn't, and was removed to be copied again.
    CutOff,
    Different,
}

impl Copy {
    pub(super) fn note_stage(&self, name: &OsStr) {
        if let Some(record) = &self.record {
            record.journal.staged(record.item, name);
        }
    }

    pub(super) fn open_earlier_stages(&self, parent: &OwnedFd) {
        let Some(record) = self.record.as_ref().filter(|record| record.continued) else {
            return;
        };
        let _ = self.earlier.set(
            record
                .stages
                .iter()
                .filter_map(|name| self.fs.open_dir(Entry::new(parent, name)).ok())
                .collect(),
        );
    }

    /// A stage holds what earlier runs copied once a continued copy fills it, so only the
    /// user discards it.
    pub(super) fn discarding_new(&self, staged: StagedSibling, failure: Failure) -> Failure {
        if self.record.as_ref().is_some_and(|record| record.continued) {
            return failure;
        }
        self.discarding(staged, failure)
    }

    /// Moves what an earlier run wrote at `path` to `to`, open for writing. It may be cut off.
    pub(super) fn take_earlier(&self, path: &Path, to: Entry<'_>) -> Option<OwnedFd> {
        self.earlier
            .get()?
            .iter()
            .find_map(|stage| self.take_from(stage, path, to))
    }

    fn take_from(&self, stage: &OwnedFd, path: &Path, to: Entry<'_>) -> Option<OwnedFd> {
        let fs = self.fs;
        let folder = restrictive::beneath(path.parent()?);
        let folder = fs.open_dir(Entry::new(stage, folder)).ok()?;
        let from = Entry::new(&folder, path.file_name()?);
        let stat = fs.stat(from, false).ok()?;
        if stat.kind != FileType::RegularFile || stat.nlink != 1 {
            return None;
        }
        let (readable, _) = fs.open_source(from, true).ok()??;
        fs.chmod_fd(readable.as_fd(), 0o600).ok()?;
        let file = fs.open_write(from).ok()?;
        placement::place_staged(fs, from, to, stat.identity)
            .is_ok()
            .then_some(file)
    }

    /// What an earlier run wrote, if it is a whole copy of `source`. It is emptied if not.
    pub(super) fn finished_earlier(
        &self,
        source: &Opened,
        (target, written): (BorrowedFd<'_>, &EntryStat),
    ) -> Result<Option<(Snapshot, manifest::Read)>, Failure> {
        let whole = if self.cannot_be_torn(&source.stat, written) {
            Some(None)
        } else {
            self.same_contents(source, (target, written))?.map(Some)
        };
        let read = self.fs.stat_fd(source.fd.as_fd())?;
        let Some(digest) = whole.filter(|_| !manifest::changed(&source.stat, &read)) else {
            self.fs.set_len(target, 0).map_err(Failure::Target)?;
            return Ok(None);
        };
        let snapshot = Snapshot::read(self.fs, source.fd.as_fd(), &source.stat)?;
        if self.counted {
            self.progress.add_bytes(source.stat.size);
        }
        Ok(Some((snapshot, self.read_of(source, read, digest))))
    }

    /// A copy gets its source's time last, so on a mount that stayed in place since it was
    /// written, that time and size tell a whole file. A move never relies on it.
    fn cannot_be_torn(&self, source: &EntryStat, written: &EntryStat) -> bool {
        let trusted_since = self
            .record
            .as_ref()
            .and_then(|record| record.trusted_since)
            .filter(|_| !self.recording && !self.verify);
        trusted_since.is_some_and(|since| source.mtime.0.saturating_add(CLOCK_LEEWAY) < since)
            && source.size == written.size
            && metadata::same_time(source.mtime, written.mtime)
    }

    fn same_contents(
        &self,
        source: &Opened,
        (target, written): (BorrowedFd<'_>, &EntryStat),
    ) -> Result<Option<ring::digest::Digest>, Failure> {
        if source.stat.size != written.size {
            return Ok(None);
        }
        let mut digest = ring::digest::Context::new(&ring::digest::SHA256);
        let files = (source.fd.as_fd(), target);
        let same = self.same_bytes(files, source.stat.size, &mut |bytes| digest.update(bytes))?;
        Ok(same.then(|| digest.finish()))
    }

    fn read_of(
        &self,
        source: &Opened,
        stat: EntryStat,
        digest: Option<ring::digest::Digest>,
    ) -> manifest::Read {
        let mount = Mount::new(self.fs, source.fd.as_fd());
        let unsettled = manifest::unsettled(&source.stat, &mount, manifest::now());
        manifest::Read {
            stat,
            contents: digest
                .zip(unsettled)
                .map(|(digest, unsettled)| manifest::Contents::new(digest, unsettled)),
            copied: digest,
        }
    }

    /// What `found` is to `source`. A name that leads to the source itself is not a copy.
    pub(super) fn copy_found(
        &self,
        source: Entry<'_>,
        recorded_in: Option<&manifest::Folder>,
        found: &Found<'_>,
    ) -> Result<Compared, Failure> {
        self.check_cancelled()?;
        let stat = self.source_stat(source)?;
        if stat.kind != found.stat.kind || stat.identity == found.stat.identity {
            return Ok(Compared::Different);
        }
        let same = match stat.kind {
            FileType::RegularFile => return self.file_found(source, recorded_in, found),
            FileType::Symlink => self.link_found(source, found)?,
            FileType::Fifo => true,
            _ => false,
        };
        if !same {
            return Ok(Compared::Different);
        }
        if let Some(folder) = recorded_in {
            folder.entry(source.name, &stat);
        }
        Ok(found.copied(Ownership::of(found.stat)))
    }

    fn link_found(&self, source: Entry<'_>, found: &Found<'_>) -> Result<bool, Failure> {
        let copied = self.fs.readlink(found.entry())?;
        Ok(tree::read_link(self.fs, source)? == copied)
    }

    fn file_found(
        &self,
        source: Entry<'_>,
        recorded_in: Option<&manifest::Folder>,
        found: &Found<'_>,
    ) -> Result<Compared, Failure> {
        let fs = self.fs;
        let opened = open_file(fs, source, &self.cancelled)?;
        let Some((copy, stat)) = fs.open_source(found.entry(), false)? else {
            return Ok(Compared::Different);
        };
        if stat.identity == opened.stat.identity {
            return Ok(Compared::Different);
        }
        let Some(digest) = self.same_contents(&opened, (copy.as_fd(), &stat))? else {
            let removed = self.holds_nothing_else(&opened, (copy.as_fd(), &stat))?
                && placement::remove_if_unchanged(
                    fs,
                    found.entry(),
                    stat.identity,
                    Some(manifest::State::of(&stat).attributes()),
                    AtFlags::empty(),
                );
            return Ok(match removed {
                true => Compared::CutOff,
                false => Compared::Different,
            });
        };
        let read = fs.stat_fd(opened.fd.as_fd())?;
        if manifest::changed(&opened.stat, &read) {
            return Err(Failure::Changed);
        }
        let mount = Mount::new(fs, found.dir.as_fd());
        self.sync_written(copy.as_fd(), &mount)?;
        if let Some(folder) = recorded_in {
            folder.file(source.name, self.read_of(&opened, read, Some(digest)));
        }
        if self.counted {
            self.progress.start_file(source.name, Some(stat.size));
        }
        self.add_file(stat.size);
        let held = manifest::State::of(&stat).holding(digest);
        Ok(found.copied(Ownership::of(&stat).with_states([(PathBuf::new(), held)])))
    }

    /// Whether each sector of `target` is its source's or was never written, as a drive that
    /// was unplugged leaves a file. Removing such a file loses nothing.
    fn holds_nothing_else(
        &self,
        source: &Opened,
        (target, written): (BorrowedFd<'_>, &EntryStat),
    ) -> Result<bool, Failure> {
        const CHUNK: usize = 1 << 20;
        const SECTOR: usize = 512;
        if written.size > source.stat.size {
            return Ok(false);
        }
        let (mut expected, mut found) = (vec![0; CHUNK], vec![0; CHUNK]);
        let mut offset = 0;
        while offset < written.size {
            self.check_cancelled()?;
            let read = verify::fill(self.fs, target, &mut found, offset)?;
            let expects = verify::fill(self.fs, source.fd.as_fd(), &mut expected, offset)?;
            if read == 0 || expects < read {
                return Ok(false);
            }
            let written_or_empty = |(found, expected): (&[u8], &[u8])| {
                found == expected || found.iter().all(|byte| *byte == 0)
            };
            let sectors = found[..read].chunks(SECTOR);
            if !sectors
                .zip(expected[..read].chunks(SECTOR))
                .all(written_or_empty)
            {
                return Ok(false);
            }
            offset += read as u64;
        }
        Ok(true)
    }
}

impl Found<'_> {
    fn entry(&self) -> Entry<'_> {
        Entry::new(&**self.dir, self.name)
    }

    fn copied(&self, ownership: Ownership) -> Compared {
        Compared::Copy(Published::proven(
            self.dir.clone(),
            self.name.into(),
            ownership,
        ))
    }
}

pub(super) fn different_item(name: &OsStr) -> Failure {
    Failure::Error(io_error(rust_i18n::t!(
        "“%{name}” at the destination is different, so it was left alone",
        name = name.to_string_lossy()
    )))
}

/// Goes on with an item that already has its name: what is missing is copied, and what is
/// different stays as it is.
pub(super) fn fill_in(
    copy: &Arc<Copy>,
    source: &Source,
    target: &Path,
    workers: Option<usize>,
) -> Result<(OsString, Vec<Barrier>, Option<Published>), Failure> {
    let (parent, name) = split(target).map_err(Failure::Error)?;
    copy.needs(&parent);
    let stat = copy.source_stat(source.entry())?;
    let existing = copy.fs.stat(Entry::new(&*parent, &name), true)?;
    if stat.identity != existing.identity && stat.is_directory() && existing.is_directory() {
        return merge(copy, source, target, workers, None)
            .map(|(nested, published)| (name, nested, published));
    }
    let found = Found {
        dir: &parent,
        name: &name,
        stat: &existing,
    };
    match copy.copy_found(source.entry(), source.recorded_in.as_deref(), &found)? {
        Compared::Copy(published) => Ok((name, Vec::new(), Some(published))),
        Compared::CutOff => {
            let new = NewItem::Published(Taken::Fail);
            let (name, ownership) = copy_new(copy, source, (&parent, &name), new, workers)?;
            let published = Published::proven(parent, name.clone(), ownership);
            Ok((name, Vec::new(), Some(published)))
        }
        Compared::Different => Err(different_item(&name)),
    }
}

/// Removes from a stage of an earlier run what the finished copy holds as well. The rest may
/// be the only copy there is, and stays for the user to look at.
pub(in crate::adapters::local_operations) fn clear_stage(
    folder: &Path,
    stage: &OsStr,
    finished: &OsStr,
) {
    let Ok(folder) = open_local_parent_directory(folder) else {
        return;
    };
    clear_copied(
        fs(),
        Entry::new(&folder, stage),
        Entry::new(&folder, finished),
    );
}

fn clear_copied(fs: &dyn FsOps, stage: Entry<'_>, finished: Entry<'_>) {
    let (Ok(left), Ok(copied)) = (fs.stat(stage, false), fs.stat(finished, false)) else {
        return;
    };
    if left.kind != copied.kind || left.identity == copied.identity {
        return;
    }
    if !left.is_directory() {
        let _ = fs.unlink(stage, AtFlags::empty());
        return;
    }
    let (Ok(stage_dir), Ok(finished_dir)) = (fs.open_dir(stage), fs.open_dir(finished)) else {
        return;
    };
    for (name, _) in fs.list(stage_dir.as_fd()).unwrap_or_default() {
        clear_copied(
            fs,
            Entry::new(&stage_dir, &name),
            Entry::new(&finished_dir, &name),
        );
    }
    drop((stage_dir, finished_dir));
    // Fails while anything is left inside.
    let _ = fs.unlink(stage, AtFlags::REMOVEDIR);
}
