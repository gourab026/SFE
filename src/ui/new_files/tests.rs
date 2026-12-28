// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::gtk_test;

fn look(folder: &Path, names: &[&str]) {
    enter(folder);
    seen(folder, names.iter().map(OsStr::new));
}

#[test]
fn a_file_is_new_until_the_next_visit() {
    gtk_test(
        "ui::new_files::tests::a_file_is_new_until_the_next_visit",
        || {
            let folder = Path::new("/files");
            let (old, new) = (folder.join("old.pdf"), folder.join("new.pdf"));
            let restart = || {
                writer::settle();
                HUB.take();
            };
            let preferences = PreferenceManager::shared();
            preferences.set_new_file_dots(NewFileDots::Everywhere);
            look(folder, &["old.pdf"]);
            assert!(!is_new(&old), "nothing is new on the first visit");

            restart();
            look(folder, &["old.pdf", "new.pdf"]);
            assert!(is_new(&new) && !is_new(&old));
            enter(folder);
            assert!(is_new(&new), "coming right back is the same visit");

            restart();
            enter(folder);
            assert!(!is_new(&new));

            preferences.set_new_file_dots(NewFileDots::Downloads);
            assert!(!is_new(&folder.join("later.pdf")));
            forget();
            writer::settle();
            assert!(!path().exists());
        },
    );
}
