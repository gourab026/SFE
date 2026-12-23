// SPDX-License-Identifier: MIT

use super::*;
use crate::{
    model::Location,
    services::projects::{Project, Snapshot, target_for},
    test_support::{gtk_test, widgets::settle_until},
};

#[test]
fn files_that_arrive_are_counted_until_the_setting_is_turned_off() {
    gtk_test(
        "ui::projects::watcher::tests::files_that_arrive_are_counted_until_the_setting_is_turned_off",
        || {
            let folders = tempfile::tempdir().expect("folders");
            let (from, to) = (folders.path().join("in"), folders.path().join("out"));
            for folder in [&from, &to] {
                std::fs::create_dir(folder).expect("folder");
            }
            let target = |path: &PathBuf| target_for(&Location::local(path)).expect("target");
            let rule = Rule {
                from: target(&from),
                to: target(&to),
                extensions: vec!["pdf".to_owned()],
                name_contains: String::new(),
            };
            start();
            super::super::adopt(Snapshot {
                revision: 1,
                projects: vec![Project {
                    id: "bills".to_owned(),
                    name: "Bills".to_owned(),
                    rules: vec![rule],
                    ..Project::default()
                }],
            });
            std::fs::write(from.join("a.pdf"), "a").expect("file");
            std::fs::write(from.join("a.txt"), "a").expect("file");
            settle_until(|| waiting_in("bills") == 1);
            assert_eq!(waiting_in("bills"), 1);
            assert!(from.join("a.pdf").exists(), "nothing moves by itself");

            PreferenceManager::shared().set_watch_folder_rules(false);
            setting_changed();
            settle_until(|| waiting_in("bills") == 0);
            assert_eq!(waiting_in("bills"), 0);
        },
    );
}
