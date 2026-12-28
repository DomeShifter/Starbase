//! Card 340: one "today" in Drive. The chip Modified > Today, the group Today and the date in the
//! preview all go by the day of the person's own time zone, also where that isn't the day in UTC.

use starbase_design::{days, group::GroupBy};

use super::filepreview::FilePreview;
use super::grouping::{TEST_NOW, TEST_ZONE, local_day};
use super::{Backend, FileRow, Home, Item, View};

const HOUR: i64 = 3600;

struct Moment {
    place: &'static str,
    now: i64,
    /// Seconds ahead of UTC at a moment.
    zone: fn(i64) -> i64,
    /// How long today is there.
    hours: usize,
}

const fn utc(y: i64, m: i64, d: i64, h: i64) -> i64 {
    // Days since 1970 of a date in 2026 or on 1 January 2027.
    const BEFORE: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    (20_454 + (y - 2026) * 365 + BEFORE[m as usize - 1] + d - 1) * 24 * HOUR + h * HOUR
}

/// New York: summer time from 8 March to 1 November 2026.
fn new_york(at: i64) -> i64 {
    if (utc(2026, 3, 8, 7)..utc(2026, 11, 1, 6)).contains(&at) { -4 * HOUR } else { -5 * HOUR }
}

/// Moments at which the day in UTC is another one, and the days the clock changes.
fn moments() -> [Moment; 7] {
    let m = |place, now, zone, hours| Moment { place, now, zone, hours };
    [
        m("Los Angeles 17:00", utc(2026, 12, 17, 1), |_| -8 * HOUR, 24),
        m("Tokyo 08:00", utc(2026, 12, 16, 23), |_| 9 * HOUR, 24),
        m("London noon", utc(2026, 12, 16, 12), |_| 0, 24),
        m("Los Angeles, New Year's Eve", utc(2027, 1, 1, 3), |_| -8 * HOUR, 24),
        m("Tokyo, New Year's Day", utc(2026, 12, 31, 20), |_| 9 * HOUR, 24),
        m("New York, summer time begins", utc(2026, 3, 9, 2), new_york, 23),
        m("New York, summer time ends", utc(2026, 11, 2, 3), new_york, 25),
    ]
}

/// A folder with a file saved in every hour of the last three days and the next two.
fn home(now: i64) -> Home {
    let mut home = Home { view: Some(View::Mine("ada".into())), ..Home::default() };
    home.files = (-72..48)
        .map(|h| FileRow { id: format!("f{h}"), name: format!("f{h}.txt"), folder: "ada".into(), modified: now + h * HOUR, ..FileRow::default() })
        .collect();
    home
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// What a search finds with a choice of the Modified chip.
fn chip(home: &mut Home, when: u8) -> Vec<String> {
    home.finder.search = "f".into();
    home.filters.when = when;
    let got = home.contents().1.iter().map(|f| f.id.clone()).collect();
    home.finder.search.clear();
    sorted(got)
}

/// The files under the heading Today.
fn group(home: &mut Home) -> Vec<String> {
    home.set_group(Some(GroupBy::Date));
    let key = home.group_key().expect("a folder can be grouped by date");
    let items = home.files.iter().map(|f| Item::File(f.id.clone())).collect();
    let (items, heads) = home.group_items(&key, (&[], &home.files), items, true);
    let at = heads.iter().position(|g| g.words == "Today").expect("a group Today");
    let from: usize = heads[..at].iter().map(|g| g.n).sum();
    sorted(items[from..from + heads[at].n].iter().map(|i| if let Item::File(id) = i { id.clone() } else { String::new() }).collect())
}

fn preview_date(modified: i64) -> String {
    let p = FilePreview::open(&egui::Context::default(), &Backend::default(), "x", "a.txt", 10, modified, String::new(), (0, 1));
    p.details().into_iter().find(|(k, _)| *k == "Modified").unwrap().1
}

#[test]
fn the_chip_the_group_and_the_preview_have_one_today() {
    for Moment { place, now, zone, hours } in moments() {
        TEST_NOW.set(Some(now));
        TEST_ZONE.set(Some(zone));
        let mut home = home(now);
        let today = group(&mut home);
        assert_eq!(today.len(), hours, "{place}: a whole day of files");
        assert_eq!(chip(&mut home, 1), today, "{place}: chip against group");
        let iso = days::iso(local_day(now).unwrap());
        let shown = home.files.iter().filter(|f| preview_date(f.modified) == iso).map(|f| f.id.clone()).collect();
        assert_eq!(sorted(shown), today, "{place}: preview against group");
    }
}

/// This year begins at midnight on 1 January where the person is.
#[test]
fn this_year_begins_where_the_person_is() {
    for Moment { place, now, zone, .. } in moments() {
        TEST_NOW.set(Some(now));
        TEST_ZONE.set(Some(zone));
        let mut home = home(now);
        let year = days::ymd(local_day(now).unwrap()).0;
        let want = home.files.iter().filter(|f| days::ymd(local_day(f.modified).unwrap()).0 >= year).map(|f| f.id.clone()).collect();
        assert_eq!(chip(&mut home, 4), sorted(want), "{place}");
    }
}

/// A file without a date has none in the preview either, and is in no Today.
#[test]
fn no_date_is_not_a_day_in_1970() {
    assert_eq!(preview_date(0), "Unknown");
}
