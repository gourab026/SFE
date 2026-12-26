// SPDX-License-Identifier: MIT

use super::*;
use crate::ui::days::today;

const DAY: i64 = 24 * 60 * 60;

#[test]
fn commits_are_counted_on_their_day_and_older_ones_left_out() {
    let now = gtk::glib::DateTime::now_local().expect("now").to_unix();
    let days = work_by_day(
        &[4, 0, 2],
        &[now, now, now - 2 * DAY, now - 9 * DAY],
        today(),
    );
    let work = |files, commits| DayWork { files, commits };
    assert_eq!(days, [work(4, 1), work(0, 0), work(2, 2)]);
}
