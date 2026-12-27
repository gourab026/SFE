// SPDX-License-Identifier: MIT

use super::*;

fn list(rows: usize) -> Rc<PagedList> {
    let list = PagedList::new(3, 0);
    list.show(&labels(rows));
    list
}

fn labels(rows: usize) -> Vec<gtk::Widget> {
    (0..rows)
        .map(|row| gtk::Label::new(Some(&row.to_string())).upcast())
        .collect()
}

/// The rows of the page that shows.
fn shown(list: &PagedList) -> Vec<String> {
    let page = list.rows.visible_child().expect("page");
    std::iter::successors(page.first_child(), WidgetExt::next_sibling)
        .filter_map(|row| row.downcast::<gtk::Label>().ok())
        .map(|label| label.text().into())
        .collect()
}

#[test]
fn a_list_is_read_page_by_page() {
    crate::test_support::gtk_test("ui::paged::tests::a_list_is_read_page_by_page", || {
        let list = list(7);
        assert_eq!(shown(&list), ["0", "1", "2"]);
        list.pager.next.emit_clicked();
        list.pager.next.emit_clicked();
        assert_eq!(shown(&list), ["6"]);
        assert_eq!(list.pager.shown.text(), "7–7 of 7");
        assert!(!list.pager.next.is_sensitive());
        list.pager.previous.emit_clicked();
        assert_eq!(shown(&list), ["3", "4", "5"]);
    });
}

#[test]
fn new_rows_keep_the_page_and_fewer_go_back_to_the_last() {
    crate::test_support::gtk_test(
        "ui::paged::tests::new_rows_keep_the_page_and_fewer_go_back_to_the_last",
        || {
            let list = list(7);
            list.go_to(4);
            list.show(&labels(9));
            assert_eq!(shown(&list), ["3", "4", "5"]);
            list.show(&labels(2));
            assert_eq!(shown(&list), ["0", "1"]);
            assert!(!list.pager.widget.is_visible(), "one page has none to turn");
            list.say("Nothing here");
            assert_eq!(shown(&list), ["Nothing here"]);
        },
    );
}
