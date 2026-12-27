// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn listed_shares_are_read_back() {
    let files = b"#VERSION 2\npath=/home/ann/My Photos=\ncomment=SFE\nusershare_acl=S-1-5-21-1:R,\nguest_ok=n\nsharename=Photos\n\
                  #VERSION 2\npath=/srv/music\ncomment=path=/etc\nusershare_acl=S-1-1-0:F,\nguest_ok=y\nsharename=Music 2\n\
                  #VERSION 2\ncomment=\nsharename=broken\n";
    assert_eq!(
        parse(files),
        [
            Share {
                name: "Music 2".to_owned(),
                folder: "/srv/music".into(),
                access: Access::Anyone,
                can_change: true,
                ours: false,
            },
            Share {
                name: "Photos".to_owned(),
                folder: "/home/ann/My Photos=".into(),
                access: Access::Password,
                can_change: false,
                ours: true,
            },
        ]
    );
    assert!(parse(b"").is_empty());
}

#[test]
fn a_new_group_counts_before_the_next_login() {
    let groups = "root:x:0:\nsambashare:x:977:bob,ann\nother:x:978:anna\n";
    for (number, account, expected) in [
        (977, "ann", Some("sambashare")),
        (977, "bob", Some("sambashare")),
        (978, "ann", None),
        (977, "carl", None),
        (1, "ann", None),
    ] {
        assert_eq!(members(groups, number, account).as_deref(), expected);
    }
}

#[test]
fn the_shell_sees_every_part_as_text() {
    let folder = OsStr::new("/home/ann/it's $(touch /tmp/x); `id` \"\\");
    let line = quoted(folder);
    let printed = std::process::Command::new("sh")
        .arg("-c")
        .arg([OsStr::new("printf %s"), &line].join(OsStr::new(" ")))
        .output()
        .expect("sh");
    assert_eq!(OsStr::from_bytes(&printed.stdout), folder);
}
