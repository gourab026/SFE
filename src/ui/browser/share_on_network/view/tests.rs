// SPDX-License-Identifier: MIT

use super::*;
use crate::{
    assets::icons,
    ui::controls::{ModalTone, modal_layout_with_tone},
};

const FOLDER: &str = "/srv/Photos";

fn share(name: &str, folder: &str, access: Access, can_change: bool) -> Share {
    Share {
        name: name.to_owned(),
        folder: folder.into(),
        access,
        can_change,
        ours: true,
    }
}

fn found(shares: Vec<Share>) -> Found {
    Found {
        folder: Ok(FOLDER.into()),
        readiness: Readiness::Ready,
        shares,
        reach: Reach::Change,
        visitors: true,
        address: Some(Ipv4Addr::new(192, 168, 1, 7)),
        account: "ann".to_owned(),
        firewall: None,
    }
}

fn view_showing(found: Found) -> (ModalLayout, Rc<ShareView>) {
    let layout = modal_layout_with_tone(icons::NETWORK, "", "", "Share", ModalTone::Accent);
    let view = ShareView::new(&layout, FOLDER.into());
    view.show(found);
    (layout, view)
}

fn label(button: &gtk::Button) -> String {
    button.label().map(String::from).unwrap_or_default()
}

/// The texts under `widget` that are not hidden.
fn texts(widget: &gtk::Widget) -> Vec<String> {
    if !widget.get_visible() {
        return Vec::new();
    }
    let mut found: Vec<String> = widget
        .downcast_ref::<gtk::Label>()
        .map(|label| label.text().into())
        .into_iter()
        .collect();
    if let Some(field) = widget.downcast_ref::<gtk::Entry>() {
        found.push(field.text().into());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        found.extend(texts(&current));
        child = current.next_sibling();
    }
    found
}

#[test]
fn a_folder_is_shared_with_the_password_and_unchangeable_unless_chosen() {
    crate::test_support::gtk_test(
        "ui::browser::share_on_network::view::tests::a_folder_is_shared_with_the_password_and_unchangeable_unless_chosen",
        || {
            let (_layout, view) = view_showing(found(vec![share(
                "photos",
                "/srv/other",
                Access::Password,
                false,
            )]));
            assert_eq!(
                view.wanted(),
                share("Photos 2", FOLDER, Access::Password, false)
            );
            assert_eq!(label(&view.confirm), "Share");
            assert!(view.confirm.is_sensitive());
            assert!(!view.stop.get_visible());

            for (name, usable) in [
                ("PHOTOS", false),
                ("a/b", false),
                ("", false),
                ("Trip", true),
            ] {
                view.name.set_text(name);
                assert_eq!(view.confirm.is_sensitive(), usable, "{name:?}");
            }
        },
    );
}

#[test]
fn a_shared_folder_shows_its_addresses_and_saves_only_changes() {
    crate::test_support::gtk_test(
        "ui::browser::share_on_network::view::tests::a_shared_folder_shows_its_addresses_and_saves_only_changes",
        || {
            let shared = share("My Photos", FOLDER, Access::Password, true);
            let (_layout, view) = view_showing(found(vec![shared.clone()]));
            assert_eq!(view.wanted(), shared);
            assert!(view.stop.get_visible());
            assert!(!view.confirm.is_sensitive(), "nothing to save yet");
            let shown = texts(view.addresses.upcast_ref()).join("\n");
            for part in [
                "\\\\192.168.1.7\\My Photos",
                "smb://192.168.1.7/My%20Photos",
                "Sign in as ann",
            ] {
                assert!(shown.contains(part), "{part} in {shown}");
            }

            view.can_change.set_active(false);
            assert!(view.confirm.is_sensitive());
            view.can_change.set_active(true);
            view.anyone.set_active(true);
            assert!(view.confirm.is_sensitive());
            assert_eq!(view.wanted().access, Access::Anyone);
        },
    );
}

#[test]
fn choices_that_would_not_work_are_off_and_say_why() {
    crate::test_support::gtk_test(
        "ui::browser::share_on_network::view::tests::choices_that_would_not_work_are_off_and_say_why",
        || {
            for (reach, visitors, anyone, reason) in [
                (Reach::Change, true, true, ""),
                (Reach::Nothing, true, false, "inside a private folder"),
                (Reach::Change, false, false, "refuse anyone"),
            ] {
                let (_layout, view) = view_showing(Found {
                    reach,
                    visitors,
                    ..found(Vec::new())
                });
                assert_eq!(view.anyone.is_sensitive(), anyone, "{reason}");
                assert!(view.note.text().contains(reason), "{}", view.note.text());
            }

            let (_layout, view) = view_showing(Found {
                reach: Reach::Read,
                ..found(Vec::new())
            });
            view.anyone.set_active(true);
            assert!(!view.can_change.is_sensitive());
            view.with_password.set_active(true);
            assert!(view.can_change.is_sensitive());
        },
    );
}

#[test]
fn without_a_password_the_button_leads_to_settings() {
    crate::test_support::gtk_test(
        "ui::browser::share_on_network::view::tests::without_a_password_the_button_leads_to_settings",
        || {
            for readiness in [Readiness::NoSamba, Readiness::NotSetUp, Readiness::Stopped] {
                let (_layout, view) = view_showing(Found {
                    readiness,
                    ..found(Vec::new())
                });
                assert!(view.needs_settings());
                assert_eq!(label(&view.confirm), "Open Settings");
                assert!(view.confirm.is_sensitive());
                assert!(!view.form.get_visible());
            }
            let (_layout, view) = view_showing(Found {
                folder: Err("Only folders you own can be shared"),
                ..found(Vec::new())
            });
            assert!(!view.needs_settings());
            assert!(!view.confirm.get_visible());
            assert!(!view.form.get_visible());
            assert_eq!(view.status.text(), "Only folders you own can be shared");
        },
    );
}
