// SPDX-License-Identifier: MIT

use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::*;

fn request(device: &Path, save_in: &Path) -> Request {
    Request {
        device: device.to_path_buf(),
        mounted_at: None,
        save_in: save_in.to_path_buf(),
        folder_name: "Recovered files".into(),
        kinds: Kinds::Media,
        scan: Scan::Deleted,
    }
}

fn arguments(command: &Command) -> Vec<String> {
    command
        .get_args()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn photorec_runs_as_this_user_without_privileges() {
    let tools = Tools {
        pkexec: "/usr/bin/pkexec".into(),
        setpriv: "/usr/bin/setpriv".into(),
        photorec: "/usr/bin/photorec".into(),
    };
    let device = Device {
        path: "/dev/sdz1".into(),
        number: 1,
        group: 6,
    };
    let folder = Path::new("/home/me/a, b; $(c)/Recovered files");
    let command = command(&tools, &device, folder, &request(&device.path, folder));
    let user = rustix::process::getuid().as_raw();
    assert_eq!(command.get_program(), "/usr/bin/pkexec");
    assert_eq!(
        arguments(&command),
        [
            "--disable-internal-agent",
            "/usr/bin/setpriv",
            &format!("--reuid={user}"),
            "--regid=6",
            "--clear-groups",
            "--no-new-privs",
            "--inh-caps=-all",
            "--bounding-set=-all",
            "--",
            "/usr/bin/photorec",
            "/d",
            "/home/me/a, b; $(c)/Recovered files/files",
            "/cmd",
            "/dev/sdz1",
            &photorec_steps(Kinds::Media, Scan::Deleted),
        ]
    );
}

#[test]
fn steps_choose_the_formats_and_the_space_to_search() {
    assert_eq!(
        photorec_steps(Kinds::Documents, Scan::Deleted),
        "partition_none,fileopt,everything,disable,pdf,enable,doc,enable,zip,enable,rtf,enable,\
         txt,enable,freespace,search"
    );
    assert_eq!(
        photorec_steps(Kinds::Everything, Scan::WholeDrive),
        "partition_none,fileopt,everything,enable,wholespace,search"
    );
}

#[test]
fn only_block_devices_are_drives() {
    let folder = tempfile::tempdir().expect("fixture");
    let image = folder.path().join("disk.img");
    std::fs::write(&image, b"image").expect("image");
    for path in [
        image.as_path(),
        Path::new("/dev/null"),
        Path::new("/dev/nope"),
    ] {
        assert_eq!(
            Device::open(path),
            Err(RecoveryError::NotADrive),
            "{path:?}"
        );
    }
    assert!(may_recover_from(Path::new("/dev/sda1")));
    assert!(!may_recover_from(Path::new("/dev/bus/usb/001/004")));
    assert!(!may_recover_from(Path::new("/home/me/disk.img")));
}

#[test]
fn saving_on_the_drive_being_searched_is_refused() {
    let folder = tempfile::tempdir().expect("fixture");
    let inside = folder.path().join("inside");
    std::fs::create_dir(&inside).expect("folder");
    let mut device = Device {
        path: "/dev/sdz1".into(),
        number: folder.path().metadata().expect("metadata").dev(),
        group: 6,
    };
    let mut request = request(&device.path, &inside);
    assert_eq!(
        check_save_folder(&request, &device),
        Err(RecoveryError::SameDrive)
    );
    device.number = u64::MAX;
    request.mounted_at = Some(folder.path().to_path_buf());
    assert_eq!(
        check_save_folder(&request, &device),
        Err(RecoveryError::SameDrive)
    );
}

#[test]
fn a_taken_folder_name_is_numbered_and_private() {
    let parent = tempfile::tempdir().expect("fixture");
    let first = make_folder(parent.path(), "Recovered files").expect("first");
    let second = make_folder(parent.path(), "Recovered files").expect("second");
    assert_eq!(first, parent.path().join("Recovered files"));
    assert_eq!(second, parent.path().join("Recovered files 2"));
    let mode = second.metadata().expect("metadata").permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn files_are_counted_across_parts_without_the_report() {
    let folder = tempfile::tempdir().expect("fixture");
    let add = |part: u32, names: &[&str]| {
        let part = folder.path().join(format!("files.{part}"));
        std::fs::create_dir_all(&part).expect("part");
        for name in names {
            std::fs::write(part.join(name), b"").expect("file");
        }
    };
    let mut found = Found::default();
    assert_eq!(found.count(folder.path()), 0);
    add(1, &["report.xml", "a.jpg", "b.jpg"]);
    assert_eq!(found.count(folder.path()), 2);
    add(2, &["c.jpg"]);
    assert_eq!(found.count(folder.path()), 3);
    add(2, &["d.jpg"]);
    assert_eq!(found.count(folder.path()), 4);
}

#[test]
fn problems_photorec_only_prints_are_reported() {
    assert_eq!(
        reported_problem(b"PhotoRec 7.2\r\nUnable to open file or device /dev/sdz1: No medium\n"),
        Some("Unable to open file or device /dev/sdz1: No medium".into())
    );
    assert_eq!(reported_problem(b"PhotoRec 7.2\nDisk /dev/sdz1\n"), None);
}

/// Stands in for a started scan: `sh` named as PhotoRec runs the script.
fn running(folder: &Path, script: &str) -> Recovery {
    let shell = folder.join("photorec");
    // A copy could still be open for writing in a sibling test's fork, so exec fails with ETXTBSY.
    std::os::unix::fs::symlink("/bin/sh", &shell).expect("shell");
    let output_folder = folder.join("Recovered files");
    std::fs::create_dir(&output_folder).expect("folder");
    let mut child = Command::new(&shell)
        .args(["-c", script])
        .current_dir(&output_folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .expect("child");
    let output = Arc::default();
    keep_output(child.stdout.take().expect("output"), &output);
    Recovery {
        folder: output_folder,
        sectors: None,
        read_before: 0,
        size: 0,
        output,
        watch: Mutex::new(Watch {
            child,
            found: Found::default(),
            ending: None,
            latest: Progress::default(),
            moved: Instant::now(),
        }),
    }
}

fn settled(recovery: &Recovery) -> Status {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match recovery.poll() {
            Status::Asking | Status::Running(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            status => return status,
        }
    }
}

#[test]
fn a_finished_scan_reports_its_files() {
    let folder = tempfile::tempdir().expect("fixture");
    let recovery = running(folder.path(), "mkdir files.1; : > files.1/a.jpg");
    assert_eq!(settled(&recovery), Status::Done(Ending::Finished, 1));
    assert!(recovery.folder().join("files.1/a.jpg").exists());
}

#[test]
fn a_scan_that_found_nothing_leaves_no_folder() {
    let folder = tempfile::tempdir().expect("fixture");
    let recovery = running(folder.path(), "mkdir files.1; : > files.1/report.xml");
    assert_eq!(settled(&recovery), Status::Done(Ending::Finished, 0));
    assert!(!recovery.folder().exists());
}

#[test]
fn stopping_ends_a_scan_that_ignores_signals_and_keeps_its_files() {
    let folder = tempfile::tempdir().expect("fixture");
    let recovery = running(
        folder.path(),
        "trap '' TERM; mkdir files.1; : > files.1/a.jpg; while :; do sleep 0.05; done",
    );
    let kept: PathBuf = recovery.folder().join("files.1/a.jpg");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !kept.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    recovery.stop();
    assert_eq!(settled(&recovery), Status::Done(Ending::Stopped, 1));
    assert!(kept.exists());
}

#[test]
fn a_dismissed_administrator_dialog_is_told_apart() {
    for (code, error) in [
        (DISMISSED, RecoveryError::Dismissed),
        (NOT_AUTHORIZED, RecoveryError::NotAuthorized),
    ] {
        let folder = tempfile::tempdir().expect("fixture");
        let recovery = running(folder.path(), &format!("exit {code}"));
        assert_eq!(settled(&recovery), Status::Failed(error));
        assert!(!recovery.folder().exists());
    }
}
