// SPDX-License-Identifier: MIT

use super::{
    super::tests::{Desk, button, descendants, shows, texts, turn_on, view, wait_until},
    *,
};
use crate::{
    services::sentrint::Saved,
    test_support::{gtk_test, scan_server::Reply},
};

fn key_field(page: &gtk::Widget) -> gtk::PasswordEntry {
    descendants(page)
        .into_iter()
        .find_map(|widget| widget.downcast().ok())
        .expect("key field")
}

#[test]
fn a_wrong_key_is_explained_and_a_good_one_connects() {
    gtk_test(
        "ui::security_scan::connect_page::tests::a_wrong_key_is_explained_and_a_good_one_connects",
        || {
            let desk = Desk::new();
            turn_on(Saved::default());
            let view = view();
            let page = build(&view, None);
            let window = gtk::Window::builder().child(&page).build();
            crate::test_support::present_window(&window);
            let field = key_field(&page);
            let connect = button(&page, "Connect");
            assert!(!connect.is_sensitive());

            let good = format!("snt_{}_{}", "P".repeat(16), "K".repeat(43));
            let mut earlier = "no message yet".to_owned();
            let refuse = vec![Reply::Refuse(401, "invalid_api_key")];
            for (text, answers, message) in [
                (
                    "my key",
                    None,
                    "This is not a Sentrint key. A key starts with snt_ and has 64 characters.",
                ),
                (
                    good.as_str(),
                    Some(refuse),
                    "Sentrint does not accept this key. It expired or was removed.",
                ),
            ] {
                if let Some(answers) = answers {
                    desk.server.replies("GET /account", answers);
                }
                field.set_text(text);
                assert!(
                    !texts(&page).contains(&earlier),
                    "typing clears the last error"
                );
                connect.emit_clicked();
                wait_until("the message", || shows(&page, message));
                assert_eq!(field.text(), text, "the text can be corrected");
                earlier = message.to_owned();
            }

            let account = crate::test_support::scan_server::account(12);
            desk.server.reply("GET /account", account);
            field.set_text(&good);
            connect.emit_clicked();
            wait_until("the account", || shows(&page, "Connected, 12 scans left"));
            wait_until("the empty field", || field.text().is_empty());
            assert!(!shows(&page, "2. Paste it here"), "{:?}", texts(&page));
            window.destroy();
        },
    );
}
