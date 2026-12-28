// SPDX-License-Identifier: MIT

use std::{cell::RefCell, io};

use super::{change::repository, *};
use crate::services::git::{ChangedFile, Changer, Denied};

struct Trash(RefCell<Vec<(PathBuf, String)>>);

impl Trash {
    fn take(&self, path: &Path) -> io::Result<()> {
        if path.ends_with("stuck") {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let text = fs::read_to_string(path)?;
        fs::remove_file(path)?;
        self.0.borrow_mut().push((path.to_owned(), text));
        Ok(())
    }
}

fn discard(repository: &Repository, files: &[ChangedFile]) -> (Result<(), Denied>, Vec<String>) {
    let changer = Changer::open(&repository.top, None).expect("open");
    let trash = Trash(RefCell::default());
    let result = changer.discard(files, |path| trash.take(path));
    let texts = trash.0.into_inner().into_iter().map(|(_, text)| text);
    (result, texts.collect())
}

fn listed(repository: &Repository) -> Vec<ChangedFile> {
    let changer = Changer::open(&repository.top, None).expect("open");
    changer.changes().expect("changes")
}

#[test]
fn every_change_is_undone_and_its_content_kept_in_the_trash() {
    let repository = repository();
    for name in ["edited", "gone", "old", "both"] {
        repository.write(name, &format!("{name}\n1\n2\n"));
    }
    repository.commit();
    repository.write("edited", "my edit\n");
    fs::remove_file(repository.top.join("gone")).expect("delete");
    repository.git(&["mv", "old", "renamed"]);
    repository.write("both", "ticked\n");
    repository.write("staged-new", "staged\n");
    repository.git(&["add", "both", "staged-new"]);
    repository.write("both", "ticked and edited\n");
    repository.write("new", "new\n");

    let (result, mut kept) = discard(&repository, &listed(&repository));
    assert_eq!(result, Ok(()));
    assert_eq!(listed(&repository), []);
    for name in ["edited", "gone", "old", "both"] {
        let text = fs::read_to_string(repository.top.join(name)).expect("back");
        assert_eq!(text, format!("{name}\n1\n2\n"));
    }
    kept.sort();
    assert_eq!(
        kept,
        [
            "my edit\n",
            "new\n",
            "old\n1\n2\n",
            "staged\n",
            "ticked and edited\n"
        ]
    );
}

#[test]
fn a_file_the_trash_does_not_take_stays_as_it_is() {
    let repository = repository();
    repository.write("a", "1\n");
    repository.write("stuck", "1\n");
    repository.commit();
    repository.write("a", "2\n");
    repository.write("stuck", "2\n");
    let (result, kept) = discard(&repository, &listed(&repository));
    assert_eq!(result, Err(Denied::NotInTrash("stuck".into())));
    assert_eq!(kept, ["2\n"]);
    let text = |name: &str| fs::read_to_string(repository.top.join(name)).expect("file");
    assert_eq!(
        (text("a"), text("stuck")),
        ("1\n".to_owned(), "2\n".to_owned())
    );
}

#[test]
fn a_change_the_user_did_not_see_is_not_thrown_away() {
    let repository = repository();
    repository.write("a", "1\n");
    repository.commit();
    repository.write("a", "2\n");
    let seen = listed(&repository);
    repository.git(&["add", "a"]);
    let (result, kept) = discard(&repository, &seen);
    assert_eq!((result, kept.len()), (Err(Denied::Moved), 0));
}

#[test]
fn a_ticked_file_is_discarded_before_the_first_commit() {
    let repository = repository();
    repository.write("a", "1\n");
    repository.git(&["add", "a"]);
    let (result, kept) = discard(&repository, &listed(&repository));
    assert_eq!(result, Ok(()));
    assert_eq!(kept, ["1\n"]);
    assert_eq!(listed(&repository), []);
}

#[test]
fn a_new_file_with_the_old_name_of_a_renamed_one_is_kept() {
    let repository = repository();
    repository.write("old", "1\n2\n3\n");
    repository.commit();
    repository.git(&["mv", "old", "renamed"]);
    repository.write("old", "precious\n");
    let mut files = listed(&repository);
    files.retain(|file| file.path == Path::new("renamed"));
    let (result, kept) = discard(&repository, &files);
    assert_eq!((result, &kept[..]), (Ok(()), &["1\n2\n3\n".to_owned()][..]));
    let text = fs::read_to_string(repository.top.join("old")).expect("file");
    assert_eq!(text, "precious\n");
    assert!(!repository.top.join("renamed").exists());
    assert_eq!(listed(&repository)[0].path, Path::new("old"));
}

#[test]
fn nothing_is_put_back_through_what_replaced_a_folder() {
    let repository = repository();
    fs::create_dir(repository.top.join("folder")).expect("folder");
    repository.write("folder/a", "1\n");
    repository.commit();
    let outside = repository.directory.path().join("outside");
    fs::rename(repository.top.join("folder"), &outside).expect("move");
    let place = repository.top.join("folder");
    let of_folder = || {
        let mut files = listed(&repository);
        files.retain(|file| file.path == Path::new("folder/a"));
        files
    };
    let refused = Err(Denied::WouldOverwrite(vec!["folder".into()]));

    std::os::unix::fs::symlink(&outside, &place).expect("link");
    let (result, kept) = discard(&repository, &of_folder());
    assert_eq!((&result, kept.len()), (&refused, 0));
    assert!(place.is_symlink() && outside.join("a").exists());

    fs::remove_file(&place).expect("remove");
    fs::write(&place, "precious\n").expect("file");
    let (result, kept) = discard(&repository, &of_folder());
    assert_eq!((&result, kept.len()), (&refused, 0));
    assert_eq!(fs::read_to_string(&place).expect("file"), "precious\n");

    let (result, kept) = discard(&repository, &listed(&repository));
    assert_eq!(
        (result, &kept[..]),
        (Ok(()), &["precious\n".to_owned()][..])
    );
    assert_eq!(listed(&repository), []);
}
