// SPDX-License-Identifier: MIT

use super::*;

const ALL: Checks = Checks {
    secrets: true,
    largest: Some(1000),
};

/// Put together here, so that no scanner takes this file for a leak.
fn token() -> String {
    format!("{}{}", "AK", "IAABCDEFGHIJKLMNOP")
}

fn risks(changer: &Changer, checks: Checks) -> Vec<(String, Risk)> {
    let risks = changer.risks(checks).expect("risks").into_iter();
    risks
        .map(|(path, risk)| (path.display().to_string(), risk))
        .collect()
}

#[test]
fn a_first_commit_is_searched_for_secrets_and_large_files() {
    let repository = change::repository();
    let key = format!("-----BEGIN RSA {} KEY-----\n", "PRIVATE");
    for (name, text) in [
        (".env", "NAME=1\n".to_owned()),
        (".env.example", "NAME=\n".to_owned()),
        ("a key", key),
        ("big", "1\n".repeat(600)),
        ("fine", "task-ant-000000000000000000000000\n".to_owned()),
        ("token", format!("let key = \"{}\";\n", token())),
    ] {
        repository.write(name, &text);
    }
    repository.git(&["add", "-A"]);
    let changer = Changer::open(&repository.top, None).expect("open");
    let named = |name: &str, risk| (name.to_owned(), risk);
    let secrets = [
        named(".env", Risk::Name),
        named("a key", Risk::PrivateKey),
        named("token", Risk::Token),
    ];
    let only_secrets = Checks {
        largest: None,
        ..ALL
    };
    assert_eq!(risks(&changer, only_secrets), secrets);
    let large = named("big", Risk::Large(1200));
    let only_large = Checks {
        secrets: false,
        ..ALL
    };
    assert_eq!(risks(&changer, only_large), [large.clone()]);
    assert_eq!(risks(&changer, ALL).len(), 4);
    assert!(risks(&changer, Checks::default()).is_empty());
}

#[test]
fn only_what_a_commit_adds_counts() {
    let repository = change::repository();
    repository.write("old", &format!("{}\n1\n2\n3\n4\n5\n6\n", token()));
    repository.write("gone", &format!("{}\n", token()));
    repository.write(".env", "1\n");
    repository.commit();
    let changer = Changer::open(&repository.top, None).expect("open");
    repository.write("old", "1\n2\n3\n4\n5\n6\n");
    repository.write(".env", "2\n");
    repository.git(&["rm", "-q", "gone"]);
    repository.git(&["add", "-A"]);
    repository.write("not selected", &token());
    assert!(risks(&changer, ALL).is_empty());
}
