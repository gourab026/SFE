// SPDX-License-Identifier: MIT

use std::rc::Rc;

use super::*;
use crate::{
    adapters::LocalFileSource,
    test_support::{
        gtk_test,
        widgets::{descendants_of, settle_until},
    },
    ui::browser::PeekBehavior,
};

#[test]
fn a_new_user_sees_the_page_once() {
    gtk_test("ui::welcome::tests::a_new_user_sees_the_page_once", || {
        crate::ui::prepare_portal_ui();
        let view = BrowserView::new(Rc::new(LocalFileSource), PeekBehavior::default());
        let window = gtk::Window::builder().child(&view.overlay()).build();
        window.present();
        let switches = || descendants_of::<gtk::Switch>(view.overlay().upcast_ref::<gtk::Widget>());
        show_once(&view);
        settle_until(|| !switches().is_empty());
        let preferences = PreferenceManager::shared();
        assert!(preferences.welcomed());
        assert!(!preferences.folder_peeking());
        switches()[0].set_active(true);
        assert!(preferences.folder_peeking(), "the switches are live");

        let second = BrowserView::new(Rc::new(LocalFileSource), PeekBehavior::default());
        let other = gtk::Window::builder().child(&second.overlay()).build();
        other.present();
        show_once(&second);
        while glib::MainContext::default().iteration(false) {}
        let again = descendants_of::<gtk::Switch>(second.overlay().upcast_ref::<gtk::Widget>());
        assert!(again.is_empty());
        window.destroy();
        other.destroy();
    });
}
