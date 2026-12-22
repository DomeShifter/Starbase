//! Card 348 H6a: the remembered sort order is still read and saved from its place in `listing::Sort`.

use super::driver::{Driver, FakeServer};
use crate::store::Store;

const KEY: &str = "starsheets_home_sort";

/// Drive opened by a person whose saved sort is `saved` (none = never chosen).
fn sort_after_start(saved: Option<&str>) -> (u8, bool, bool) {
    let s = FakeServer::new();
    if let Some(v) = saved {
        s.set_setting(KEY, v);
    }
    let d = Driver::drive(&s);
    assert_eq!(s.setting(KEY).as_deref(), saved, "opening Drive saves nothing");
    let sort = &d.home().sort;
    (sort.sort_by, sort.descending, sort.mixed)
}

#[test]
fn listing_sort_saved_before_the_move_is_still_read() {
    assert_eq!(sort_after_start(None), (0, false, false), "never chosen: name, A to Z, folders at the top");
    assert_eq!(sort_after_start(Some("110")), (1, true, false), "date, newest first");
    assert_eq!(sort_after_start(Some("201")), (2, false, true), "size, smallest first, folders mixed in");
    assert_eq!(sort_after_start(Some("910")), (2, true, false), "an unknown order counts as the last one");
    assert_eq!(sort_after_start(Some("x1")), (0, false, false), "an unreadable value: the default");
}

#[test]
fn listing_sort_is_saved_at_every_choice_in_the_same_form() {
    let s = FakeServer::new();
    let mut d = Driver::drive(&s);
    let ctx = d.h.ctx.clone();
    for (id, saved) in [
        ("sort.date", "110"),
        ("sort.flip", "100"),
        ("sort.folders", "101"),
        ("sort.size", "211"),
        ("sort.name", "001"),
    ] {
        d.home_mut().run_command(&ctx, id);
        assert_eq!(s.setting(KEY).as_deref(), Some(saved), "{id}");
    }
    let sort = &d.home().sort;
    assert_eq!((sort.sort_by, sort.descending, sort.mixed), (0, false, true), "and it is the order in force");
}
