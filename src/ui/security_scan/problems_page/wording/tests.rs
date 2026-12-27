// SPDX-License-Identifier: MIT

use super::*;

const PACKAGE: &str = "Package: handlebars\nInstalled Version: 4.7.9\nVulnerability CVE-2026-1\nSeverity: CRITICAL\nFixed Version: 4.7.10\nLink: [CVE-2026-1](https://avd.aquasec.com/nvd/cve-2026-1)";

#[test]
fn a_package_is_read_from_its_message() {
    assert_eq!(
        Package::read(PACKAGE),
        Some(Package {
            name: "handlebars",
            installed: Some("4.7.9"),
            fixed: Some("4.7.10"),
            advisory: Some(Advisory {
                id: "CVE-2026-1",
                address: "https://avd.aquasec.com/nvd/cve-2026-1",
            }),
        })
    );
    let bare = Package::read("Package: tar\nFixed Version:").expect("package");
    assert_eq!((bare.fixed, bare.advisory), (None, None));
    assert_eq!(Package::read("Open query. Package: none"), None);
}

#[test]
fn only_links_to_the_known_website_are_followed() {
    for link in [
        "[CVE-1](http://avd.aquasec.com/nvd/cve-1)",
        "[CVE-1](https://avd.aquasec.com.evil.example/nvd)",
        "[CVE-1](https://user@evil.example/https://avd.aquasec.com/)",
        "[CVE-1](file:///etc/passwd)",
        "[CVE-1](https://avd.aquasec.com/a b)",
        "[<b>CVE</b>](https://avd.aquasec.com/nvd/cve-1)",
        "[](https://avd.aquasec.com/nvd/cve-1)",
        "CVE-1",
    ] {
        assert_eq!(Advisory::read(link), None, "{link}");
    }
}

#[test]
fn the_reason_is_taken_apart_from_the_fix() {
    for (suggestion, why, fix) in [
        (
            "WHY: It leaks.\n\nFIX: Remove it.",
            "It leaks.",
            "Remove it.",
        ),
        ("Use a parameter.", "", "Use a parameter."),
        ("FIX: Remove it.", "", "Remove it."),
        ("Keep the PREFIX: here.", "", "Keep the PREFIX: here."),
        ("WHY: It leaks.\nFIX:", "", "WHY: It leaks.\nFIX:"),
    ] {
        assert_eq!(why_and_fix(suggestion), (why, fix), "{suggestion:?}");
    }
}

#[test]
fn a_fix_is_cut_into_steps_only_where_that_is_safe() {
    let cases: [(&str, &[&str]); 7] = [
        ("Use a parameter.", &["Use a parameter."]),
        (
            "Update tar to 6.2.1 or later. Run `npm install. Now` again. `yarn` works too.",
            &[
                "Update tar to 6.2.1 or later.",
                "Run `npm install. Now` again.",
                "`yarn` works too.",
            ],
        ),
        (
            "1. Open it.\n2) Close it.\n\n- Done",
            &["Open it.", "Close it.", "Done"],
        ),
        (
            "Use a safe parser, e.g. Yaml. Then test.",
            &["Use a safe parser, e.g. Yaml.", "Then test."],
        ),
        ("Set 3.5 as the limit", &["Set 3.5 as the limit"]),
        ("Run `this. And that.", &["Run `this. And that."]),
        ("Do:\n```\na\nb\n```", &["Do:\n```\na\nb\n```"]),
    ];
    for (fix, expected) in cases {
        assert_eq!(steps(fix), expected, "{fix:?}");
    }
}

#[test]
fn code_is_told_from_text() {
    assert_eq!(
        code_in("Run `é` or `b`"),
        ("Run é or b".to_owned(), vec![4..6, 10..11])
    );
    assert_eq!(code_in("A `b"), ("A `b".to_owned(), Vec::new()));
}
