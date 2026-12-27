// SPDX-License-Identifier: MIT

use super::*;
use crate::ui::days::today;

const DAY: i64 = 24 * 60 * 60;

fn work(files: u64, commits: usize) -> DayWork {
    DayWork { files, commits }
}

#[test]
fn commits_are_counted_on_their_day_and_older_ones_left_out() {
    let now = gtk::glib::DateTime::now_local().expect("now").to_unix();
    let days = work_by_day(
        &[4, 0, 2],
        [now, now, now - 2 * DAY, now - 9 * DAY],
        today(),
    );
    assert_eq!(days, [work(4, 1), work(0, 0), work(2, 2)]);
}

#[test]
fn files_or_commits_alone_make_a_busy_day() {
    let levels = [
        (work(0, 0), 0),
        (work(1, 0), 1),
        (work(9, 3), 2),
        (work(60, 1), 3),
        (work(0, 10), 4),
        (work(3_608, 0), 4),
    ];
    for (work, level) in levels {
        assert_eq!(work.level(), level, "{work:?}");
    }
}
