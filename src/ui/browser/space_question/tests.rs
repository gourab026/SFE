// SPDX-License-Identifier: MIT

use std::{cell::Cell, rc::Rc};

use futures_lite::future;
use gtk::glib;

use super::*;
use crate::services::SpaceDecision;

fn button(root: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Some(button) = root.downcast_ref::<gtk::Button>()
        && button.label().as_deref() == Some(label)
        && button.is_mapped()
    {
        return Some(button.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = button(&widget, label) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[test]
fn a_transfer_too_large_for_its_destination_goes_on_only_when_told_to() {
    crate::test_support::gtk_test(
        "ui::browser::space_question::tests::a_transfer_too_large_for_its_destination_goes_on_only_when_told_to",
        || {
            crate::ui::prepare_portal_ui();
            for (moving, label, expected) in [
                (false, "Copy anyway", true),
                (true, "Move anyway", true),
                (false, "Cancel", false),
            ] {
                let view = crate::ui::browser::BrowserView::new(
                    Rc::new(crate::adapters::LocalFileSource),
                    crate::ui::browser::PeekBehavior::default(),
                );
                let window = gtk::Window::builder().child(&view.overlay()).build();
                window.present();
                let (decision, answered) = SpaceDecision::channel();
                view.state.ask_for_space(&SpaceShort {
                    needed: 5_000,
                    free: 1_000,
                    moving,
                    decision,
                });
                let context = glib::MainContext::default();
                while button(window.upcast_ref(), &tr(label)).is_none() {
                    context.iteration(true);
                }
                button(window.upcast_ref(), &tr(label))
                    .expect(label)
                    .emit_clicked();

                let answer = Rc::new(Cell::new(None));
                let slot = answer.clone();
                context.spawn_local(async move {
                    slot.set(future::or(async { answered.await.ok() }, future::pending()).await);
                });
                while answer.get().is_none() {
                    context.iteration(true);
                }
                assert_eq!(answer.get(), Some(expected), "{label}");
                window.close();
            }
        },
    );
}
