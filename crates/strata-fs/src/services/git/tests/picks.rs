// SPDX-License-Identifier: MIT

use super::*;

fn with(old: &str, new: &str) -> (Repository, Changer) {
    let repository = change::repository();
    repository.write("f", old);
    repository.commit();
    repository.write("f", new);
    let changer = Changer::open(&repository.top, None).expect("open");
    (repository, changer)
}

fn file(changer: &Changer) -> ChangedFile {
    changer.changes().expect("changes").remove(0)
}

fn next_commit_has(repository: &Repository) -> String {
    let output = repository.try_git(&["show", ":f"]);
    String::from_utf8(output.stdout).expect("text")
}

/// Small numbers that look random and are the same in every run.
fn numbers(mut seed: u32) -> impl FnMut(u32) -> u32 {
    move |below| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % below
    }
}

#[test]
fn shown_ticks_always_match_what_the_next_commit_takes() {
    let mut random = numbers(7);
    let text = |random: &mut dyn FnMut(u32) -> u32| -> String {
        // Few different lines, so many of them are equal.
        let lines = (0..random(9)).map(|_| ["}\n", "a\n", "b\n"][random(3) as usize]);
        lines.collect()
    };
    for round in 0..40 {
        let (old, new) = (text(&mut random), text(&mut random));
        if old == new {
            continue;
        }
        let (repository, changer) = with(&old, &new);
        let shown = changer.picks(&file(&changer), None).expect("picks");
        assert_eq!(shown.ticked, Some(vec![false; shown.diff.choices()]));
        let ticks: Vec<bool> = (0..shown.diff.choices()).map(|_| random(2) == 1).collect();
        changer.pick(&file(&changer), &shown, &ticks).expect("pick");
        let after = changer.picks(&file(&changer), Some(&ticks)).expect("picks");
        assert_eq!(after.ticked, Some(ticks), "{round}: {old:?} to {new:?}");
        let found = changer.picks(&file(&changer), None).expect("picks");
        let ticked = found.ticked.expect("ticks are found without help");
        let taken = found.diff.build(old.as_bytes(), |number| ticked[number]);
        assert_eq!(
            taken.as_deref(),
            Some(next_commit_has(&repository).as_bytes()),
            "{round}: {old:?} to {new:?}"
        );
    }
}

#[test]
fn an_earlier_ticked_version_is_not_passed_off_as_the_present_one() {
    let (repository, changer) = with("one\n", "two\n");
    repository.git(&["add", "f"]);
    repository.write("f", "three\n");
    let shown = changer.picks(&file(&changer), None).expect("picks");
    assert_eq!(shown.ticked, None);
    changer
        .pick(&file(&changer), &shown, &[true, true])
        .expect("pick");
    assert_eq!(next_commit_has(&repository), "three\n");
}

#[test]
fn a_discarded_block_leaves_the_file_and_the_next_commit() {
    let (repository, changer) = with("1\n2\n3\n", "ONE\n2\nTHREE\n");
    let seen = changer.picks(&file(&changer), None).expect("picks");
    changer
        .pick(&file(&changer), &seen, &[true, true, true, false])
        .expect("pick");
    let seen = changer.picks(&file(&changer), None).expect("picks");
    let trashed = repository.directory.path().join("trashed");
    let to_trash = |path: &Path| fs::rename(path, &trashed);
    changer
        .discard_lines(
            &file(&changer),
            &seen,
            &[false, false, true, true],
            to_trash,
        )
        .expect("discard");
    let read = |path: &Path| fs::read_to_string(path).expect("file");
    assert_eq!(read(&repository.top.join("f")), "ONE\n2\n3\n");
    assert_eq!(read(&trashed), "ONE\n2\nTHREE\n");
    assert_eq!(next_commit_has(&repository), "ONE\n2\n3\n");
}

#[test]
fn a_discarded_block_keeps_the_files_own_line_endings() {
    let repository = change::repository();
    repository.write(".gitattributes", "f text eol=crlf\n");
    repository.write("f", "1\r\n2\r\n");
    repository.commit();
    repository.write("f", "1\r\n2\r\n3\r\n4\r\n");
    let changer = Changer::open(&repository.top, None).expect("open");
    let seen = changer.picks(&file(&changer), None).expect("picks");
    changer
        .discard_lines(&file(&changer), &seen, &[true, false], |path| {
            fs::remove_file(path)
        })
        .expect("discard");
    let text = fs::read_to_string(repository.top.join("f")).expect("file");
    assert_eq!(text, "1\r\n2\r\n4\r\n");
}

#[test]
fn a_block_is_not_discarded_through_a_link() {
    let repository = change::repository();
    let (folder, outside) = (
        repository.top.join("folder"),
        repository.directory.path().join("outside"),
    );
    fs::create_dir(&folder).expect("folder");
    repository.write("folder/a", "1\n");
    repository.commit();
    fs::rename(&folder, &outside).expect("move");
    std::os::unix::fs::symlink(&outside, &folder).expect("link");
    let changer = Changer::open(&repository.top, None).expect("open");
    let file = changer
        .changed_file(Path::new("folder/a"))
        .expect("deleted file");
    let seen = changer.picks(&file, None).expect("picks");
    let result = changer.discard_lines(&file, &seen, &[true], |_| {
        panic!("nothing goes to the Trash")
    });
    assert_eq!(result, Err(Denied::WouldOverwrite(vec!["folder".into()])));
    let text = fs::read_to_string(outside.join("a")).expect("file");
    assert_eq!(text, "1\n");
}

#[test]
fn gained_and_lost_lines_are_counted_for_every_file() {
    let repository = change::repository();
    repository.write("changed", "1\n2\n3\n");
    repository.write("old name", "1\n2\n3\n4\n5\n");
    repository.commit();
    repository.write("changed", "1\nTWO\n3\n4\n");
    repository.git(&["mv", "old name", "new\nname"]);
    repository.write("fresh", "1\n2");
    repository.write("picture", "\0\n");
    let changer = Changer::open(&repository.top, None).expect("open");
    let files = changer.changes().expect("changes");
    let counts = changer.counts(&files).expect("counts");
    let count = |name: &str| {
        let count = counts.get(Path::new(name))?;
        Some((count.added, count.removed))
    };
    assert_eq!(count("changed"), Some((2, 1)));
    assert_eq!(count("new\nname"), Some((0, 0)));
    assert_eq!(count("fresh"), Some((2, 0)));
    assert_eq!(count("picture"), None);
}

#[test]
fn a_huge_untouched_file_has_nothing_ticked() {
    let old = "}\n".repeat(600_000);
    let (repository, changer) = with(&old, &format!("{old}}}\n"));
    let picks = || changer.picks(&file(&changer), None).expect("picks").ticked;
    assert_eq!(picks(), Some(vec![false]));
    repository.git(&["add", "f"]);
    assert_eq!(picks(), Some(vec![true]));
}

#[test]
fn reading_leaves_the_index_as_it_is() {
    let (repository, changer) = with("1\n", "2\n");
    repository.write("same", "1\n");
    repository.git(&["add", "same"]);
    let index = repository.top.join(".git/index");
    let before = fs::read(&index).expect("index");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    let same = fs::File::options()
        .write(true)
        .open(repository.top.join("same"))
        .expect("open");
    same.set_modified(later).expect("time");
    let files = changer.changes().expect("changes");
    changer.counts(&files).expect("counts");
    for file in &files {
        changer.picks(file, None).expect("picks");
    }
    assert!(fs::read(&index).expect("index") == before);
}

#[test]
fn lines_of_a_new_file_are_ticked_one_after_another() {
    let repository = change::repository();
    repository.write("other", "1\n");
    repository.commit();
    repository.write("f", "1\n2\n3\n");
    let changer = Changer::open(&repository.top, None).expect("open");
    let mut seen = changer.picks(&file(&changer), None).expect("picks");
    let mut pick = |ticks: [bool; 3]| {
        changer
            .pick_at(Path::new("f"), &seen, &ticks)
            .expect("pick");
        seen.ticked = Some(ticks.to_vec());
    };
    for (ticks, taken) in [
        ([true, false, false], "1\n"),
        ([true, false, true], "1\n3\n"),
        ([false, false, true], "3\n"),
        ([true, true, true], "1\n2\n3\n"),
    ] {
        pick(ticks);
        assert_eq!(next_commit_has(&repository), taken);
    }
    pick([false; 3]);
    pick([false, true, false]);
    assert_eq!(next_commit_has(&repository), "2\n");
}
