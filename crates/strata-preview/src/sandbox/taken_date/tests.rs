// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn dates_from_the_helper_are_checked_again() {
    let read = |json: &str| TakenDate::from_json(json.as_bytes());
    assert_eq!(read("{}"), Ok(TakenDate::default()));
    let taken =
        read(r#"{"clock":{"year":2024,"month":2,"day":29,"hour":23,"minute":59,"second":60}}"#)
            .expect("a leap day");
    assert_eq!(
        taken.clock.map(|clock| (clock.year, clock.month)),
        Some((2024, 2))
    );
    for impossible in [
        r#"{"clock":{"year":0,"month":0,"day":0,"hour":0,"minute":0,"second":0}}"#,
        r#"{"clock":{"year":2024,"month":13,"day":1,"hour":0,"minute":0,"second":0}}"#,
        r#"{"unix_seconds":-1}"#,
        r#"{"unix_seconds":9223372036854775807}"#,
    ] {
        assert_eq!(read(impossible), Ok(TakenDate::default()), "{impossible}");
    }
    assert!(read("2024").is_err());
    assert!(read(&format!("{{{}}}", " ".repeat(300))).is_err());
}
