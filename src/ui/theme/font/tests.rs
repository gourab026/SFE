// SPDX-License-Identifier: MIT

use super::{Face, stylesheet};
use crate::test_support::gtk_test;

const JETBRAINS_STACK: &str =
    r#"font-family: "JetBrains Mono", "JetBrainsMono Nerd Font", monospace;"#;

#[test]
fn default_interface_stack_is_the_bundled_sans_with_a_code_face() {
    let css = stylesheet(None);
    assert!(
        css.contains(
            r#"font-family: "Source Sans 3", "JetBrains Mono", "JetBrainsMono Nerd Font", sans-serif;"#
        ),
        "{css}"
    );
    assert!(
        css.contains(
            r#"font-family: "Source Code Pro", "JetBrains Mono", "JetBrainsMono Nerd Font", monospace;"#
        ),
        "{css}"
    );
}

#[test]
fn choosing_jetbrains_mono_keeps_it_for_interface_and_code() {
    let css = stylesheet(Some("JetBrains Mono"));
    assert!(!css.contains("Source"), "{css}");
    assert!(css.contains(JETBRAINS_STACK), "{css}");
    let face = Face::of(Some("JetBrains Mono"));
    assert!(face.is_monospace());
    assert_eq!(face.text_scale(), 1.0);
}

#[test]
fn an_uninstalled_family_leads_the_default_stack_and_counts_as_the_default() {
    gtk_test(
        "ui::theme::font::tests::an_uninstalled_family_leads_the_default_stack_and_counts_as_the_default",
        || {
            let css = stylesheet(Some("Fixture Sans"));
            assert!(
                css.contains(r#"font-family: "Fixture Sans", "Source Sans 3", "#),
                "{css}"
            );
            assert_eq!(Face::of(Some("Fixture Sans")), Face::Default);
        },
    );
}
