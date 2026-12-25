// SPDX-License-Identifier: MIT

//! Whether a location without a local path can rename a file, which some phones and cloud
//! drives cannot. A copy needs that to show a file only once it is whole.

use super::*;

thread_local! {
    static KNOWN: RefCell<HashMap<String, bool>> = RefCell::default();
}

/// Tried with an empty file, so nothing is sent twice. Any failure but a refusal is left to
/// the copy to report.
pub(super) async fn kept_by(
    target: &gio::File,
    cancellable: &gio::Cancellable,
) -> Result<bool, glib::Error> {
    let location = location_of(&target.uri());
    if let Some(known) = KNOWN.with_borrow(|known| known.get(&location).copied()) {
        return Ok(known);
    }
    let refused = |error: &glib::Error| error.matches(gio::IOErrorEnum::NotSupported);
    let tried = match create_remote_file_stage(target, cancellable).await {
        Ok(stage) => renamed(stage, cancellable).await,
        Err(error) => Err(error),
    };
    let kept = match tried {
        Ok(()) => true,
        Err(error) if refused(&error) => false,
        Err(error) if was_cancelled(&error) => return Err(error),
        Err(_) => return Ok(true),
    };
    KNOWN.with_borrow_mut(|known| known.insert(location, kept));
    Ok(kept)
}

async fn renamed(stage: gio::File, cancellable: &gio::Cancellable) -> Result<(), glib::Error> {
    let Some(parent) = stage.parent() else {
        return Ok(());
    };
    let other = parent.child(HiddenName::Copy.fresh());
    let flags = gio::FileCopyFlags::NONE;
    let renamed = commit_stage(&stage, other.clone(), flags, cancellable).await;
    let left = if renamed.is_ok() { other } else { stage };
    discard_incomplete_copy(left).await?;
    renamed
}

/// The scheme and host, which name one mount.
fn location_of(uri: &str) -> String {
    let host = uri.find("://").map_or(0, |scheme| scheme + 3);
    let end = uri[host..].find('/').map_or(uri.len(), |end| host + end);
    uri[..end].to_owned()
}

#[cfg(test)]
mod tests;
