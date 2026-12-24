// SPDX-License-Identifier: MIT

//! A bar split in proportion to its amounts, to the pixel at any width.

use gtk::{glib, prelude::*, subclass::prelude::*};
use std::cell::RefCell;

/// Its gap to the next part and enough colour to see.
const SMALLEST_PART: i32 = 4;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Shares {
        pub(super) amounts: RefCell<Vec<u32>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shares {
        const NAME: &'static str = "StrataMeterShares";
        type Type = super::Shares;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for Shares {}

    impl LayoutManagerImpl for Shares {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            _for_size: i32,
        ) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                let width = SMALLEST_PART * self.amounts.borrow().len() as i32;
                return (width, width, -1, -1);
            }
            let height = parts(widget)
                .map(|part| part.measure(orientation, -1).0)
                .max()
                .unwrap_or(0);
            (height, height, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let amounts = self.amounts.borrow();
            let mut total: u64 = amounts.iter().map(|amount| u64::from(*amount)).sum();
            let (mut x, mut left) = (0, amounts.len() as i32);
            for (part, amount) in parts(widget).zip(amounts.iter()) {
                left -= 1;
                let room = width - x;
                let share = u64::from(*amount) * room.max(0) as u64 / total.max(1);
                let most = (room - left * SMALLEST_PART).max(SMALLEST_PART);
                let part_width = (share as i32).clamp(SMALLEST_PART, most);
                let place =
                    gtk::gsk::Transform::new().translate(&gtk::graphene::Point::new(x as f32, 0.0));
                part.allocate(part_width, height, -1, Some(place));
                x += part_width;
                total -= u64::from(*amount);
            }
        }
    }
}

glib::wrapper! {
    pub struct Shares(ObjectSubclass<imp::Shares>) @extends gtk::LayoutManager;
}

fn parts(bar: &gtk::Widget) -> impl Iterator<Item = gtk::Widget> {
    std::iter::successors(bar.first_child(), gtk::prelude::WidgetExt::next_sibling)
}

/// A bar split by `parts`, each with its colour class. The text beside it says the same.
pub(super) fn meter(parts: &[(&str, u32)]) -> gtk::Box {
    let bar = gtk::Box::builder()
        .hexpand(true)
        .valign(gtk::Align::Center)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    bar.add_css_class("security-meter");
    let shares: Shares = glib::Object::new();
    for (class, amount) in parts.iter().filter(|(_, amount)| *amount > 0) {
        let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        part.add_css_class("security-meter-part");
        part.add_css_class(class);
        bar.append(&part);
        shares.imp().amounts.borrow_mut().push(*amount);
    }
    bar.set_layout_manager(Some(shares));
    bar
}
