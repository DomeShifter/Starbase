//! Card 508: a typed date with no year means the year NEAREST to today, not this year's.
use crate::days::*;

fn d(y: i64, m: i64, dd: i64) -> i64 {
    day(y, m, dd)
}

#[test]
fn a_date_without_a_year_is_the_nearest_one() {
    // (today, typed, wanted)
    let cases = [
        (d(2026, 12, 23), "5 Jan", d(2027, 1, 5)),
        (d(2026, 12, 23), "28 Dec", d(2026, 12, 28)),
        (d(2026, 12, 31), "5 Jan", d(2027, 1, 5)),
        (d(2026, 12, 31), "28 Dec", d(2026, 12, 28)),
        (d(2027, 1, 1), "28 Dec", d(2026, 12, 28)),
        (d(2027, 1, 1), "5 Jan", d(2027, 1, 5)),
        // 5 Jan 2026 is 176 days back, 5 Jan 2027 is 189 ahead: the past is nearer.
        (d(2026, 6, 30), "5 Jan", d(2026, 1, 5)),
        (d(2026, 6, 30), "1 Jul", d(2026, 7, 1)),
        (d(2026, 6, 30), "1 Jun", d(2026, 6, 1)),
    ];
    for (today, text, want) in cases {
        assert_eq!(parse(text, today), Some(want), "{text} typed on {}", iso(today));
    }
}

#[test]
fn half_a_year_away_the_later_date_wins() {
    // 1 Jul 2026 to 1 Jan 2026 is 181 days, to 1 Jan 2027 is 184: the past is nearer.
    assert_eq!(parse("1 Jan", d(2026, 7, 1)), Some(d(2026, 1, 1)));
    // Exactly as near both ways (2028 is a leap year): the later date wins.
    let today = d(2028, 7, 2);
    assert_eq!(today - d(2028, 1, 1), d(2029, 1, 1) - today);
    assert_eq!(parse("1 Jan", today), Some(d(2029, 1, 1)));
}

#[test]
fn the_29th_of_february_is_the_nearest_year_that_has_it() {
    assert_eq!(parse("29 Feb", d(2026, 12, 23)), Some(d(2028, 2, 29)));
    assert_eq!(parse("29 Feb", d(2026, 1, 10)), Some(d(2024, 2, 29)));
    assert_eq!(parse("29 Feb", d(2028, 3, 1)), Some(d(2028, 2, 29)));
    assert_eq!(parse("30 Feb", d(2026, 12, 23)), None);
}

#[test]
fn a_typed_year_is_never_moved() {
    assert_eq!(parse("5 Jan 2026", d(2026, 12, 23)), Some(d(2026, 1, 5)));
    assert_eq!(parse("5/1/2026", d(2026, 12, 23)), Some(d(2026, 1, 5)));
}

#[test]
fn the_chip_reads_right_across_new_year() {
    assert_eq!(due("5 Jan", d(2026, 12, 23)).unwrap().words(), "Tue 5 Jan 2027");
    assert_eq!(due("28 Dec", d(2026, 12, 31)).unwrap().words(), "Overdue · 28 Dec");
    assert_eq!(due("28 Dec", d(2027, 1, 1)).unwrap().words(), "Overdue · 28 Dec 2026");
}
