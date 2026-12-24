// SPDX-License-Identifier: MIT

use super::*;

fn at(year: i32, month: u8, day: u8) -> Option<WallTime> {
    Some(WallTime {
        year,
        month,
        day,
        hour: 12,
        minute: 0,
        second: 0,
    })
}

fn file(date: Option<WallTime>) -> Dated {
    Dated {
        folder: false,
        date,
    }
}

fn month(year: i32, month: u8) -> GroupKey {
    GroupKey::Month { year, month }
}

#[test]
fn months_run_from_the_newest_between_the_folders_and_the_undated() {
    let folder = Dated {
        folder: true,
        date: at(2026, 12, 24),
    };
    let groups = group(&[
        file(None),
        file(at(2025, 12, 1)),
        folder,
        file(at(2026, 1, 3)),
        file(at(2025, 12, 9)),
        folder,
        file(at(2026, 1, 3)),
    ]);
    let shown: Vec<_> = groups
        .iter()
        .map(|group| (group.key, group.items.as_slice()))
        .collect();
    assert_eq!(
        shown,
        [
            (GroupKey::Folders, &[2, 5][..]),
            (month(2026, 1), &[3, 6]),
            (month(2025, 12), &[4, 1]),
            (GroupKey::Undated, &[0]),
        ]
    );
}

/// Two folders, a month of 45 and a month of 5, in rows of four.
fn layout() -> Layout {
    Layout::new(
        [
            (GroupKey::Folders, 2),
            (month(2026, 5), 45),
            (month(2026, 4), 5),
        ]
        .into_iter(),
        Metrics {
            columns: 4,
            row: 100,
            heading: 40,
        },
    )
}

#[test]
fn grids_cover_every_row_without_gaps() {
    let layout = layout();
    let blocks: Vec<_> = layout
        .blocks()
        .map(|block| (block.key, block.number, block.top, block.height))
        .collect();
    assert_eq!(
        blocks,
        [
            (GroupKey::Folders, 0, 0, 100),
            (month(2026, 5), 0, 140, 600),
            (month(2026, 5), 1, 740, 600),
            (month(2026, 4), 0, 1380, 200),
        ]
    );
    assert_eq!(layout.height(), 1580);
    assert_eq!(layout.grid_range(45, 1), 24..45);
}

#[test]
fn a_scroll_position_names_its_month_and_its_first_entry() {
    let layout = layout();
    assert_eq!(layout.group_at(0), Some((GroupKey::Folders, false)));
    assert_eq!(layout.group_at(100), Some((month(2026, 5), false)));
    assert_eq!(layout.group_at(101), Some((month(2026, 5), true)));
    assert_eq!(layout.group_at(1339), Some((month(2026, 5), true)));
    assert_eq!(layout.group_at(1340), Some((month(2026, 4), false)));

    let spot = layout.spot_at(395).expect("an entry");
    assert_eq!(spot, Spot { group: 1, index: 8 });
    assert_eq!(layout.row_top(spot), Some(340));
}

#[test]
fn arrow_keys_cross_months_in_the_same_column() {
    let layout = layout();
    let step = |group, index, step| {
        layout
            .step(Spot { group, index }, step)
            .map(|spot| (spot.group, spot.index))
    };
    assert_eq!(step(0, 1, Step::Down), Some((1, 1)));
    assert_eq!(step(1, 2, Step::Up), Some((0, 1)));
    assert_eq!(step(1, 0, Step::Left), Some((0, 1)));
    assert_eq!(step(1, 44, Step::Right), Some((2, 0)));
    // The last row of the month holds one entry.
    assert_eq!(step(1, 42, Step::Down), Some((1, 44)));
    assert_eq!(step(1, 44, Step::Down), Some((2, 0)));
    assert_eq!(step(2, 3, Step::Up), Some((1, 44)));
    assert_eq!(step(2, 4, Step::Down), None);
    assert_eq!(step(0, 0, Step::Up), None);
}
