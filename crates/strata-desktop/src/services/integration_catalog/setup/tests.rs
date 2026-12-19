// SPDX-License-Identifier: MIT

use super::*;

const APT: Option<PackageManager> = Some(PackageManager::Apt);
const WEBSITE: &str = "https://example.org/download";

fn installers(manager: Option<PackageManager>, flatpak: bool, snap: bool) -> Installers {
    Installers {
        manager,
        flatpak,
        snap,
    }
}

fn app() -> Requirement {
    Requirement {
        command: Some("example".into()),
        flatpak: Some("org.example.App".into()),
        snap: Some("example".into()),
        website: Some(WEBSITE.into()),
        ..Requirement::default()
    }
}

fn packaged(command: &str, package: &str) -> Requirement {
    Requirement {
        command: Some(command.into()),
        packages: [("apt".to_owned(), package.to_owned())].into(),
        ..Requirement::default()
    }
}

fn results<const N: usize>(requirements: [(Requirement, bool); N]) -> Vec<RequirementResult> {
    requirements
        .into_iter()
        .map(|(requirement, satisfied)| RequirementResult {
            requirement,
            satisfied,
        })
        .collect()
}

fn command(text: &str) -> Option<Setup> {
    Some(Setup::Command(text.to_owned()))
}

#[test]
fn a_missing_app_installs_with_the_first_tool_that_offers_it() {
    const FLATPAK: &str =
        "flatpak install https://dl.flathub.org/repo/appstream/org.example.App.flatpakref";
    let website = Some(Setup::Website(WEBSITE.to_owned()));
    for (tools, expected) in [
        (installers(APT, true, true), command(FLATPAK)),
        (
            installers(None, false, true),
            command("sudo snap install example"),
        ),
        (installers(APT, false, false), website),
    ] {
        assert_eq!(missing_setup(&results([(app(), false)]), tools), expected);
    }
    let mut own_package = app();
    own_package.packages = packaged("", "example-app").packages;
    assert_eq!(
        missing_setup(
            &results([(own_package, false)]),
            installers(APT, true, true)
        ),
        command("sudo apt install example-app"),
        "the distribution's package comes before Flatpak"
    );
}

#[test]
fn missing_packages_install_together_and_present_ones_are_left_out() {
    let tools = installers(APT, true, false);
    let requirements = results([
        (packaged("sh", "dash"), true),
        (packaged("one", "package-one"), false),
        (app(), false),
        (packaged("two", "package-two"), false),
    ]);
    assert_eq!(
        missing_setup(&requirements, tools),
        command("sudo apt install package-one package-two")
    );
    assert_eq!(missing_setup(&results([(app(), true)]), tools), None);
    assert_eq!(
        missing_setup(
            &results([(packaged("one", "package-one"), false)]),
            installers(Some(PackageManager::Dnf), true, true)
        ),
        None,
        "nothing is offered when no tool is known to have it"
    );
}

#[test]
fn websites_are_plain_https_addresses() {
    let website = |url: &str| Requirement {
        website: Some(url.to_owned()),
        ..app()
    };
    assert_eq!(validate(&website(WEBSITE)), Ok(()));
    for url in [
        "http://example.org",
        "file:///etc/passwd",
        "https://",
        "https:///path",
        "https://example.org/a b",
        "",
    ] {
        assert!(validate(&website(url)).is_err(), "{url:?}");
    }
}
