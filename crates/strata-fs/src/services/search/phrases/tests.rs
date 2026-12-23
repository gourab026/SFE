// SPDX-License-Identifier: MIT

use super::*;

const MB: u64 = 1_000_000;

fn phrases(locale: &str) -> SearchPhrases {
    SearchPhrases::new(|key| {
        [locale, "en"].map(|locale| rust_i18n::t!(key, locale = locale).into_owned())
    })
}

fn filters(
    kinds: &[KindFilter],
    changed: Option<DateFilter>,
    size: Option<SizeFilter>,
) -> SearchFilters {
    SearchFilters {
        kinds: kinds.to_vec(),
        changed,
        size,
    }
}

#[test]
fn english_requests_become_filters_and_leave_the_name() {
    use KindFilter::{Images, Pdf, Videos};
    let week = Some(DateFilter::Days(7));
    for (query, text, expected) in [
        (
            "PDFs from last week over 10 MB",
            "",
            filters(&[Pdf], week, Some(SizeFilter::over(10 * MB))),
        ),
        (
            "Quarterly report PDFs modified in the last 3 months",
            "Quarterly report",
            filters(&[Pdf], Some(DateFilter::Days(90)), None),
        ),
        (
            "photos and videos from yesterday",
            "",
            filters(&[Images, Videos], Some(DateFilter::Yesterday), None),
        ),
        (
            "larger than 1.5 GiB, smaller than 4gb backup",
            "backup",
            filters(
                &[],
                None,
                Some(SizeFilter {
                    min: Some(1_610_612_736),
                    max: Some(4_000 * MB),
                }),
            ),
        ),
        (
            ">10mb",
            "",
            filters(&[], None, Some(SizeFilter::over(10 * MB))),
        ),
    ] {
        assert_eq!(
            phrases("en").read(query),
            ReadQuery {
                text: text.to_owned(),
                filters: expected
            },
            "{query}"
        );
    }
}

#[test]
fn ordinary_names_stay_names() {
    for query in [
        "pdf",
        "holiday photos",
        "today.md",
        "all-of-today",
        "over 10 monkeys",
        "last 0 days",
        "5\" screen",
    ] {
        assert_eq!(
            phrases("en").read(query),
            ReadQuery {
                text: query.to_owned(),
                filters: SearchFilters::default()
            },
            "{query}"
        );
    }
}

#[test]
fn quoted_words_are_a_name() {
    assert_eq!(
        phrases("en").read("\"last week\" pdf yesterday"),
        ReadQuery {
            text: "last week".to_owned(),
            filters: filters(&[KindFilter::Pdf], Some(DateFilter::Yesterday), None)
        }
    );
}

#[test]
fn every_language_reads_its_own_request_and_the_english_one() {
    let expected = filters(
        &[KindFilter::Pdf],
        Some(DateFilter::Days(7)),
        Some(SizeFilter::over(10 * MB)),
    );
    for (locale, query) in [
        ("fr", "PDF de la semaine dernière de plus de 10 Mo"),
        ("hu", "múlt heti PDF-ek 10 MB felett"),
        ("de", "PDFs von letzter Woche über 10 MB"),
        ("es", "PDF de la semana pasada de más de 10 MB"),
        ("ja", "先週の10MB以上のPDF"),
        ("pt-BR", "PDFs da semana passada com mais de 10 MB"),
        ("ko", "지난주의 10MB 이상 PDF"),
        ("vi", "tệp PDF từ tuần trước trên 10 MB"),
        ("it", "PDF della settimana scorsa oltre 10 MB"),
        ("ru", "PDF за прошлую неделю больше 10 МБ"),
        ("zh-CN", "上周大于10MB的PDF"),
        ("zh-TW", "上週大於 10 MB 的 PDF"),
    ] {
        let read = phrases(locale).read(query);
        assert_eq!(read.filters, expected, "{locale}: {query}");
        assert_eq!(
            phrases(locale)
                .read("PDFs from last week over 10 MB")
                .filters,
            expected,
            "{locale} reads English"
        );
        assert_eq!(read.text, "", "{locale}: {query}");
    }
}
