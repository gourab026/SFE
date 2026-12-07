// SPDX-License-Identifier: MIT

use super::stylesheet;

#[test]
fn default_interface_stack_is_the_bundled_monospace() {
    let css = stylesheet(None);
    assert!(
        css.contains(r#"font-family: "JetBrains Mono", "JetBrainsMono Nerd Font", monospace;"#),
        "{css}"
    );
}

#[test]
fn chosen_family_leads_and_the_bundled_font_follows() {
    let css = stylesheet(Some("Fixture Sans"));
    assert!(
        css.contains(
            r#"font-family: "Fixture Sans", "JetBrains Mono", "JetBrainsMono Nerd Font", monospace;"#
        ),
        "{css}"
    );
}
