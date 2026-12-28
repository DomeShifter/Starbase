//! Card 340: one "today" in Drive. The chip Modified > Today, the group Today and the date in the
//! preview all go by the day of the person's own time zone, also where that isn't the day in UTC.

use starbase_design::{days, group::GroupBy};

use super::filepreview::FilePreview;
use super::grouping::{TEST_NOW, TEST_ZONE, local_day};
use super::{Backend, FileRow, Home, Item, View};

const HOUR: i64 = 3600;

/// (hours ahead of UTC, now in UTC): 17:00 in Los Angeles, 08:00 in Tokyo, noon in London, and the
/// first and last hours of a year where UTC is in the other year.
fn moments() -> [(i64, i64); 5] {
    let utc = |y, m, d, h: i64| (days::day(y, m, d) - days::UNIX_EPOCH_DAY) * 86_400 + h * HOUR;
    [(-8, utc(2026, 12, 17, 1)), (9, utc(2026, 12, 16, 23)), (0, utc(2026, 12, 16, 12)), (-8, utc(2027, 1, 1, 3)), (9, utc(2026, 12, 31, 20))]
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
    let got = home.contents().1.into_iter().map(|f| f.id).collect();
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
    for (zone, now) in moments() {
        TEST_NOW.set(Some(now));
        TEST_ZONE.set(Some(zone * HOUR));
        let mut home = home(now);
        let today = group(&mut home);
        assert_eq!(today.len(), 24, "zone {zone}: a whole day of files");
        assert_eq!(chip(&mut home, 1), today, "zone {zone}, now {now}: chip against group");
        let iso = days::iso(local_day(now).unwrap());
        let shown = home.files.iter().filter(|f| preview_date(f.modified) == iso).map(|f| f.id.clone()).collect();
        assert_eq!(sorted(shown), today, "zone {zone}, now {now}: preview against group");
    }
}

/// This year begins at midnight on 1 January where the person is.
#[test]
fn this_year_begins_where_the_person_is() {
    for (zone, now) in moments() {
        TEST_NOW.set(Some(now));
        TEST_ZONE.set(Some(zone * HOUR));
        let mut home = home(now);
        let year = days::ymd(local_day(now).unwrap()).0;
        let want = home.files.iter().filter(|f| days::ymd(local_day(f.modified).unwrap()).0 >= year).map(|f| f.id.clone()).collect();
        assert_eq!(chip(&mut home, 4), sorted(want), "zone {zone}, now {now}");
    }
}

/// A file without a date has none in the preview either, and is in no Today.
#[test]
fn no_date_is_not_a_day_in_1970() {
    assert_eq!(preview_date(0), "Unknown");
}
