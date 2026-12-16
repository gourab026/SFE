// SPDX-License-Identifier: MIT

use gio::prelude::CancellableExt;
use std::{
    ffi::{OsStr, OsString},
    io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    rc::Rc,
};

use super::{
    mount_profile::folder_name_limit,
    names::{
        fix::{fit, split_extension},
        with_number,
    },
    operation_handle,
    placement::NUMBERED_NAME_ATTEMPTS,
    release::{self, ActiveOperation},
    run_blocking,
};
use crate::{
    adapters::{gio_file_for_location, volume::NameLimit},
    model::Location,
    services::{CreateLinksRequest, LoadHandle, OperationEvent, io_error_detail},
};

struct Links {
    made: Vec<PathBuf>,
    failure: Option<String>,
}

pub(super) fn start(request: CreateLinksRequest, emit: Rc<dyn Fn(OperationEvent)>) -> LoadHandle {
    let CreateLinksRequest {
        id,
        parent,
        targets,
    } = request;
    let cancellable = gio::Cancellable::new();
    let stopped = cancellable.clone();
    let _task = glib::MainContext::default().spawn_local(async move {
        let _operation = ActiveOperation::begin(release::natives([&parent]));
        let Some(folder) = parent.native_path().map(Path::to_path_buf) else {
            return;
        };
        let limit = folder_name_limit(&gio_file_for_location(&parent)).await;
        let links = run_blocking(move || Ok(make_links(&folder, &targets, limit, &stopped))).await;
        let links = links.unwrap_or_else(|error| Links {
            made: Vec::new(),
            failure: Some(error.message().to_owned()),
        });
        emit(OperationEvent::LinksCreated {
            request_id: id,
            links: links.made.into_iter().map(Location::local).collect(),
            failure: links.failure,
        });
    });
    operation_handle(cancellable)
}

fn make_links(
    folder: &Path,
    targets: &[PathBuf],
    limit: NameLimit,
    stopped: &gio::Cancellable,
) -> Links {
    let mut links = Links {
        made: Vec::new(),
        failure: None,
    };
    for target in targets {
        if stopped.is_cancelled() {
            break;
        }
        match make_link(folder, target, limit) {
            Ok(link) => links.made.push(link),
            Err(error) => {
                links.failure = Some(failure(target, &error));
                break;
            }
        }
    }
    links
}

fn make_link(folder: &Path, target: &Path, limit: NameLimit) -> io::Result<PathBuf> {
    let directory = target.is_dir();
    let name = link_name(target, directory, limit);
    for number in 0..=NUMBERED_NAME_ATTEMPTS {
        let link = folder.join(if number == 0 {
            name.clone()
        } else {
            with_number(&name, number, directory, limit)
        });
        match symlink(target, &link) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => return result.map(|()| link),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn link_name(target: &Path, directory: bool, limit: NameLimit) -> OsString {
    let name = target
        .file_name()
        .unwrap_or(OsStr::new("/"))
        .to_string_lossy()
        .replace('/', "root");
    let link = rust_i18n::t!("Link to %{name}", name = name).into_owned();
    let (stem, extension) = split_extension(OsStr::new(&link), directory);
    fit(stem, "", extension, limit, directory)
}

fn failure(target: &Path, error: &io::Error) -> String {
    let name = target
        .file_name()
        .unwrap_or(target.as_os_str())
        .to_string_lossy();
    if matches!(
        error.raw_os_error(),
        Some(libc::EPERM | libc::EOPNOTSUPP | libc::ENOSYS)
    ) {
        return rust_i18n::t!(
            "Could not create a link to “%{name}”: this drive can’t store links",
            name = name
        )
        .into_owned();
    }
    rust_i18n::t!(
        "Could not create a link to “%{name}”: %{error}",
        name = name,
        error = io_error_detail(error)
    )
    .into_owned()
}
