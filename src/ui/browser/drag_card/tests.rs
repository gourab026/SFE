// SPDX-License-Identifier: MIT

use super::*;
use crate::services::{TransferKind, VolumeRelation};

#[test]
fn labels_name_the_action_the_drop_will_take() {
    let ask = DropCommit::Ask {
        default: TransferKind::Copy,
        volume: VolumeRelation::Different,
    };
    for (commit, card, here) in [
        (DropCommit::Copy, "Copy to Design", "Copy here"),
        (DropCommit::Move, "Move to Design", "Move here"),
        (ask, "Copy or move to Design", "Copy or move here"),
    ] {
        assert_eq!(
            drop_labels(commit, "Design"),
            Some((card.to_owned(), here.to_owned())),
            "{commit:?}"
        );
    }
    assert_eq!(drop_labels(DropCommit::Forbidden, "Design"), None);
}

fn target_text(host: &gtk::Box) -> Option<String> {
    let mut child = host.first_child();
    while let Some(widget) = child {
        if widget.has_css_class("drop-verb") {
            let label = widget.downcast::<gtk::Label>().ok()?;
            return label.is_visible().then(|| label.text().to_string());
        }
        child = widget.next_sibling();
    }
    None
}

#[test]
fn hovered_folder_shows_the_current_verb_until_the_drop_leaves() {
    crate::test_support::gtk_test(
        "ui::browser::drag_card::tests::hovered_folder_shows_the_current_verb_until_the_drop_leaves",
        || {
            let actions = gtk::gdk::DragAction::COPY | gtk::gdk::DragAction::MOVE;
            let folder_target = gtk::DropTarget::new(glib::Type::INVALID, actions);
            let pane_target = gtk::DropTarget::new(glib::Type::INVALID, actions);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let other = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let design = Location::local("/fixture/Design");
            let home = Location::local("/fixture");

            hover(&folder_target, DropCommit::Copy, Some(&design));
            mark_target(row.upcast_ref(), true);
            assert_eq!(target_text(&row).as_deref(), Some("+ Copy here"));

            update(&folder_target, DropCommit::Move, Some(&design));
            assert_eq!(target_text(&row).as_deref(), Some("+ Move here"));

            update(&pane_target, DropCommit::Forbidden, Some(&home));
            leave(&pane_target);
            assert_eq!(
                target_text(&row).as_deref(),
                Some("+ Move here"),
                "the target behind the folder does not replace its decision"
            );

            hover(&folder_target, DropCommit::Forbidden, Some(&design));
            assert_eq!(target_text(&row), None);

            hover(&folder_target, DropCommit::Copy, Some(&design));
            mark_target(other.upcast_ref(), true);
            assert_eq!(target_text(&row), None, "only one folder is labelled");
            assert_eq!(target_text(&other).as_deref(), Some("+ Copy here"));

            leave(&folder_target);
            assert!(other.first_child().is_none(), "leaving removes the label");
        },
    );
}
