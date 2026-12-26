// SPDX-License-Identifier: MIT

//! Files GIO copies never stay cut off at their names: a local destination gets the file
//! beside its name first, and any other has it removed again when the copy fails.

use super::*;

pub(super) async fn commit_stage(
    stage: &gio::File,
    target: gio::File,
    flags: gio::FileCopyFlags,
    cancellable: &gio::Cancellable,
) -> Result<(), glib::Error> {
    let flags = flags | gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE;
    await_cancellable(stage, cancellable, move |stage, cancellable, result| {
        stage.move_async(
            &target,
            flags,
            glib::Priority::DEFAULT,
            Some(cancellable),
            None,
            move |output| result.resolve(output),
        );
    })
    .await
}

pub(super) async fn copy_whole(
    source: gio::File,
    target: gio::File,
    copy: &GioCopy,
    reporter: Option<FileProgressReporter>,
) -> Result<(), glib::Error> {
    if target.is_native() {
        return copy_beside(source, target, copy, reporter).await;
    }
    // What the copy did not make is not its to remove.
    let made = copy.into == CopyInto::New
        || match is_absent(&target, &copy.cancellable).await {
            Err(error) if error.matches(gio::IOErrorEnum::Cancelled) => return Err(error),
            absent => absent.unwrap_or(false),
        };
    let flags = copy.into.file_flags() | gio::FileCopyFlags::NOFOLLOW_SYMLINKS;
    let cancellable = copy.cancellable.clone();
    let copied =
        copy_file_with_progress(source, target.clone(), flags, cancellable, reporter).await;
    match copied {
        Err(error) if made && !error.matches(gio::IOErrorEnum::Exists) => {
            let cleanup = discard_incomplete_copy(target).await;
            Err(copy_failure_after_cleanup(error, cleanup))
        }
        copied => copied,
    }
}

async fn copy_beside(
    source: gio::File,
    target: gio::File,
    copy: &GioCopy,
    reporter: Option<FileProgressReporter>,
) -> Result<(), glib::Error> {
    // Before the whole file is fetched for a name that is taken.
    if copy.into == CopyInto::New && query_exists(&target, &copy.cancellable).await {
        return Err(placement_error(PlaceError::Exists));
    }
    let parent = target
        .parent()
        .ok_or_else(|| translated_io_error("The destination has no parent directory"))?;
    let stage = parent.child(HiddenName::Copy.fresh());
    let pace = match &reporter {
        Some(reporter) => reporter.pace_in(&parent, &copy.names.policy).await,
        None => None,
    };
    let flags = CopyInto::New.file_flags() | gio::FileCopyFlags::NOFOLLOW_SYMLINKS;
    let cancellable = copy.cancellable.clone();
    let mut copied =
        copy_file_with_progress(source, stage.clone(), flags, cancellable, reporter).await;
    let name = target.basename().unwrap_or_default();
    if let Some(error) = pace.and_then(|pace| pace.failure(name.as_os_str())) {
        copied = copied.and(Err(error));
    }
    if copied.is_ok() {
        let replacing = copy.into.file_flags() & gio::FileCopyFlags::OVERWRITE;
        copied = commit_stage(&stage, target, replacing, &copy.cancellable).await;
    }
    match copied {
        Ok(()) => Ok(()),
        Err(error) => {
            let cleanup = discard_incomplete_copy(stage).await;
            Err(copy_failure_after_cleanup(error, cleanup))
        }
    }
}

#[cfg(test)]
mod tests;
