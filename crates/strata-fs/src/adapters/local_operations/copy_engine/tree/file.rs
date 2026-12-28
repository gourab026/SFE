// SPDX-License-Identifier: MIT

use super::*;

pub(in crate::adapters::local_operations::copy_engine) struct File {
    pub(super) source: Arc<OwnedFd>,
    pub(super) name: OsString,
    pub(super) target: Arc<OwnedFd>,
    pub(super) parent: EntryStat,
    pub(super) claimed: Option<LocalFileIdentity>,
    pub(super) names: Arc<Names>,
    pub(super) mount: Mount,
    pub(super) path: PathBuf,
    pub(super) scope: usize,
    pub(super) recorded_in: Option<Arc<manifest::Folder>>,
    pub(super) completion: Completion,
}

/// The file a copy writes to.
struct Writable {
    stat: EntryStat,
    /// An earlier run wrote it, perhaps to its end.
    goes_on: bool,
}

type LinkKey = (usize, u64, u64);
type Target = (PathBuf, (OwnedFd, Option<LocalFileIdentity>));

impl File {
    pub(super) fn run(self, tree: &Arc<Tree>, queue: &Queue) {
        #[cfg(test)]
        let _activity = crate::adapters::local_operations::tests::CopyActivity::start();
        if tree.copy.stopped.is_set() {
            return self.leave_unreached(tree, queue);
        }
        match tree.copy.with_data(|data| self.copy(tree, data)) {
            Ok(role) => {
                if role != Role::Later {
                    tree.copy.add_file(0);
                }
                queue.complete(self.completion);
            }
            Err(failure) => self.leave_out(tree, queue, failure),
        }
    }

    fn leave_out(self, tree: &Tree, queue: &Queue, mut failure: Failure) {
        let copy = &tree.copy;
        if copy.may_leave_out(&failure) && !self.remove_claimed(tree) {
            failure = Failure::Stuck(Box::new(failure));
        }
        let at = (self.name.as_os_str(), self.recorded_in.as_deref());
        match copy.leave_out(self.path.with_file_name(&self.name), at, failure) {
            Ok(()) => queue.complete(self.completion),
            Err(failure) => queue.fail(failure.into_error(&self.name)),
        }
    }

    fn leave_unreached(self, tree: &Tree, queue: &Queue) {
        if !self.remove_claimed(tree) {
            return queue.fail(Failure::Place(PlaceError::Changed).into_error(&self.name));
        }
        tree.copy.leave_unreached(
            self.path.with_file_name(&self.name),
            (&self.name, self.recorded_in.as_deref()),
        );
        queue.complete(self.completion);
    }

    /// Whether the empty file that holds the name is gone, where one was made.
    fn remove_claimed(&self, tree: &Tree) -> bool {
        let Some(claimed) = self.claimed else {
            return true;
        };
        tree.unmade(&self.path);
        let name = file_name(&self.path);
        let target = Entry::new(&*self.target, &name);
        cleared(tree.copy.fs, target, (claimed, None), AtFlags::empty())
    }

    fn copy(&self, tree: &Tree, data: &mut Data) -> Result<Role, Failure> {
        let copy = &*tree.copy;
        copy.check_cancelled()?;
        if copy.counted {
            copy.progress.start_file(&self.name, None);
        }
        let at = Entry::new(&*self.source, &self.name);
        let (opened, stat) = self.open_source(tree, at)?;
        let key = (self.scope, stat.identity.device, stat.identity.inode);
        let role = self.role(tree, key, &stat);
        if role == Role::Later {
            return Ok(role);
        }
        let copied = self.copy_opened((tree, data), at, (opened, &stat), (key, role));
        if role == Role::First
            && let Err(failure) = &copied
        {
            tree.links.torn(key, Torn::NotCopied(failure.errno()));
        }
        copied.map(|()| role)
    }

    fn copy_opened(
        &self,
        (tree, data): (&Tree, &mut Data),
        at: Entry<'_>,
        (opened, stat): (Option<Opened>, &EntryStat),
        (key, role): (LinkKey, Role),
    ) -> Result<(), Failure> {
        let copy = &*tree.copy;
        let fs = copy.fs;
        if copy.counted {
            copy.progress.start_file(&self.name, Some(stat.size));
        }
        let source = match opened {
            Some(opened) => opened,
            None => open_one_name(fs, at, stat, &copy.cancelled)?,
        };
        let earlier = self.earlier_file(tree);
        let goes_on = earlier.is_some();
        let (path, (fd, expected)) = match earlier {
            Some(fd) => (self.path.clone(), (fd, None)),
            None => self.target_file(tree).map_err(Failure::on_target)?,
        };
        let name = file_name(&path);
        let target = Entry::new(&*self.target, &name);
        let stat = fs.stat_fd(fd.as_fd()).map_err(Failure::Target)?;
        let created = Writable { stat, goes_on };
        self.take_created(tree, &path, (expected, &created.stat))?;
        let mut written = self.write((copy, data), &source, (fd, target, &created));
        let created = created.stat;
        if !matches!(written, Ok(Some(_))) {
            let attributes = copy.written_attributes(created.identity);
            let ours = (created.identity, attributes);
            let cleared = cleared(fs, target, ours, AtFlags::empty());
            tree.unmade(&path);
            written = written.map_err(|failure| match cleared {
                true => failure,
                false => Failure::Stuck(Box::new(failure)),
            });
        }
        let Some(read) = written? else {
            self.not_written(tree, (key, role));
            return Ok(());
        };
        copy.wrote(created.identity, &read);
        if role == Role::First {
            tree.links
                .written(key, path, created.identity, read.contents.clone());
        }
        if let Some(folder) = &self.recorded_in {
            folder.file(&self.name, read);
        }
        Ok(())
    }

    /// An SMB client opens one name of a file at a time, so a later name
    /// of a linked file is never opened there, and the others take turns.
    fn open_source(
        &self,
        tree: &Tree,
        at: Entry<'_>,
    ) -> Result<(Option<Opened>, EntryStat), Failure> {
        let copy = &*tree.copy;
        if tree.opens_one_name_per_file() {
            let stat = copy
                .source_stat(at)
                .map_err(|error| open_failure(&self.name, error))?;
            return Ok((None, stat));
        }
        let opened = open_file(copy.fs, at, &copy.cancelled)?;
        let stat = opened.stat;
        Ok((Some(opened), stat))
    }

    fn role(&self, tree: &Tree, key: LinkKey, stat: &EntryStat) -> Role {
        if stat.nlink <= 1 {
            return Role::Independent;
        }
        let name = links::Name {
            key,
            path: self.path.clone(),
            source: self.name.clone(),
            claimed: self.claimed,
            names: self.names.clone(),
            size: stat.size,
            recorded: self.recorded_in.clone().map(|folder| {
                let openable = !tree.opens_one_name_per_file();
                Pending::new(folder, &self.name, stat, openable)
            }),
        };
        tree.links.role(tree.copy.fs, &self.mount, name)
    }

    /// What an earlier run of a continued copy wrote, now at its place in this one.
    fn earlier_file(&self, tree: &Tree) -> Option<OwnedFd> {
        if self.claimed.is_some() || !tree.copy.counted {
            return None;
        }
        let name = file_name(&self.path);
        tree.copy
            .take_earlier(&self.path, Entry::new(&*self.target, &name))
    }

    fn target_file(&self, tree: &Tree) -> Result<Target, Failure> {
        let copy = &*tree.copy;
        if let Some(claimed) = self.claimed {
            let fd = open_made(copy.fs, Entry::new(&*self.target, &file_name(&self.path)))?;
            return Ok((self.path.clone(), (fd, Some(claimed))));
        }
        make_numbered(
            copy,
            &self.names,
            &self.path,
            false,
            RenameCause::Alias,
            |name| self.create_target(tree, name),
        )
    }

    fn create_target(
        &self,
        tree: &Tree,
        name: &OsStr,
    ) -> Result<(OwnedFd, Option<LocalFileIdentity>), Failure> {
        let fs = tree.copy.fs;
        let target = Entry::new(&*self.target, name);
        match fs.create_exclusive(target, Mode::from_raw_mode(0o600)) {
            Ok(fd) => Ok((fd, None)),
            Err(error) if !taken(fs, target, error) => Err(creation_failure(fs, target, error)),
            Err(_) if self.names.adopts() => {
                let identity = adopt(fs, target, Some(&self.names), fresh_file)?;
                tree.made(&self.path.with_file_name(name), identity);
                Ok((open_made(fs, target)?, Some(identity)))
            }
            Err(_) => Err(Failure::Place(PlaceError::Exists)),
        }
    }

    fn take_created(
        &self,
        tree: &Tree,
        path: &Path,
        (expected, created): (Option<LocalFileIdentity>, &EntryStat),
    ) -> Result<(), Failure> {
        let Some(expected) = expected else {
            tree.made(path, created.identity);
            self.names.made(&file_name(path), created.identity);
            return Ok(());
        };
        let ours = match compare(self.mount.identity, expected, None, created) {
            Proof::Same => true,
            Proof::Different => false,
            Proof::Unproven => created.size == 0,
        };
        if ours {
            Ok(())
        } else {
            Err(Failure::Place(PlaceError::Changed))
        }
    }

    /// Takes `fd`, so a failed file is closed before it is removed: NFS
    /// renames an open file aside instead.
    fn write(
        &self,
        (copy, data): (&Copy, &mut Data),
        source: &Opened,
        (fd, target, created): (OwnedFd, Entry<'_>, &Writable),
    ) -> Result<Option<manifest::Read>, Failure> {
        let fs = copy.fs;
        let goes_on = created.goes_on;
        let parent = &self.parent;
        let written = Written {
            fd: fd.as_fd(),
            dir: target.dir,
            parent,
            mount: &self.mount,
        };
        let created = &created.stat;
        let finished = match goes_on {
            true => copy.finished_earlier(source, (fd.as_fd(), created))?,
            false => None,
        };
        let copied = match finished {
            Some(finished) => Some(finished),
            None => copy.copy_file(data, source, written)?,
        };
        let Some((snapshot, read)) = copied else {
            return Ok(None);
        };
        copy.apply_metadata((fd.as_fd(), created), &snapshot, (parent, &self.mount))
            .and_then(|()| copy.sync_written(fd.as_fd(), &self.mount))
            .and_then(|()| fs.close(fd).map_err(Failure::Os))
            .and_then(|()| copy.settle_times((target, created.identity), &snapshot, &self.mount))
            .map_err(Failure::on_target)?;
        Ok(Some(read))
    }

    fn not_written(&self, tree: &Tree, (key, role): (LinkKey, Role)) {
        if let Some(folder) = &self.recorded_in {
            folder.keep(&self.name, KeptCause::Changed);
        }
        if role == Role::First {
            tree.links.torn(key, Torn::Changed);
        }
    }
}

/// Whether nothing of an item that was not copied is left at its name.
pub(super) fn cleared(
    fs: &dyn FsOps,
    at: Entry<'_>,
    (identity, attributes): (LocalFileIdentity, Option<Attributes>),
    flags: AtFlags,
) -> bool {
    placement::remove_if_unchanged(fs, at, identity, attributes, flags)
        || match fs.stat(at, true) {
            Ok(current) => current.identity != identity,
            Err(error) => error == Errno::NOENT,
        }
}

pub(super) fn open_made(fs: &dyn FsOps, target: Entry<'_>) -> Result<OwnedFd, Failure> {
    fs.open_write(target).map_err(|error| match error {
        // A pipe without a reader took the file's place.
        Errno::NXIO => Failure::Place(PlaceError::Changed),
        error => error.into(),
    })
}

pub(in crate::adapters::local_operations::copy_engine) struct Finish {
    pub(super) name: OsString,
    pub(super) target: Arc<OwnedFd>,
    pub(super) created: EntryStat,
    pub(super) parent: EntryStat,
    pub(super) snapshot: Snapshot,
    pub(super) path: PathBuf,
    pub(super) mount: Mount,
    pub(super) scope: usize,
    pub(super) completion: Completion,
}

impl Finish {
    pub(super) fn run(self, tree: &Arc<Tree>, queue: &Queue) {
        let copy = &tree.copy;
        let applied = self.snapshot.apply_to_folder(
            copy.fs,
            self.target.as_fd(),
            &self.created,
            &self.parent,
            &self.mount,
            &copy.refused_xattrs,
        );
        match applied {
            Ok(mode) => {
                tree.links
                    .retime(self.scope, &self.path, self.created.identity, self.snapshot);
                if let Some(mode) = mode {
                    lock(&tree.restrictive).push((
                        self.scope,
                        Restrictive {
                            path: self.path,
                            identity: self.created.identity,
                            mode,
                        },
                    ));
                }
                drop(self.target);
                queue.complete(self.completion);
            }
            Err(error) => queue.fail(Failure::Os(error).into_error(&self.name)),
        }
    }
}
