// SPDX-License-Identifier: MIT

use std::collections::BTreeSet;

use super::{change::repository, *};
use crate::services::git::{Change, ChangedFile, Changer, Denied, Side};

fn open(repository: &Repository) -> Changer {
    Changer::open(&repository.top, None).expect("open")
}

fn committed(files: &[(&str, &str)]) -> Repository {
    let repository = repository();
    for (name, text) in files {
        repository.write(name, text);
    }
    repository.commit();
    repository
}

/// Unlike `Repository::git`, keeps the line breaks at the end.
fn next_commit_has(repository: &Repository, name: &str) -> String {
    let output = repository.try_git(&["show", &format!(":{name}")]);
    String::from_utf8(output.stdout).expect("text")
}

fn states(changer: &Changer) -> Vec<(String, Option<Change>, Option<Change>)> {
    let files = changer.changes().expect("changes");
    files
        .into_iter()
        .map(|file| {
            let name = file.path.to_string_lossy().into_owned();
            (name, file.ticked, file.unticked)
        })
        .collect()
}

#[test]
fn every_kind_of_change_is_listed_with_its_ticks() {
    let repository = committed(&[("a", "1\n2\n3\n"), ("b", "b\n"), ("c", "c\n"), ("d", "d\n")]);
    repository.git(&["mv", "a", "moved"]);
    fs::remove_file(repository.top.join("b")).expect("delete");
    repository.write("c", "ticked\n");
    repository.git(&["add", "c"]);
    repository.write("c", "ticked and edited\n");
    repository.write("new\nline", "x");
    let changer = open(&repository);
    let expected = [
        ("b", None, Some(Change::Deleted)),
        ("c", Some(Change::Modified), Some(Change::Modified)),
        ("moved", Some(Change::Renamed), None),
        ("new\nline", None, Some(Change::New)),
    ]
    .map(|(name, ticked, unticked)| (name.to_owned(), ticked, unticked));
    assert_eq!(states(&changer), expected);
    let files = changer.changes().expect("changes");
    let from = |file: &ChangedFile| file.from.clone();
    assert_eq!(files.iter().find_map(from), Some(PathBuf::from("a")));
}

#[test]
fn whole_files_are_ticked_and_unticked_also_before_the_first_commit() {
    for first in [true, false] {
        let repository = if first {
            repository()
        } else {
            committed(&[("other", "x\n")])
        };
        for name in ["*", "a", "new\nline"] {
            repository.write(name, "1\n");
        }
        let changer = open(&repository);
        let new = |ticked: &[&str]| {
            ["*", "a", "new\nline"].map(|name| {
                let on = ticked.contains(&name);
                let state = |on: bool| on.then_some(Change::New);
                (name.to_owned(), state(on), state(!on))
            })
        };
        let sorted = |changer: &Changer| {
            let mut states = states(changer);
            states.sort_by(|a, b| a.0.cmp(&b.0));
            states
        };
        changer
            .tick(&[Path::new("*"), Path::new("new\nline")])
            .expect("tick");
        assert_eq!(sorted(&changer), new(&["*", "new\nline"]));
        changer.untick(&[Path::new("*")]).expect("untick");
        assert_eq!(sorted(&changer), new(&["new\nline"]));
        changer.tick(&[]).expect("nothing");
        assert_eq!(sorted(&changer), new(&["new\nline"]));
    }
}

#[test]
fn chosen_lines_are_ticked_and_unticked() {
    // Old content, new content, ticked line numbers, what the next commit then has.
    let cases: &[(&str, &str, &[usize], &str)] = &[
        (
            "one\ntwo\nthree\n",
            "ONE\ntwo\nTHREE\n",
            &[0, 1],
            "ONE\ntwo\nthree\n",
        ),
        (
            "one\ntwo\nthree\n",
            "ONE\ntwo\nTHREE\n",
            &[3],
            "one\ntwo\nthree\nTHREE\n",
        ),
        ("four", "four\nfive", &[1, 2], "four\nfour\nfive"),
        ("four", "four\nfive", &[0, 1], "four\n"),
        ("a\r\nb\r\n", "a\r\nB\r\nc\r\n", &[0, 1], "a\r\nB\r\n"),
        (
            "-- x\n@@ -1 +1 @@\n",
            "++ y\n@@ -1 +1 @@\n",
            &[1],
            "-- x\n++ y\n@@ -1 +1 @@\n",
        ),
    ];
    for &(old, new, chosen, expected) in cases {
        let repository = committed(&[("f", old)]);
        repository.write("f", new);
        let changer = open(&repository);
        let path = Path::new("f");
        let diff = changer.diff(path, Side::Unticked).expect("diff");
        let lines: BTreeSet<usize> = chosen.iter().copied().collect();
        changer
            .move_lines(path, Side::Unticked, &diff, &lines)
            .expect("tick");
        assert_eq!(next_commit_has(&repository, "f"), expected, "{old:?}");
        assert_eq!(
            fs::read_to_string(repository.top.join("f")).expect("file"),
            new
        );

        changer.tick(&[path]).expect("tick all");
        let diff = changer.diff(path, Side::Ticked).expect("diff");
        let others = (0..diff.choices()).filter(|number| !lines.contains(number));
        changer
            .move_lines(path, Side::Ticked, &diff, &others.collect())
            .expect("untick");
        assert_eq!(next_commit_has(&repository, "f"), expected, "{old:?}");
    }
}

#[test]
fn part_of_a_new_file_is_ticked_with_the_conversions_git_makes() {
    let repository = committed(&[(".gitattributes", "*.txt text eol=crlf\n")]);
    repository.write("n.txt", "one\r\ntwo\r\n");
    let changer = open(&repository);
    let path = Path::new("n.txt");
    let diff = changer.diff(path, Side::Unticked).expect("diff");
    assert_eq!(diff.choices(), 2);
    changer
        .move_lines(path, Side::Unticked, &diff, &BTreeSet::from([0]))
        .expect("tick");
    assert_eq!(next_commit_has(&repository, "n.txt"), "one\n");
}

#[test]
fn lines_of_a_file_that_changed_since_are_not_ticked() {
    let repository = committed(&[("f", "one\ntwo\n")]);
    repository.write("f", "ONE\ntwo\n");
    let changer = open(&repository);
    let path = Path::new("f");
    let diff = changer.diff(path, Side::Unticked).expect("diff");
    repository.write("f", "ONE\nTWO\n");
    assert_eq!(
        changer.move_lines(path, Side::Unticked, &diff, &BTreeSet::from([0])),
        Err(Denied::Moved)
    );
    assert_eq!(next_commit_has(&repository, "f"), "one\ntwo\n");
}

#[test]
fn a_conflict_and_another_repository_are_not_ticked() {
    let repository = committed(&[("f", "one\n")]);
    repository.git(&["switch", "-q", "-c", "other"]);
    repository.write("f", "other\n");
    repository.commit();
    repository.git(&["switch", "-q", "main"]);
    repository.write("f", "main\n");
    repository.commit();
    assert!(
        !repository
            .try_git(&["merge", "-q", "other"])
            .status
            .success()
    );
    fs::create_dir_all(repository.top.join("new/deep")).expect("folders");
    for place in ["inner", "new/deep/inner"] {
        repository.git(&["init", "-q", place]);
    }
    let changer = open(&repository);
    let files = changer.changes().expect("changes");
    assert!(files.iter().any(|file| file.conflict));
    for (path, denied) in [
        ("f", Denied::Conflict),
        ("inner/", Denied::OtherRepository),
        ("new/", Denied::OtherRepository),
    ] {
        assert_eq!(changer.tick(&[Path::new(path)]), Err(denied));
    }
}
