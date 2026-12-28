// SPDX-License-Identifier: MIT

use super::{super::copy_unstaged, *};
use crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT;

/// A file to copy, and one without a local path that is already there. Nothing can delete the
/// latter, so an attempt to clean it up shows as another error.
fn source_and_existing() -> (tempfile::TempDir, gio::File, gio::File) {
    gio::resources_register_include!("strata.gresource").expect("resources");
    let root = tempfile::tempdir().expect("fixture");
    let source = root.path().join("logo.svg");
    std::fs::write(&source, "new").expect("source");
    let uri = "resource:///io/github/lgse/Strata/brand/strata-logo-white.svg";
    (root, gio::File::for_path(source), gio::File::for_uri(uri))
}

#[test]
fn a_copy_cancelled_before_it_starts_does_not_remove_the_file_it_would_replace() {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock().expect("async lock");
    let (_root, source, existing) = source_and_existing();
    let copy = GioCopy {
        into: CopyInto::Existing,
        cancellable: gio::Cancellable::new(),
        record: CopyRecord::Nothing,
        progress: None,
        names: GioNames::new(NamePolicy::default(), LeftOut::default()),
    };
    copy.cancellable.cancel();

    let copied = glib::MainContext::default().block_on(copy_whole(source, existing, &copy, None));

    let error = copied.expect_err("a cancelled copy");
    assert!(error.matches(gio::IOErrorEnum::Cancelled), "{error}");
}

#[test]
fn a_copy_without_a_stage_leaves_a_file_that_took_its_name_alone() {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock().expect("async lock");
    let (_root, source, existing) = source_and_existing();
    let copy = NewCopy {
        taken: Taken::Fail,
        cancellable: gio::Cancellable::new(),
        progress: None,
        names: NamePolicy::default(),
        left: None,
        leave_out: false,
        verify: false,
        record: None,
    };

    let copied = glib::MainContext::default().block_on(copy_unstaged(source, existing, copy));

    let error = copied.expect_err("a taken name");
    assert!(error.matches(gio::IOErrorEnum::Exists), "{error}");
}
