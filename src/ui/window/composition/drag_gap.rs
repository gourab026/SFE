// SPDX-License-Identifier: MIT

//! Room to grab the window by, as a press on the path field edits the path.
//! It gives way in a narrow window.

use gtk::{glib, prelude::*, subclass::prelude::*};

const WIDTH: i32 = 64;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct DragGap;

    #[glib::object_subclass]
    impl ObjectSubclass for DragGap {
        const NAME: &'static str = "StrataDragGap";
        type Type = super::DragGap;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for DragGap {}

    impl WidgetImpl for DragGap {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let natural = if orientation == gtk::Orientation::Horizontal {
                WIDTH
            } else {
                0
            };
            (0, natural, -1, -1)
        }
    }
}

glib::wrapper! {
    pub struct DragGap(ObjectSubclass<imp::DragGap>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl DragGap {
    pub(super) fn new() -> Self {
        let gap: Self = glib::Object::new();
        gap.add_css_class("header-drag-space");
        gap
    }
}
