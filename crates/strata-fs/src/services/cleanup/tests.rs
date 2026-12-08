// SPDX-License-Identifier: MIT

use std::{
    fs::{self, File, FileTimes},
    os::unix::fs::symlink,
    path::Path,
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

use super::*;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

struct Fixture {
    _dir: tempfile::TempDir,
    roots: Roots,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("home");
    let home = dir.path().join("home");
    let roots = Roots {
        cache: home.join(".cache"),
        downloads: Some(home.join("Downloads")),
        trash: home.join(".local/share/Trash/files"),
        keep: vec![home.join(".cache/sfe")],
        home,
    };
    for folder in [
        &roots.cache,
        roots.downloads.as_ref().expect("downloads"),
        &roots.trash,
    ] {
        fs::create_dir_all(folder).expect("folder");
    }
    Fixture { _dir: dir, roots }
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().expect("parent")).expect("parent");
    fs::write(path, vec![7u8; bytes]).expect("file");
}

fn set_modified(path: &Path, when: SystemTime) {
    File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_times(FileTimes::new().set_modified(when)))
        .expect("times");
}

fn run(roots: &Roots, now: SystemTime) -> Report {
    scan(roots, now, &AtomicBool::new(false), &mut |_| {}).expect("report")
}

fn paths(report: &Report, kind: Kind) -> Vec<PathBuf> {
    report.of(kind).map(|item| item.path.clone()).collect()
}

#[test]
fn caches_and_thumbnails_are_listed_largest_first_without_sfes_own() {
    let fixture = fixture();
    let cache = &fixture.roots.cache;
    write(&cache.join("big/data.bin"), 3 << 20);
    write(&cache.join("medium/data.bin"), 2 << 20);
    write(&cache.join("tiny/data.bin"), 10);
    write(&cache.join("thumbnails/large/a.png"), 4096);
    write(&cache.join("sfe/fonts/font.ttf"), 5 << 20);
    let report = run(&fixture.roots, SystemTime::now());
    assert_eq!(
        paths(&report, Kind::AppCache),
        [cache.join("big"), cache.join("medium")],
        "small caches and SFE's own are left out"
    );
    assert_eq!(paths(&report, Kind::Thumbnails), [cache.join("thumbnails")]);
    let big = report.of(Kind::AppCache).next().expect("listed");
    assert!(big.size >= 3 << 20 && big.in_use && !big.at_least);
}

#[test]
fn links_are_never_followed_or_offered() {
    let fixture = fixture();
    let outside = fixture._dir.path().join("outside");
    write(&outside.join("precious.bin"), 4 << 20);
    symlink(&outside, fixture.roots.cache.join("link-to-outside")).expect("link");
    write(&fixture.roots.cache.join("app/data.bin"), 2 << 20);
    symlink(&outside, fixture.roots.cache.join("app/inner-link")).expect("inner link");
    let report = run(&fixture.roots, SystemTime::now());
    assert_eq!(
        paths(&report, Kind::AppCache),
        [fixture.roots.cache.join("app")]
    );
    let app = report.of(Kind::AppCache).next().expect("listed");
    assert!(app.size < 4 << 20, "the linked folder is not counted");
}

#[test]
fn only_finished_downloads_untouched_for_ninety_days_are_offered() {
    let fixture = fixture();
    let downloads = fixture.roots.downloads.clone().expect("downloads");
    let now = SystemTime::now() + 100 * DAY;
    for name in ["old.iso", "recent.pdf", ".hidden", "movie.mkv.part"] {
        write(&downloads.join(name), 1000);
    }
    set_modified(&downloads.join("recent.pdf"), now - DAY);
    write(&downloads.join("album/song.ogg"), 1000);
    let report = run(&fixture.roots, now);
    let listed = paths(&report, Kind::OldDownload);
    assert!(listed.contains(&downloads.join("old.iso")));
    assert!(listed.contains(&downloads.join("album")));
    assert!(!listed.contains(&downloads.join("recent.pdf")));
    assert!(!listed.contains(&downloads.join(".hidden")));
    assert!(!listed.contains(&downloads.join("movie.mkv.part")));

    let nothing_old = run(&fixture.roots, SystemTime::now());
    assert_eq!(nothing_old.of(Kind::OldDownload).count(), 0);
}

#[test]
fn a_folder_with_a_recent_file_inside_is_not_an_old_download() {
    let fixture = fixture();
    let downloads = fixture.roots.downloads.clone().expect("downloads");
    let start = SystemTime::now();
    write(&downloads.join("project/old.txt"), 10);
    write(&downloads.join("project/new.txt"), 10);
    // Change times can't be set back, so the inner file is moved forward instead.
    set_modified(&downloads.join("project/new.txt"), start + 50 * DAY);
    assert_eq!(
        run(&fixture.roots, start + 100 * DAY)
            .of(Kind::OldDownload)
            .count(),
        0,
        "the folder itself is old, but a file inside changed 50 days ago"
    );
    assert_eq!(
        run(&fixture.roots, start + 150 * DAY)
            .of(Kind::OldDownload)
            .count(),
        1
    );
}

#[test]
fn a_download_folder_that_could_not_be_read_to_the_end_is_not_offered() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = fixture();
    let downloads = fixture.roots.downloads.clone().expect("downloads");
    let locked = downloads.join("backup/locked");
    write(&locked.join("maybe-new.txt"), 10);
    write(&downloads.join("plain/old.txt"), 10);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("lock");
    let readable_anyway = fs::read_dir(&locked).is_ok();
    let report = run(&fixture.roots, SystemTime::now() + 100 * DAY);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("unlock");
    if readable_anyway {
        return; // Running as root: nothing is unreadable.
    }
    assert_eq!(paths(&report, Kind::OldDownload), [downloads.join("plain")]);
}

#[test]
fn roots_outside_home_or_behind_links_are_skipped() {
    let fixture = fixture();
    let elsewhere = fixture._dir.path().join("elsewhere");
    write(&elsewhere.join("app/data.bin"), 2 << 20);
    let mut roots = fixture.roots.clone();
    roots.cache = elsewhere.clone();
    let report = run(&roots, SystemTime::now());
    assert!(report.items.is_empty());
    assert_eq!(report.skipped, [Kind::Thumbnails, Kind::AppCache]);

    let linked = fixture.roots.home.join("Downloads-link");
    symlink(&elsewhere, &linked).expect("link");
    roots = fixture.roots.clone();
    roots.downloads = Some(linked);
    assert_eq!(run(&roots, SystemTime::now()).skipped, [Kind::OldDownload]);

    roots = fixture.roots.clone();
    roots.cache = roots.home.clone();
    assert_eq!(
        run(&roots, SystemTime::now()).skipped,
        [Kind::Thumbnails, Kind::AppCache],
        "the home folder itself is never a root"
    );
}

#[test]
fn the_trash_size_is_reported_and_its_items_are_not_offered() {
    let fixture = fixture();
    write(&fixture.roots.trash.join("old/report.pdf"), 64 * 1024);
    let report = run(&fixture.roots, SystemTime::now());
    assert!(report.trash_size >= 64 * 1024);
    assert!(report.items.is_empty());
}

#[test]
fn items_changed_since_the_scan_are_dropped_before_moving() {
    let fixture = fixture();
    let cache = &fixture.roots.cache;
    write(&cache.join("kept/data.bin"), 2 << 20);
    write(&cache.join("swapped/data.bin"), 2 << 20);
    write(&cache.join("gone/data.bin"), 2 << 20);
    let report = run(&fixture.roots, SystemTime::now());
    fs::rename(cache.join("swapped"), cache.join("moved")).expect("move");
    symlink(fixture._dir.path(), cache.join("swapped")).expect("replace with link");
    fs::remove_dir_all(cache.join("gone")).expect("remove");
    let chosen = [
        cache.join("kept"),
        cache.join("swapped"),
        cache.join("gone"),
    ];
    let (safe, dropped) = still_safe(&report.items, &chosen);
    assert_eq!(safe, [cache.join("kept")]);
    assert!(dropped);
    let (none, unknown) = still_safe(&report.items, &[cache.join("never-scanned")]);
    assert!(none.is_empty() && unknown);
}

#[test]
fn a_cancelled_scan_reports_nothing() {
    let fixture = fixture();
    write(&fixture.roots.cache.join("app/data.bin"), 2 << 20);
    let cancelled = AtomicBool::new(true);
    assert!(scan(&fixture.roots, SystemTime::now(), &cancelled, &mut |_| {}).is_none());
}
