// SPDX-License-Identifier: MIT

use super::*;
use crate::model::SymbolKind;

#[test]
fn ready_made_styles_are_complete_and_different() {
    let mut worn = std::collections::HashSet::new();
    for (name, look, symbol) in READY_MADE {
        let parsed = FolderLook::parse(look).expect(name);
        assert_eq!(
            parsed.to_preference_string().as_deref(),
            Some(look),
            "{name} uses an option that was skipped"
        );
        let Some(SymbolKind::Icon(icon)) = FolderSymbol::parse(symbol).map(|symbol| symbol.kind)
        else {
            panic!("{name} has no icon");
        };
        assert!(
            crate::assets::folder_symbols::is_folder_symbol(&icon),
            "{name}: {icon}"
        );
        assert!(worn.insert((look, symbol)), "{name} repeats another style");
    }
}

#[test]
fn wearing_a_style_keeps_the_choice_to_share_it() {
    let mut look = FolderLook::parse("red;texture=dots;subfolders").expect("look");
    let mut symbol = FolderSymbol::parse("strata-star");
    wear("blue;shape=book", None, &mut look, &mut symbol);
    assert_eq!(
        look.to_preference_string().as_deref(),
        Some("blue;shape=book;subfolders")
    );
    assert_eq!(symbol, None);
    let worn = ItemStyle::new(&look, None);
    assert_eq!(portable(&worn).color.as_deref(), Some("blue;shape=book"));
    let shares_only = ItemStyle {
        color: Some("theme;subfolders".into()),
        icon: None,
    };
    assert!(!has_style(&shares_only));
}
