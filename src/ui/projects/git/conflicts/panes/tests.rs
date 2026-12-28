// SPDX-License-Identifier: MIT

use super::*;

fn conflicted() -> Conflicted {
    let same = |text: &str| Piece::Same(text.as_bytes().to_vec());
    let conflict = |mine: &str, theirs: &str| Piece::Conflict {
        mine: mine.as_bytes().to_vec(),
        base: None,
        theirs: theirs.as_bytes().to_vec(),
        marked: Vec::new(),
    };
    let mut conflicted = Conflicted::default();
    conflicted.pieces = vec![
        same("1\n2\n3\n"),
        conflict("m\n", "t\nu\n"),
        same("a\nb\nc\nd\ne\n"),
        conflict("n\n", ""),
    ];
    conflicted
}

fn lines(choices: &[Choice], index: usize, side: Side) -> Vec<Row> {
    rows(&conflicted(), choices, index, side)
}

fn expected(lines: &[(usize, &str, &'static str)]) -> Vec<Row> {
    let rows = lines
        .iter()
        .map(|(number, text, class)| Row::plain(*number, text.as_bytes(), class));
    rows.collect()
}

const OPEN: [Choice; 2] = [Choice::Open, Choice::Open];

#[test]
fn both_versions_are_shown_with_their_own_line_numbers() {
    let around = [(2, "2", "same"), (3, "3", "same")];
    let mut mine = around.to_vec();
    mine.extend([(4, "m", "mine"), (5, "a", "same"), (6, "b", "same")]);
    assert_eq!(lines(&OPEN, 0, Side::Mine), expected(&mine));
    let mut theirs = around.to_vec();
    theirs.extend([(4, "t", "theirs"), (5, "u", "theirs")]);
    theirs.extend([(6, "a", "same"), (7, "b", "same")]);
    assert_eq!(lines(&OPEN, 0, Side::Theirs), expected(&theirs));
    let last = expected(&[(9, "d", "same"), (10, "e", "same")]);
    assert_eq!(lines(&OPEN, 1, Side::Theirs), last);
}

#[test]
fn the_result_follows_the_choices() {
    let open = expected(&[
        (2, "2", "same"),
        (3, "3", "same"),
        (4, "a", "same"),
        (5, "b", "same"),
    ]);
    assert_eq!(lines(&OPEN, 0, Side::Result), open);
    let both = lines(&[Choice::Both, Choice::Open], 0, Side::Result);
    let texts = [(4, "m", "result"), (5, "t", "result"), (6, "u", "result")];
    assert_eq!(both[2..5], expected(&texts));
    let own = Choice::Own(b"x\ny\n".to_vec());
    let second = lines(&[own, Choice::Mine], 1, Side::Result);
    let numbered = [(9, "d", "same"), (10, "e", "same"), (11, "n", "result")];
    assert_eq!(second, expected(&numbered));
}
