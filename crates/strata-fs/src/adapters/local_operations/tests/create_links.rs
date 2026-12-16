// SPDX-License-Identifier: MIT

use super::*;
use crate::services::{CreateFileRequest, CreateLinksRequest};

fn run(
    start: impl FnOnce(Rc<dyn Fn(OperationEvent)>) -> crate::services::LoadHandle,
) -> OperationEvent {
    let _guard = ASYNC_MAIN_CONTEXT_DEFAULT.lock();
    let context = glib::MainContext::default();
    let _owner = context.acquire().expect("exclusive main context");
    let finished = Rc::new(RefCell::new(None));
    let received = finished.clone();
    let _load = start(Rc::new(move |event| {
        received.replace(Some(event));
    }));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while finished.borrow().is_none() {
        assert!(std::time::Instant::now() < deadline, "never finished");
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
    finished.take().expect("an event")
}

fn link(folder: &Path, targets: Vec<PathBuf>) -> (Vec<PathBuf>, Option<String>) {
    let request = CreateLinksRequest {
        id: OperationRequestId(1),
        parent: Location::local(folder),
        targets,
    };
    match run(|emit| LocalOperationProvider.create_links(request, emit)) {
        OperationEvent::LinksCreated { links, failure, .. } => (
            links
                .iter()
                .map(|link| link.native_path().expect("local link").to_path_buf())
                .collect(),
            failure,
        ),
        other => panic!("unexpected event: {other:?}"),
    }
}

fn from_template(folder: &Path, template: &Path) -> OperationEvent {
    let request = CreateFileRequest {
        id: OperationRequestId(1),
        parent: Location::local(folder),
        name: template
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned(),
        unique_name: true,
        template: Some(template.to_path_buf()),
    };
    run(|emit| LocalOperationProvider.create_file(request, emit))
}

#[test]
fn links_lead_to_their_items_and_never_replace_anything() {
    let fixture = tempfile::tempdir().expect("fixture");
    let folder = fixture.path();
    let (file, directory) = (folder.join("notes.txt"), folder.join("photos.2026"));
    fs::write(&file, b"keep").expect("file");
    fs::create_dir(&directory).expect("folder");
    fs::write(folder.join("Link to notes.txt"), b"mine").expect("taken name");

    let (links, failure) = link(
        folder,
        vec![file.clone(), directory.clone(), directory.clone()],
    );

    assert_eq!(failure, None);
    let expected = [
        ("Link to notes (1).txt", &file),
        ("Link to photos.2026", &directory),
        ("Link to photos.2026 (1)", &directory),
    ];
    assert_eq!(links, expected.map(|(name, _)| folder.join(name)));
    for (name, target) in expected {
        assert_eq!(&fs::read_link(folder.join(name)).expect("a link"), target);
    }
    assert_eq!(
        fs::read(folder.join("Link to notes.txt")).expect("existing file"),
        b"mine"
    );
}

#[test]
fn a_link_to_an_item_with_the_longest_name_still_fits() {
    let fixture = tempfile::tempdir().expect("fixture");
    let file = fixture.path().join(format!("{}.txt", "n".repeat(251)));
    fs::write(&file, b"").expect("file");

    let (links, failure) = link(fixture.path(), vec![file.clone()]);

    assert_eq!(failure, None);
    assert_eq!(fs::read_link(&links[0]).expect("a link"), file);
    assert_eq!(links[0].extension(), Some(OsStr::new("txt")));
}

#[test]
fn links_made_before_a_failure_are_reported_with_it() {
    let fixture = tempfile::tempdir().expect("fixture");
    let missing = fixture.path().join("gone");
    let (links, failure) = link(&missing, vec![fixture.path().join("a")]);
    assert!(links.is_empty());
    assert!(failure.expect("a reason").contains("“a”"));
}

#[test]
fn a_file_from_a_template_gets_its_contents_and_the_next_free_name() {
    let fixture = tempfile::tempdir().expect("fixture");
    let template = fixture.path().join("run.sh");
    fs::write(&template, b"#!/bin/sh\n").expect("template");
    fs::set_permissions(&template, fs::Permissions::from_mode(0o755)).expect("runnable");
    let folder = fixture.path().join("work");
    fs::create_dir(&folder).expect("folder");
    fs::write(folder.join("run.sh"), b"mine").expect("taken name");

    let event = from_template(&folder, &template);

    let made = folder.join("run (1).sh");
    assert!(
        matches!(&event, OperationEvent::EntryCreated { location, .. }
            if *location == Location::local(&made)),
        "{event:?}"
    );
    assert_eq!(fs::read(&made).expect("new file"), b"#!/bin/sh\n");
    assert_ne!(
        fs::metadata(&made).expect("new file").permissions().mode() & 0o100,
        0
    );
    assert_eq!(fs::read(folder.join("run.sh")).expect("existing"), b"mine");
}

#[test]
fn a_template_that_is_gone_leaves_nothing_behind() {
    let fixture = tempfile::tempdir().expect("fixture");
    let event = from_template(fixture.path(), Path::new("/nonexistent/letter.odt"));
    assert!(matches!(event, OperationEvent::Failed { .. }), "{event:?}");
    assert_eq!(fixture.path().read_dir().expect("folder").count(), 0);
}
