// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_weeks_start_on_a_monday_and_hold_today() {
    // 2023-11-13, a Monday.
    let monday = 19_674;
    for weekday in 0..WEEK {
        assert_eq!(first_day(monday + weekday), monday - 28);
    }
}

#[test]
fn picking_a_day_tells_which_one_and_filling_the_weeks_tells_nothing() {
    const NAME: &str = "ui::projects::calendar::tests::picking_a_day_tells_which_one_and_filling_the_weeks_tells_nothing";
    crate::test_support::gtk_test(NAME, || {
        let parent = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let calendar = Calendar::new(&parent, gtk::Label::new(None));
        let told = Rc::new(RefCell::new(Vec::new()));
        let picked = told.clone();
        calendar.connect_picked(move |day| picked.borrow_mut().push(day));
        let today = 19_676;
        let days = [DayWork::default(); 35];

        calendar.show(&days, today, today);
        calendar.show(&days, today, today - 1);
        assert!(told.borrow().is_empty());

        calendar.pick(today - 9);
        assert_eq!(*told.borrow(), [today - 9]);
    });
}
