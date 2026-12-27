// SPDX-License-Identifier: MIT

use super::NamePattern;

#[test]
fn a_pattern_picks_the_names_it_describes() {
    for (pattern, name, matches) in [
        ("*.pdf", "report.pdf", true),
        ("*.pdf", "REPORT.PDF", true),
        ("*.PDF", "report.pdf", true),
        ("*.pdf", "report.pdf.zip", false),
        ("*.pdf", ".pdf", true),
        ("IMG_??.jpg", "img_07.jpg", true),
        ("IMG_??.jpg", "img_007.jpg", false),
        ("IMG_??.jpg", "img_7.jpg", false),
        ("*a*b*", "xxaxxbxx", true),
        ("*a*b", "ab ab a", false),
        ("*a*b", "ab a ab", true),
        ("*", "anything", true),
        ("?", "é", true),
        ("report", "Final Report 2.odt", true),
        ("report", "summary.odt", false),
        ("*.jpg, *.png", "a.png", true),
        ("*.jpg;*.png", "a.jpg", true),
        ("*.jpg, *.png", "a.gif", false),
        ("*.jpg,", "a.gif", false),
        ("*[1]*", "copy [1].txt", true),
        ("*[1]*", "copy 1.txt", false),
        ("*été*", "E\u{301}te\u{301}.txt", true),
        ("*ДОК*", "мой документ.txt", true),
    ] {
        let parsed = NamePattern::parse(pattern).expect("a pattern");
        assert_eq!(parsed.matches(name), matches, "{pattern} on {name}");
    }
}

#[test]
fn nothing_typed_is_no_pattern() {
    for text in ["", "  ", ",", " ; , "] {
        assert_eq!(NamePattern::parse(text), None, "{text:?}");
    }
}

#[test]
fn many_stars_stay_quick_on_a_long_name() {
    let pattern = NamePattern::parse(&"a*".repeat(60)).expect("a pattern");
    assert!(!pattern.matches(&format!("{}b", "x".repeat(250))));
    assert!(pattern.matches(&"a".repeat(250)));
}
