// SPDX-License-Identifier: MIT

use super::{change::repository, *};
use crate::services::git::Changer;

#[test]
fn history_is_read_in_pages_and_follows_a_renamed_file() {
    let repository = repository();
    let changer = Changer::open(&repository.top, None).expect("open");
    assert_eq!(changer.history(None, 0, 10), Ok(Vec::new()));
    let save = |subject: &str| {
        repository.git(&["add", "-A"]);
        repository.git(&["commit", "-q", "-m", subject]);
    };
    repository.write("old name", "1\n2\n3\n");
    save("first");
    repository.write("other", "x\n");
    save("second");
    repository.git(&["mv", "old name", "new\nname"]);
    save("third");

    let subjects = |file: Option<&Path>, skip, count| -> Vec<(String, Option<PathBuf>)> {
        let entries = changer.history(file, skip, count).expect("history");
        entries
            .into_iter()
            .map(|entry| (entry.subject, entry.path))
            .collect()
    };
    assert_eq!(
        subjects(None, 1, 1),
        [("second".to_owned(), None::<PathBuf>)]
    );
    assert_eq!(
        subjects(Some(Path::new("new\nname")), 0, 10),
        [
            ("third".to_owned(), Some(PathBuf::from("new\nname"))),
            ("first".to_owned(), Some(PathBuf::from("old name"))),
        ]
    );
    let newest = &changer.history(None, 0, 1).expect("history")[0];
    assert_eq!(newest.names, ["HEAD -> main"]);
    assert_eq!(newest.parents, [repository.git(&["rev-parse", "HEAD~1"])]);
}
