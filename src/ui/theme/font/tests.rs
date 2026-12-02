// SPDX-License-Identifier: MIT

use super::stylesheet;

#[test]
fn default_interface_stack_is_sans_with_red_hat_text_first() {
    let css = stylesheet(None);
    assert!(
        css.contains(r#"font-family: "Red Hat Text", "JetBrainsMono Nerd Font", sans-serif;"#),
        "{css}"
    );
    assert!(!css.contains("monospace"), "{css}");
}

#[test]
fn chosen_family_leads_and_bundled_sans_follows() {
    let css = stylesheet(Some("Fixture Sans"));
    assert!(
        css.contains(
            r#"font-family: "Fixture Sans", "Red Hat Text", "JetBrainsMono Nerd Font", sans-serif;"#
        ),
        "{css}"
    );
}
