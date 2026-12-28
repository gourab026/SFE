// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::{Branch, Upstreamed};

fn look(upstream: Option<&str>, remotes: &[&str]) -> Look {
    let upstream = upstream.map(|name| Upstreamed {
        name: name.to_owned(),
        tracking: None,
    });
    Look {
        branch: Some("topic".to_owned()),
        branches: vec![Branch {
            name: "topic".to_owned(),
            id: String::new(),
            remote: false,
            current: true,
            upstream,
            changed: 0,
            subject: String::new(),
        }],
        remotes: remotes.iter().map(|remote| (*remote).to_owned()).collect(),
        ..Look::default()
    }
}

#[test]
fn the_place_of_a_push_is_named_as_git_names_it() {
    let known = look(Some("origin/work/topic"), &["origin", "fork"]);
    assert_eq!(place_of(&known, None), "origin/work/topic");
    assert_eq!(place_of(&known, Some("fork")), "fork/topic");
    assert_eq!(place_of(&look(None, &["origin"]), None), "origin/topic");
    assert_eq!(place_of(&look(None, &[]), None), "topic");
}
