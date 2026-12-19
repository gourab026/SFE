// SPDX-License-Identifier: MIT

use gtk::prelude::*;

use super::{Drive, Ending, Progress, ending_text, progress_text, show_recover_dialog};

#[test]
fn progress_names_the_files_and_how_much_was_read() {
    let progress = |read, size| Progress {
        files: 3,
        read,
        size,
    };
    assert_eq!(progress_text(progress(0, 8_000_000_000)), "3 files found");
    assert_eq!(
        progress_text(progress(2_000_000_000, 8_000_000_000)),
        "3 files found · 2 GB of 8 GB read"
    );
    assert_eq!(
        progress_text(progress(9_000_000_000, 8_000_000_000)),
        "3 files found · 8 GB of 8 GB read"
    );
}

#[test]
fn an_early_end_says_why() {
    assert_eq!(ending_text(Ending::Finished, 12), "12 files found");
    assert_eq!(
        ending_text(Ending::Full, 1),
        "1 file found. The search stopped because the drive it saves to is almost full."
    );
}

fn find<W: IsA<gtk::Widget>>(root: &gtk::Widget, wanted: &dyn Fn(&W) -> bool) -> Option<W> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = widget.downcast_ref::<W>().filter(|found| wanted(found)) {
            return Some(found.clone());
        }
        if let Some(found) = find(&widget, wanted) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[test]
fn a_search_cannot_start_before_a_folder_is_chosen() {
    crate::test_support::gtk_test(
        "ui::window::drive_dialogs::recover::tests::a_search_cannot_start_before_a_folder_is_chosen",
        || {
            let parent = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&crate::ui::blur::BlurBin::new(&parent)));
            let window = gtk::Window::builder().child(&overlay).build();
            window.present();
            show_recover_dialog(
                parent.upcast_ref(),
                Drive {
                    name: "Holiday card".into(),
                    device: "/dev/sdz1".into(),
                    mounted_at: None,
                },
            );
            let root: &gtk::Widget = overlay.upcast_ref();
            assert!(
                find::<gtk::Label>(root, &|label| label.text() == "Holiday card (/dev/sdz1)")
                    .is_some()
            );
            let start = find::<gtk::Label>(root, &|label| label.text() == "Start search")
                .and_then(|label| label.ancestor(gtk::Button::static_type()))
                .expect("start button");
            assert!(!start.is_sensitive());
            window.destroy();
        },
    );
}
