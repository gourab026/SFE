// SPDX-License-Identifier: MIT

use std::{
    cell::{Cell, RefCell},
    fs,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use super::*;
use crate::services::integration_catalog::parse;

fn entry(id: &str, name: &str, category: &str, script: &[u8]) -> Entry {
    let manifest = format!(
        r#"
schema_version = 1
id = "{id}"
name = "{name}"
description = "Share links for {name}."
category = "{category}"
maintainer = "octocat"
runtime = "sh"
entry = "provider.sh"

[[requirements]]
command = "example-daemon"
flatpak = "org.example.Daemon"
snap = "example-daemon"
website = "https://example.org/download"
"#
    );
    let files = [
        ("catalog.toml", manifest.into_bytes()),
        ("provider.sh", script.to_vec()),
    ]
    .into_iter()
    .map(|(name, bytes)| (name.to_owned(), bytes))
    .collect();
    parse(id, files).expect("valid entry")
}

fn example(script: &[u8]) -> Entry {
    entry("example", "Example Cloud", "cloud", script)
}

fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut widgets = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(current) = child {
        child = current.next_sibling();
        widgets.extend(descendants(&current));
    }
    widgets
}

fn named(page: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    descendants(page)
        .into_iter()
        .find(|widget| widget.widget_name() == name && widget.is_visible())
}

/// Whether the widget is on screen; filtered grid cards stay visible but unmapped.
fn shown(page: &gtk::Widget, name: &str) -> bool {
    named(page, name).is_some_and(|widget| widget.is_mapped())
}

fn texts(widget: &gtk::Widget, class: &str) -> Vec<String> {
    descendants(widget)
        .into_iter()
        .filter(|widget| widget.has_css_class(class) && widget.is_visible())
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect()
}

fn origin(page: &gtk::Widget, row: &str) -> Vec<String> {
    named(page, row).map_or_else(Vec::new, |row| texts(&row, "integration-origin"))
}

fn has_class(page: &gtk::Widget, name: &str, class: &str) -> bool {
    named(page, name).is_some_and(|widget| {
        descendants(&widget)
            .iter()
            .any(|widget| widget.has_css_class(class))
    })
}

fn click(page: &gtk::Widget, name: &str) {
    let button: gtk::Button = named(page, name)
        .and_downcast()
        .unwrap_or_else(|| panic!("button {name}"));
    assert!(button.is_sensitive(), "{name} is sensitive");
    button.emit_clicked();
}

fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn remap(window: &gtk::Window, page: &gtk::Widget) {
    page.set_visible(false);
    wait_until("page unmapped", || !page.is_mapped());
    page.set_visible(true);
    wait_until("page mapped", || page.is_mapped() && window.is_mapped());
}

fn checker(daemon: &Arc<AtomicBool>) -> Checker {
    let daemon = daemon.clone();
    Arc::new(move |entry| {
        entry
            .requirements()
            .into_iter()
            .map(|requirement| RequirementResult {
                satisfied: requirement.command.as_deref() == Some("sh")
                    || daemon.load(Ordering::SeqCst),
                requirement,
            })
            .collect()
    })
}

fn window_with(page: &gtk::Widget) -> gtk::Window {
    let window = gtk::Window::builder()
        .child(page)
        .default_width(900)
        .default_height(700)
        .build();
    window.present();
    window
}

#[test]
fn the_page_installs_updates_and_removes_catalog_entries() {
    crate::test_support::gtk_test(
        "ui::settings::integrations::tests::the_page_installs_updates_and_removes_catalog_entries",
        || {
            let config = tempfile::tempdir().expect("config");
            let root = config.path().join("strata/providers");
            let catalog = Rc::new(RefCell::new(vec![example(b"#!/bin/sh\ncat\n")]));
            let reloads = Rc::new(Cell::new(0));
            let daemon = Arc::new(AtomicBool::new(false));
            let page = integrations_page_with(Source {
                catalog: Box::new({
                    let catalog = catalog.clone();
                    move || catalog.borrow().clone()
                }),
                root: Some(root.clone()),
                check: checker(&daemon),
                open_location: None,
                reload: Rc::new({
                    let reloads = reloads.clone();
                    move || reloads.set(reloads.get() + 1)
                }),
            });
            let window = window_with(&page);
            wait_until("catalog card", || shown(&page, "integration-example-card"));
            assert!(named(&page, "integration-example-install").is_some());
            assert!(
                named(&page, "integration-example").is_none(),
                "nothing is listed as installed yet"
            );
            wait_until("requirement status", || {
                has_class(&page, "integration-example-requirements", "missing")
            });
            assert!(!has_class(&page, "integration-example-requirements", "met"));
            let needs = |page: &gtk::Widget, name: &str| {
                let text = "Needs example-daemon to work. Not installed on this computer yet.";
                named(page, name).is_some_and(|widget| {
                    texts(&widget, "settings-option-description").contains(&text.to_owned())
                })
            };
            assert!(
                needs(&page, "integration-example-card"),
                "the card says what is missing before anything is added"
            );
            assert!(
                named(&page, "integration-example-setup").is_some(),
                "the missing app can be installed or downloaded from the card"
            );
            let chips: Vec<(bool, bool)> = descendants(&page)
                .iter()
                .filter(|widget| widget.has_css_class("integration-requirement"))
                .map(|chip| {
                    (
                        chip.has_css_class("available"),
                        chip.has_css_class("missing"),
                    )
                })
                .collect();
            assert_eq!(
                chips,
                [(true, false), (false, true)],
                "the runtime passes and the daemon is missing"
            );
            assert_eq!(reloads.get(), 0, "no reload before a change");
            let expanded = |page: &gtk::Widget| {
                named(page, "integration-example-requirements")
                    .is_some_and(|toggle| toggle.has_css_class("expanded"))
            };
            click(&page, "integration-example-requirements");
            assert!(expanded(&page));
            remap(&window, &page);
            wait_until("rescanned", || shown(&page, "integration-example-card"));

            click(&page, "integration-example-install");
            wait_until("installed", || {
                named(&page, "integration-example").is_some()
            });
            assert!(root.join("example/provider.json").exists());
            assert!(
                needs(&page, "integration-example"),
                "the added row explains why its menu entry is absent"
            );
            assert!(
                !needs(&page, "integration-example-card"),
                "only one place offers the install"
            );
            assert!(has_class(
                &page,
                "integration-example",
                "integration-missing-state"
            ));
            assert!(
                named(&page, "integration-example-enabled").is_none(),
                "nothing claims to be enabled while the app is missing"
            );
            assert_eq!(reloads.get(), 1, "a change reloads the running providers");
            assert!(named(&page, "integration-example-install").is_none());
            assert!(has_class(
                &page,
                "integration-example-card",
                "integration-installed"
            ));
            assert!(
                expanded(&page),
                "expanded requirements stay open across a rebuild"
            );
            assert!(named(&page, "integration-example-update").is_none());
            assert_eq!(
                origin(&page, "integration-example"),
                ["Added from the catalog"]
            );

            integration_catalog::set_enabled(&root, "example", false).expect("turned off earlier");
            daemon.store(true, Ordering::SeqCst);
            remap(&window, &page);
            wait_until("switch once the app is installed", || {
                named(&page, "integration-example-enabled").is_some()
            });
            assert_eq!(
                reloads.get(),
                2,
                "providers restart once their requirement is there"
            );
            assert!(!needs(&page, "integration-example"));
            assert!(!needs(&page, "integration-example-card"));

            let switch = |page: &gtk::Widget| {
                named(page, "integration-example-enabled")
                    .and_downcast::<gtk::Switch>()
                    .expect("enable switch")
            };
            assert!(
                !switch(&page).is_active(),
                "installing the app does not turn the integration back on"
            );
            switch(&page).set_active(true);
            wait_until("enabled", || {
                reloads.get() == 3 && switch(&page).is_active()
            });
            assert!(!root.join("example/disabled").exists());
            switch(&page).set_active(false);
            wait_until("disabled", || {
                reloads.get() == 4 && !switch(&page).is_active()
            });
            assert!(root.join("example/disabled").exists());

            catalog.replace(vec![example(b"#!/bin/sh\nexec cat\n")]);
            remap(&window, &page);
            wait_until("update offered", || {
                named(&page, "integration-example-update").is_some()
            });
            fs::write(root.join("example/provider.sh"), b"edited").expect("edit");
            let stale = named(&page, "integration-example").expect("installed row");
            remap(&window, &page);
            wait_until("rescanned after the edit", || {
                named(&page, "integration-example").is_some_and(|row| row != stale)
            });
            click(&page, "integration-example-update");
            wait_until("confirmation", || {
                named(&page, "integration-example-confirm").is_some()
            });
            assert_eq!(
                fs::read(root.join("example/provider.sh")).expect("script"),
                b"edited",
                "a local edit is confirmed before it is replaced"
            );
            click(&page, "integration-example-confirm");
            wait_until("updated", || {
                named(&page, "integration-example").is_some()
                    && named(&page, "integration-example-update").is_none()
            });
            assert_eq!(
                fs::read(root.join("example/provider.sh")).expect("script"),
                b"#!/bin/sh\nexec cat\n"
            );

            click(&page, "integration-example-remove");
            wait_until("removed", || {
                named(&page, "integration-example-install").is_some()
            });
            assert!(named(&page, "integration-example").is_none());
            assert!(!root.join("example").exists());

            fs::create_dir_all(root.join("handmade")).expect("manual provider");
            fs::write(
                root.join("handmade/provider.json"),
                br#"{"version":1,"id":"handmade","name":"Handmade","command":["/bin/sh"]}"#,
            )
            .expect("manifest");
            let before = reloads.get();
            daemon.store(false, Ordering::SeqCst);
            click(&page, "integrations-refresh");
            wait_until("manual row", || {
                named(&page, "integration-handmade").is_some()
            });
            assert_eq!(reloads.get(), before + 1, "Refresh reloads and rescans");
            wait_until("every requirement checked again", || {
                needs(&page, "integration-example-card")
            });
            assert!(
                descendants(&page)
                    .iter()
                    .filter_map(|widget| widget.downcast_ref::<gtk::Label>())
                    .any(|label| label.text() == "Handmade"),
                "manual installations show their registered name"
            );
            assert_eq!(origin(&page, "integration-handmade"), ["Added manually"]);
            click(&page, "integration-handmade-remove");
            wait_until("confirmation", || {
                named(&page, "integration-handmade-confirm").is_some()
            });
            assert!(
                root.join("handmade").exists(),
                "nothing is deleted before confirming"
            );
            click(&page, "integration-handmade-confirm");
            wait_until("manual row removed", || {
                named(&page, "integration-handmade").is_none()
            });
            assert!(!root.join("handmade").exists());
            window.destroy();
        },
    );
}

#[test]
fn the_catalog_filters_by_category() {
    crate::test_support::gtk_test(
        "ui::settings::integrations::tests::the_catalog_filters_by_category",
        || {
            let config = tempfile::tempdir().expect("config");
            let daemon = Arc::new(AtomicBool::new(true));
            let page = integrations_page_with(Source {
                catalog: Box::new(|| {
                    vec![
                        example(b"#!/bin/sh\n"),
                        entry("phone", "Phone Link", "devices", b"#!/bin/sh\n"),
                    ]
                }),
                root: Some(config.path().join("providers")),
                check: checker(&daemon),
                open_location: None,
                reload: Rc::new(|| {}),
            });
            let window = window_with(&page);
            wait_until("both cards", || {
                shown(&page, "integration-example-card") && shown(&page, "integration-phone-card")
            });
            let chip = |label: &str| {
                descendants(&page)
                    .into_iter()
                    .filter(|widget| widget.has_css_class("action-library-category"))
                    .filter_map(|widget| widget.downcast::<gtk::ToggleButton>().ok())
                    .find(|chip| {
                        descendants(chip.upcast_ref())
                            .iter()
                            .filter_map(|widget| widget.downcast_ref::<gtk::Label>())
                            .any(|text| text.text() == label)
                    })
                    .unwrap_or_else(|| panic!("chip {label}"))
            };
            chip("Devices").set_active(true);
            wait_until("only devices", || {
                shown(&page, "integration-phone-card") && !shown(&page, "integration-example-card")
            });
            chip("All").set_active(true);
            wait_until("every card", || {
                shown(&page, "integration-example-card") && shown(&page, "integration-phone-card")
            });
            window.destroy();
        },
    );
}

#[test]
fn an_empty_catalog_explains_itself() {
    crate::test_support::gtk_test(
        "ui::settings::integrations::tests::an_empty_catalog_explains_itself",
        || {
            let config = tempfile::tempdir().expect("config");
            let page = integrations_page_with(Source {
                catalog: Box::new(Vec::new),
                root: Some(config.path().join("providers")),
                check: Arc::new(|_| Vec::new()),
                open_location: None,
                reload: Rc::new(|| {}),
            });
            let window = window_with(&page);
            let message = crate::i18n::tr("No integrations are bundled with this build.");
            wait_until("empty state", || {
                texts(&page, "integration-empty") == [message.clone()]
            });
            assert!(named(&page, "integrations-refresh").is_some());
            window.destroy();
        },
    );
}
