// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::{Branch, Upstreamed};

#[test]
fn what_comes_in_is_named_after_its_branch() {
    let branch = |name: &str, id: &str| Branch {
        name: name.to_owned(),
        id: id.to_owned(),
        remote: true,
        current: false,
        upstream: None,
        changed: 0,
        subject: String::new(),
    };
    let mut main = branch("main", "1111111111");
    main.remote = false;
    main.current = true;
    main.upstream = Some(Upstreamed {
        name: "origin/main".to_owned(),
        tracking: None,
    });
    let look = Look {
        branches: vec![
            main,
            branch("copy", "2222222222"),
            branch("origin/main", "2222222222"),
            branch("csv", "3333333333"),
        ],
        ..Look::default()
    };
    assert_eq!(name_of(&look, "2222222222"), "origin/main");
    assert_eq!(name_of(&look, "3333333333"), "csv");
    assert_eq!(name_of(&look, "4444444444"), "4444444");
}
