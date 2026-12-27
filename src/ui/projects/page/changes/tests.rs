// SPDX-License-Identifier: MIT

use super::*;

const TODAY: Day = 20_000;

#[test]
fn the_day_beside_the_calendar_is_the_picked_one_or_the_last_with_work() {
    let idle = DayWork::default();
    let busy = DayWork {
        files: 3,
        commits: 0,
    };
    let days = [busy, idle, busy, idle, idle];
    let cases = [
        (&days[..], None, TODAY - 2),
        (&days[..], Some(TODAY - 1), TODAY - 1),
        (&days[..], Some(TODAY - 5), TODAY - 2),
        (&days[..], Some(TODAY + 1), TODAY - 2),
        (&[idle; 5][..], None, TODAY),
    ];
    for (days, picked, shown) in cases {
        assert_eq!(day_to_show(days, picked, TODAY), shown, "{picked:?}");
    }
    assert_eq!(work_on(&days, TODAY - 2, TODAY), busy);
    assert_eq!(work_on(&days, TODAY - 1, TODAY), idle);
}
