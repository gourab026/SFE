// SPDX-License-Identifier: MIT

use std::{fs, path::Path, rc::Rc};

use gtk::glib;

use super::*;

const MACHINE: u8 = if cfg!(target_arch = "aarch64") {
    183
} else {
    62
};

/// As much of an AppImage as is read without starting it.
fn write_appimage(path: &Path) {
    let mut bytes = vec![0u8; 64];
    bytes[..11].copy_from_slice(b"\x7fELF\x02\x01\x01\0AI\x02");
    bytes[18] = MACHINE;
    bytes[0x20] = 64;
    bytes[0x36] = 56;
    bytes.extend_from_slice(b"APPIMAGE_EXTRACT_AND_RUN");
    fs::write(path, bytes).expect("an AppImage");
}

fn button(root: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Some(button) = root.downcast_ref::<gtk::Button>()
        && button.label().as_deref() == Some(label)
        && button.is_mapped()
    {
        return Some(button.clone());
    }
    std::iter::successors(root.first_child(), |child| child.next_sibling())
        .find_map(|child| button(&child, label))
}

fn wait_for(window: &gtk::Window, label: &str) -> gtk::Button {
    loop {
        if let Some(button) = button(window.upcast_ref(), label) {
            return button;
        }
        glib::MainContext::default().iteration(true);
    }
}

/// Clicks a dialog's button and waits until the dialog is gone.
fn answer(window: &gtk::Window, label: &str) {
    wait_for(window, label).emit_clicked();
    while button(window.upcast_ref(), label).is_some() {
        glib::MainContext::default().iteration(true);
    }
}

#[test]
fn an_appimage_is_installed_and_uninstalled_from_its_dialogs() {
    crate::test_support::gtk_test(
        "ui::browser::appimage::tests::an_appimage_is_installed_and_uninstalled_from_its_dialogs",
        || {
            crate::ui::prepare_portal_ui();
            let view = crate::ui::browser::BrowserView::new(
                Rc::new(crate::adapters::LocalFileSource),
                crate::ui::browser::PeekBehavior::default(),
            );
            let window = gtk::Window::builder().child(&view.overlay()).build();
            window.present();
            let folder = tempfile::tempdir().expect("a folder");
            let (program, path) = (folder.path().join("tool"), folder.path().join("T.AppImage"));
            write_appimage(&path);
            let mut plain = fs::read(&path).expect("bytes");
            plain[8..11].fill(0);
            fs::write(&program, plain).expect("a program");

            let context = glib::MainContext::default();
            let display = gtk::prelude::WidgetExt::display(&window);
            let open = |path: &Path| {
                let parent = view.overlay().upcast::<gtk::Widget>().downgrade();
                let launch = crate::ui::launch_context::for_display(&display);
                let location = Location::local(path);
                context.block_on(async move { super::open(&location, &parent, &launch).await })
            };
            assert!(!open(&program), "other programs open as usual");
            assert!(open(&path));

            let places = Places::default();
            answer(&window, "Cancel");
            assert!(path.exists() && !places.apps.exists());

            assert!(open(&path));
            answer(&window, "Install");
            wait_for(&window, "Open");
            let installed = places.apps.join("T.AppImage");
            assert!(!path.exists());
            let app = places.own_at(&installed).expect("installed");

            show_uninstall(&Location::local(&installed), &view.overlay());
            answer(&window, "Uninstall");
            assert!(!app.entry.exists() && !installed.exists());
            window.close();
        },
    );
}
