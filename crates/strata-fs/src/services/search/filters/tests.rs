// SPDX-License-Identifier: MIT

use std::{fs::File, path::PathBuf, sync::mpsc::Receiver, time::Duration};

use super::*;
use crate::services::search::{
    RESULT_LIMIT, SearchEvent, SearchItem, SearchLimits, index_trees_with_exclusions,
};

/// Wednesday 14 May 2025, 15:30 local time.
fn now() -> glib::DateTime {
    glib::DateTime::from_local(2025, 5, 14, 15, 30, 0.0).expect("a real date")
}

fn at(year: i32, month: i32, day: i32, hour: i32) -> i64 {
    glib::DateTime::from_local(year, month, day, hour, 0, 0.0)
        .expect("a real date")
        .to_unix()
}

#[test]
fn dates_start_and_end_where_a_calendar_says() {
    for (filter, inside, outside) in [
        (DateFilter::Today, at(2025, 5, 14, 0), at(2025, 5, 13, 23)),
        (
            DateFilter::Yesterday,
            at(2025, 5, 13, 0),
            at(2025, 5, 14, 0),
        ),
        (
            DateFilter::Yesterday,
            at(2025, 5, 13, 23),
            at(2025, 5, 12, 23),
        ),
        (DateFilter::Days(7), at(2025, 5, 7, 16), at(2025, 5, 7, 15)),
        (
            DateFilter::ThisYear,
            at(2025, 1, 1, 0),
            at(2024, 12, 31, 23),
        ),
        (DateFilter::LastYear, at(2024, 1, 1, 0), at(2025, 1, 1, 0)),
    ] {
        let (from, to) = filter.seconds(&now()).expect("a range");
        assert!((from..to).contains(&inside), "{filter:?} takes {inside}");
        assert!(
            !(from..to).contains(&outside),
            "{filter:?} leaves {outside}"
        );
    }
}

/// The items of the settled answer to exactly this search.
fn answer(events: &Receiver<SearchEvent>, text: &str, wanted: &SearchFilters) -> Vec<SearchItem> {
    loop {
        let SearchEvent::Results {
            query,
            filters,
            items,
            indexing,
            ..
        } = events
            .recv_timeout(Duration::from_secs(10))
            .expect("an answer to the search");
        if query == text && filters == *wanted && !indexing {
            return items;
        }
    }
}

fn write(folder: &Path, name: &str, bytes: u64, age: Duration) -> PathBuf {
    let path = folder.join(name);
    let file = File::create(&path).expect("file");
    file.set_len(bytes).expect("size");
    file.set_modified(SystemTime::now() - age).expect("date");
    path
}

#[test]
fn a_search_lists_only_what_passes_and_newest_first_without_text() {
    let folder = tempfile::tempdir().expect("folder");
    let day = Duration::from_secs(86_400);
    let old = write(folder.path(), "invoice old.pdf", 5_000, day * 30);
    let small = write(folder.path(), "invoice small.pdf", 10, day);
    let big = write(folder.path(), "report big.PDF", 9_000, day * 2);
    let movie = write(folder.path(), "invoice.mp4", 9_000, day);
    std::fs::create_dir(folder.path().join("invoices.pdf")).expect("folder with a file's name");
    let (handle, events) = index_trees_with_exclusions(
        vec![folder.path().to_owned()],
        false,
        Vec::new(),
        SearchLimits::default(),
    );
    let pdf = SearchFilters {
        kinds: vec![KindFilter::Pdf],
        ..SearchFilters::default()
    };
    for (text, filters, expected) in [
        ("", pdf.clone(), vec![&small, &big, &old]),
        (
            "",
            SearchFilters {
                size: Some(SizeFilter::over(5_000)),
                ..SearchFilters::default()
            },
            vec![&movie, &big, &old],
        ),
        (
            "invoice",
            SearchFilters {
                changed: Some(DateFilter::Days(7)),
                ..pdf.clone()
            },
            vec![&small],
        ),
        (
            "",
            SearchFilters {
                kinds: vec![KindFilter::Folders],
                ..SearchFilters::default()
            },
            vec![&folder.path().join("invoices.pdf")],
        ),
    ] {
        handle.query_filtered(text, &filters, RESULT_LIMIT);
        let items = answer(&events, text, &filters);
        let found: Vec<_> = items.iter().map(|item| &item.path).collect();
        assert_eq!(found, expected, "{text:?} {filters:?}");
    }
}
