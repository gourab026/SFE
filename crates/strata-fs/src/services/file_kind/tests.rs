// SPDX-License-Identifier: MIT

use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0rest";
const PDF: &[u8] = b"%PDF-1.7\n";
const ELF: &[u8] = b"\x7FELF\x02\x01\x01";

fn windows_program() -> Vec<u8> {
    let mut bytes = vec![0; 0x90];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3C] = 0x80;
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes
}

fn zip_starting_with(name: &str, rest: &str) -> Vec<u8> {
    let mut bytes = b"PK\x03\x04".to_vec();
    bytes.resize(30, 0);
    bytes.extend_from_slice(name.as_bytes());
    bytes.extend_from_slice(rest.as_bytes());
    bytes
}

fn fitting(name: &str, bytes: &[u8]) -> Option<(Ending, String)> {
    mismatch(name, kind_of_bytes(bytes)?)
}

#[test]
fn a_name_is_compared_with_the_content() {
    let wrong = |name: &str| Some((Ending::Wrong, name.to_owned()));
    let missing = |name: &str| Some((Ending::Missing, name.to_owned()));
    let word = zip_starting_with("[Content_Types].xml", "word/document.xml");
    let epub = zip_starting_with("mimetype", "application/epub+zip");
    for (name, bytes, expected) in [
        ("photo.png", PNG, None),
        ("photo.JPEG", JPEG, None),
        ("photo.jpg", PNG, wrong("photo.png")),
        ("scan", PDF, missing("scan.pdf")),
        ("my.holiday.png", JPEG, wrong("my.holiday.jpg")),
        ("photo.bak", PNG, None),
        ("letter.docx", &word, None),
        ("letter.pdf", &word, wrong("letter.docx")),
        ("letter.zip", &word, None),
        ("book.zip", &epub, None),
        ("book", &epub, missing("book.epub")),
        ("tool", ELF, None),
        ("notes.txt", b"plain words", None),
    ] {
        assert_eq!(fitting(name, bytes), expected, "{name}");
    }
}

#[test]
fn text_that_begins_like_a_windows_program_is_not_one() {
    assert!(kind_of_bytes(&windows_program()).is_some_and(|kind| kind.program));
    assert_eq!(kind_of_bytes(b"MZ is how the letter began"), None);
    assert_eq!(kind_of_bytes(&[b'M'; 3]), None);
}

#[test]
fn a_program_that_looks_like_a_document_is_noticed() {
    let windows = windows_program();
    for (name, bytes, expected) in [
        (
            "invoice.pdf.exe",
            windows.as_slice(),
            Some(Disguise::DoubleEnding),
        ),
        (
            "invoice.pdf      .exe",
            &windows,
            Some(Disguise::DoubleEnding),
        ),
        (
            "invoice\u{202E}fdp.exe",
            &windows,
            Some(Disguise::TurnedName),
        ),
        ("invoice.pdf", ELF, Some(Disguise::ProgramInside)),
        (
            "report.pdf.desktop",
            b"[Desktop Entry]",
            Some(Disguise::DoubleEnding),
        ),
        ("setup.exe", &windows, None),
        ("tool", ELF, None),
        ("invoice.pdf", PDF, None),
        ("letter\u{202E}.pdf", PDF, None),
        ("backup.pdf.zip", b"PK\x03\x04", None),
    ] {
        assert_eq!(disguise(name, kind_of_bytes(bytes)), expected, "{name}");
    }
}

#[test]
fn a_folder_is_checked_without_links_or_hidden_items() {
    let folder = tempfile::tempdir().expect("folder");
    let write = |name: &str, bytes: &[u8]| {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        fs::write(path, bytes).expect("file");
    };
    write("photo.jpg", PNG);
    write("inside/scan", PDF);
    write("right.png", PNG);
    write(".hidden/photo.jpg", PNG);
    write("empty.jpg", b"");
    write("invoice.pdf", ELF);
    write("inside/report.pdf.desktop", b"[Desktop Entry]");
    write("tool", ELF);
    std::os::unix::fs::symlink(
        folder.path().join("photo.jpg"),
        folder.path().join("link.jpg"),
    )
    .expect("link");
    let report = scan(folder.path(), &AtomicBool::new(false), &mut |_| {}).expect("report");
    let names: Vec<_> = report
        .found
        .iter()
        .map(|found| found.fitting_name.as_str())
        .collect();
    assert_eq!(names, ["scan.pdf", "photo.png"]);
    let disguised: Vec<_> = report
        .disguised
        .iter()
        .map(|(path, disguise)| (path.strip_prefix(&folder).expect("inside"), *disguise))
        .collect();
    assert_eq!(
        disguised,
        [
            (
                Path::new("inside/report.pdf.desktop"),
                Disguise::DoubleEnding
            ),
            (Path::new("invoice.pdf"), Disguise::ProgramInside),
        ]
    );
    assert_eq!(report.unreadable, 0);
    assert!(scan(folder.path(), &AtomicBool::new(true), &mut |_| {}).is_none());
}

#[test]
fn a_fitting_name_is_given_only_once() {
    let folder = tempfile::tempdir().expect("folder");
    for (name, bytes) in [
        ("a.jpg", PNG),
        ("b.gif", PNG),
        ("b.jpg", PNG),
        ("c.jpg", PNG),
        ("c.png", PNG),
    ] {
        fs::write(folder.path().join(name), bytes).expect("file");
    }
    let report = scan(folder.path(), &AtomicBool::new(false), &mut |_| {}).expect("report");
    let taken: Vec<_> = report.found.iter().map(|found| found.taken).collect();
    assert_eq!(taken, [false, false, true, true]);
}
