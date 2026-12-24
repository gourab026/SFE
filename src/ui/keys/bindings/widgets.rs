// SPDX-License-Identifier: MIT

use gtk::gdk::Key;

use crate::ui::keys::Binding;

catalog! {
    listed {
        FILTER_DESCEND: Binding = Binding::plain(Key::slash);
        // On the heading of one of the user's sidebar sections.
        SECTION_UP: Binding = Binding::alt(Key::Up);
        SECTION_DOWN: Binding = Binding::alt(Key::Down);
    }
    unlisted {
        // GTK's own unselect in selectable labels; a table's cell selection follows it.
        UNSELECT_ALL: Binding = Binding::ctrl_shift(Key::a);
    }
}
