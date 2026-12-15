// SPDX-License-Identifier: MIT

use super::*;
use crate::model::FolderColor;

#[test]
fn looks_survive_saving_and_plain_colors_keep_their_old_form() {
    for (saved, plain) in [
        ("red", true),
        ("#34d399", true),
        ("theme;subfolders", true),
        ("theme;shape=vault", false),
        (
            "#ab93ff;end=#6540de;direction=radial;finish=glass;texture=dots;shape=book;subfolders",
            false,
        ),
    ] {
        let look = FolderLook::parse(saved).expect(saved);
        assert_eq!(look.to_preference_string().as_deref(), Some(saved));
        assert_eq!(look.is_plain(), plain, "{saved}");
        assert_eq!(FolderLook::covers_subfolders(saved), look.subfolders);
    }
    assert_eq!(FolderLook::default().to_preference_string(), None);
}

#[test]
fn unreadable_looks_fall_back_without_losing_the_color() {
    assert_eq!(FolderLook::parse("not-a-color;shape=book"), None);
    let look = FolderLook::parse("blue;shape=castle;end=nope;future=1").expect("blue");
    assert_eq!(
        look,
        FolderLook {
            color: Some(FolderColorValue::Preset(FolderColor::Blue)),
            ..FolderLook::default()
        }
    );
}

#[test]
fn symbols_survive_saving_and_out_of_range_placement_is_clamped() {
    let picture = format!("picture:{}", "0a".repeat(16));
    for (saved, plain) in [
        ("strata-house".to_owned(), true),
        ("emoji:🚀".to_owned(), true),
        ("text:AB".to_owned(), false),
        (
            "strata-house;size=120;x=-5;y=4;angle=30;ink=#ffffff".to_owned(),
            false,
        ),
        (format!("{picture};whole"), false),
    ] {
        let symbol = FolderSymbol::parse(&saved).expect(&saved);
        assert_eq!(symbol.to_preference_string(), saved);
        assert_eq!(symbol.is_plain(), plain, "{saved}");
    }
    let symbol = FolderSymbol::parse("strata-house;size=9000;x=-99;angle=oops").expect("icon");
    assert_eq!((symbol.size, symbol.x, symbol.angle), (170, -30, 0));
}

#[test]
fn symbols_that_could_escape_their_folder_or_format_are_refused() {
    for value in [
        "",
        "emoji:",
        "emoji:\n",
        "text:  ",
        "picture:../../secret",
        "picture:ABCD",
        "unknown:thing",
    ] {
        assert_eq!(FolderSymbol::parse(value), None, "{value:?}");
    }
    assert_eq!(
        SymbolKind::letters(" a;b\ncde "),
        Some(SymbolKind::Letters("abc".into()))
    );
}

#[test]
fn folder_rules_ignore_case_and_accept_wildcards() {
    for (pattern, name, matches) in [
        ("node_modules", "Node_Modules", true),
        ("node_modules", "node_modules2", false),
        ("*.bak", "photos.bak", true),
        ("*.bak", "photos.bak.old", false),
        ("20*-*", "2026-taxes", true),
        ("20*-*", "2026 taxes", false),
        ("a*a", "a", false),
        ("*", "anything", true),
        ("", "anything", false),
    ] {
        assert_eq!(
            folder_rule_matches(pattern, name),
            matches,
            "{pattern} {name}"
        );
    }
}
