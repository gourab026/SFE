// SPDX-License-Identifier: MIT

use super::*;

pub(in crate::adapters::local_operations) fn merge_copy(copying: Copying) -> CopyStep {
    Rc::new(move |source, target, copy, cancellable| {
        Box::pin(merge_copy_into(
            (source, target),
            copy,
            cancellable,
            copying.clone(),
        ))
    })
}

async fn merge_copy_into(
    (source, target): (gio::File, gio::File),
    MergeCopy {
        moving,
        durable,
        placing,
    }: MergeCopy,
    cancellable: gio::Cancellable,
    Copying {
        progress,
        names,
        verify,
        leave_out,
        ..
    }: Copying,
) -> Result<MergeCopied, glib::Error> {
    match (native_path(&source), native_path(&target)) {
        (Some(source_path), Some(target_path)) => {
            let options = copy_engine::Options {
                names,
                manifest: moving,
                durable,
                verify,
                leave_out,
                ..copy_engine::Options::default()
            };
            let copied = copy_engine::copy_local(
                source_path,
                copy_engine::Destination::Merge(target_path, placing),
                options,
                progress,
                &cancellable,
            )
            .await?;
            Ok(MergeCopied {
                sources: copied.manifest,
                nested: copied.nested,
                left: Vec::new(),
                stopped: copied.stopped,
                left_out: copied.left_out,
            })
        }
        (source_path, _) => {
            let copy = GioMergeCopy {
                source_path,
                moving,
                leave_out,
                cancellable,
                progress,
            };
            copy.run((source, target), names).await
        }
    }
}

/// A merge GIO copies, where the source has no local path or the target has none.
struct GioMergeCopy {
    source_path: Option<PathBuf>,
    moving: bool,
    leave_out: bool,
    cancellable: gio::Cancellable,
    progress: Option<Rc<TransferProgressTracker>>,
}

impl GioMergeCopy {
    async fn run(
        self,
        (source, target): (gio::File, gio::File),
        names: NamePolicy,
    ) -> Result<MergeCopied, glib::Error> {
        // Recorded before GIO copies it, so a change during the copy shows.
        let sources = match self.source_path.as_ref().filter(|_| self.moving) {
            Some(source_path) => {
                Some(copy_engine::snapshot(source_path.clone(), &self.cancellable).await?)
            }
            None => None,
        };
        let left = LeftOut::going_on(self.leave_out);
        let copy = GioCopy {
            into: CopyInto::Existing,
            cancellable: self.cancellable,
            // GIO provides no creation provenance for destructive undo.
            record: CopyRecord::Nothing,
            progress: self.progress.clone(),
            names: GioNames::new(names, left.clone()),
        };
        copy_tree(source, target, copy).await?;
        let (stopped, left_out) = (left.is_stopped(), left.failed_any());
        if stopped {
            left.report(self.progress.as_deref());
            return Ok(MergeCopied {
                stopped,
                left_out,
                ..MergeCopied::default()
            });
        }
        let left = match (&sources, self.source_path) {
            (Some(sources), Some(path)) => {
                left.keep_in(sources, &path);
                Vec::new()
            }
            _ if self.moving => left.kept(),
            _ => {
                left.report(self.progress.as_deref());
                Vec::new()
            }
        };
        Ok(MergeCopied {
            sources,
            left,
            left_out,
            ..MergeCopied::default()
        })
    }
}
