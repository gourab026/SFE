// SPDX-License-Identifier: MIT

//! What a paste says of the items it went on without.

use crate::{
    adapters::location_for_file,
    model::Location,
    services::{FailedItem, KeptCause, KeptItem, TransferReport},
};
use gio::prelude::*;

/// Whether nothing else can be copied after `error` either: the destination is full, or one
/// side is gone.
pub(super) fn ends_transfer(error: &glib::Error) -> bool {
    matches!(
        error.kind::<gio::IOErrorEnum>(),
        Some(
            gio::IOErrorEnum::NoSpace
                | gio::IOErrorEnum::NotConnected
                | gio::IOErrorEnum::NotMounted
                | gio::IOErrorEnum::NoSuchDevice
                | gio::IOErrorEnum::BrokenPipe
                | gio::IOErrorEnum::TimedOut
                | gio::IOErrorEnum::HostNotFound
                | gio::IOErrorEnum::HostUnreachable
                | gio::IOErrorEnum::NetworkUnreachable
                | gio::IOErrorEnum::ConnectionRefused
                | gio::IOErrorEnum::TooManyOpenFiles
        )
    )
}

/// The text of `error`, with the item's name where a network location left it out.
pub(super) fn failure_reason(name: &str, error: &glib::Error) -> String {
    let message = crate::services::gio_error_message(error);
    if name.is_empty() || message.contains(name) {
        return message;
    }
    rust_i18n::t!(
        "Could not copy %{name}: %{error}",
        name = name,
        error = crate::services::gio_error_detail(error)
    )
    .into_owned()
}

pub(super) fn not_reached(name: &str) -> String {
    rust_i18n::t!("The copy stopped before it got to “%{name}”", name = name).into_owned()
}

/// An item of the paste, with why it was not copied; a move left it where it was.
pub(super) fn not_copied(
    source: &Location,
    destination: &gio::File,
    reason: String,
    moving: bool,
) -> TransferReport {
    if moving {
        return TransferReport {
            kept: vec![KeptItem {
                location: source.clone(),
                cause: KeptCause::NotCopied(reason),
            }],
            ..TransferReport::default()
        };
    }
    TransferReport {
        failed: source
            .file_name()
            .and_then(|name| location_for_file(&destination.child(name)))
            .map(|location| FailedItem { location, reason })
            .into_iter()
            .collect(),
        ..TransferReport::default()
    }
}

#[cfg(test)]
mod tests;
