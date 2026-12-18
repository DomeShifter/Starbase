//! Card 368 S3b: the giver rule (`lookalike_arrive::arriving_all`, `stack_keeper`,
//! `lost_with_bin`), one test per rule of the spec's table. Every "never" test first shows the
//! same read seeing the thing when it is allowed (its control).

use crate::lookalike_arrive::*;
use crate::lookalike_rule::Details;

const NOW: &str = "2026-12-17T12:00:00";
const OLD: &str = "2013-05-16T10:00:00";
const MID: &str = "2016-08-01T09:30:00";
const LATE: &str = "2019-06-03T18:00:00";

/// A file of mine that can take details and may go to the Bin, with nothing recorded.
fn file(path: &str) -> File {
    File {
        path: path.to_string(),
        can: Can { own: true, may_edit: true, writable: true },
        may_bin: true,
        entry: Some(path.bytes().fold(7u64, |e, b| e * 131 + u64::from(b))),
        marked: false,
        sorted: false,
        time: 100,
        vals: Vals::default(),
    }
}

impl File {
    fn date(mut self, d: &str) -> Self {
        self.vals.taken = Some(d.to_string());
        self
    }
    fn place(mut self, lat: f64, lon: f64) -> Self {
        (self.vals.lat, self.vals.lon) = (Some(lat), Some(lon));
        self
    }
    fn cam(mut self, make: &str) -> Self {
        (self.vals.make, self.vals.model) = (Some(make.to_string()), Some("X100".to_string()));
        self
    }
    /// Someone else's file: not in my space, not mine to edit or bin.
    fn ben(mut self) -> Self {
        self.can = Can { own: false, may_edit: false, writable: true };
        self.may_bin = false;
        self
    }
    /// Mine, but its folder takes no write.
    fn locked(mut self) -> Self {
        self.can.writable = false;
        self
    }
    fn star(mut self) -> Self {
        self.marked = true;
        self
    }
    fn in_sorted(mut self) -> Self {
        self.sorted = true;
        self
    }
    fn at(mut self, time: i64) -> Self {
        self.time = time;
        self
    }
}

fn col(version: usize, version_best: usize, files: Vec<File>) -> ColAll {
    ColAll { version, version_best, files, ..ColAll::default() }
}
fn one(version: usize, version_best: usize, f: File) -> ColAll {
    col(version, version_best, vec![f])
}
fn give(field: Field, from: usize) -> Give {
    Give { field, from, file: 0 }
}
fn plan(cols: &[ColAll], bin: &[bool]) -> Plan {
    arriving_all(cols, bin, NOW)
}
fn gets(p: &Plan, t: usize, f: Field) -> Option<usize> {
    p.added[t].iter().find(|g| g.field == f).map(|g| g.from)
}

/// E1: two kept versions lack a date, a binned copy has it: both get it.
#[test]
fn e1_two_kept_versions_both_get_the_date() {
    let cols = [one(0, 0, file("a.jpg")), one(1, 1, file("b.jpg")), one(1, 1, file("c.jpg").date(OLD))];
    let p = plan(&cols, &[false, false, true]);
    assert_eq!(p.added[0], vec![give(Field::Date, 2)]);
    assert_eq!(p.added[1], vec![give(Field::Date, 2)]);
    assert!(p.added[2].is_empty() && p.replaced.iter().all(Option::is_none), "{p:?}");
}

/// E2: no copy has a date: no date is written (the place still arrives: the control).
#[test]
fn e2_no_copy_has_a_date_nothing_is_written() {
    let cols = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").place(52.5, -2.5))];
    let p = plan(&cols, &[false, true]);
    assert_eq!(p.added[0], vec![give(Field::Place, 1)]);
    assert_eq!(gets(&p, 0, Field::Date), None);
    assert!(p.replaced.iter().all(Option::is_none));
}

/// E3 / Q3: the others disagree: the earliest date wins, whoever holds it (here Ben's copy,
/// ranked last and kept).
#[test]
fn e3_the_earliest_date_wins_whoever_holds_it() {
    let cols =
        [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").date(LATE)), one(0, 0, file("c.jpg").date(MID)), one(0, 0, file("d.jpg").ben().date(OLD))];
    assert_eq!(plan(&cols, &[false, true, true, false]).added[0], vec![give(Field::Date, 3)]);
    // Without Ben's copy the earliest of the rest wins, not the best-ranked.
    assert_eq!(plan(&cols[..3], &[false, true, true]).added[0], vec![give(Field::Date, 2)]);
}

/// E3 / Q3: the most exact place wins, as the old merge ranks places: one with a height first,
/// then the one written with more decimal places. Never the first found.
#[test]
fn e3_the_most_exact_place_wins() {
    let mut high = file("d.jpg").place(52.123, -2.234);
    high.vals.alt = Some(120.0);
    let cols =
        [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").place(52.1, -2.2)), one(0, 0, file("c.jpg").place(52.12345, -2.23456)), one(0, 0, high)];
    assert_eq!(plan(&cols[..3], &[false, true, true]).added[0], vec![give(Field::Place, 2)], "more decimal places");
    assert_eq!(plan(&cols, &[false, true, true, true]).added[0], vec![give(Field::Place, 3)], "a height recorded");
    assert_eq!(plan(&cols[..2], &[false, true]).added[0], vec![give(Field::Place, 1)], "the only one");
}

/// P5a: a tie goes to my own copy before someone else's, then to the best-ranked.
#[test]
fn e3_a_tie_goes_to_his_own_copy_then_the_best_ranked() {
    let cols = [
        one(0, 0, file("a.jpg")),
        one(0, 0, file("b.jpg").ben().date(OLD).place(1.5, 2.5)),
        one(0, 0, file("c.jpg").date(OLD).place(3.5, 4.5)),
        one(0, 0, file("d.jpg").date(OLD).place(5.5, 6.5)),
    ];
    assert_eq!(plan(&cols, &[false, false, true, true]).added[0], vec![give(Field::Date, 2), give(Field::Place, 2)]);
    // Ben's copy alone gives both: it lost the tie, it was not shut out.
    assert_eq!(plan(&cols[..2], &[false, false]).added[0], vec![give(Field::Date, 1), give(Field::Place, 1)]);
}

/// P5a: the camera is the one of the copy the date came from, if it records one; otherwise the
/// best-ranked copy's.
#[test]
fn e3_the_camera_follows_the_copy_the_date_came_from() {
    let cols = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").cam("Canon")), one(0, 0, file("c.jpg").date(OLD).cam("Fuji"))];
    assert_eq!(plan(&cols, &[false, true, true]).added[0], vec![give(Field::Date, 2), give(Field::Camera, 2)]);
    // The date's copy records no camera: the best-ranked copy that does.
    let bare = [cols[0].clone(), cols[1].clone(), one(0, 0, file("c.jpg").date(OLD)), one(0, 0, file("d.jpg").cam("Fuji"))];
    assert_eq!(plan(&bare, &[false, true, true, true]).added[0], vec![give(Field::Date, 2), give(Field::Camera, 1)]);
    // No date arrives (the kept copy has one, and nothing replaces it): the best-ranked.
    let dated = [one(0, 0, file("a.jpg").date(OLD)), cols[1].clone(), cols[2].clone()];
    assert_eq!(plan(&dated, &[false, true, true]).added[0], vec![give(Field::Camera, 1)]);
}

/// E4 / Q4: an earlier date on a copy going to the Bin replaces the kept copy's later one.
#[test]
fn e4_an_earlier_date_on_a_binned_copy_replaces() {
    let cols = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").date(OLD))];
    let p = plan(&cols, &[false, true]);
    assert_eq!(p.replaced, vec![Some(give(Field::Date, 1)), None]);
    assert!(p.added[0].is_empty(), "a replace is not also a fill: {p:?}");
}

/// E4: a later date never replaces.
#[test]
fn e4_a_later_date_never_replaces() {
    let later = [one(0, 0, file("a.jpg").date(OLD)), one(0, 0, file("b.jpg").date(LATE))];
    let earlier = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").date(OLD))];
    assert_eq!(plan(&earlier, &[false, true]).replaced[0], Some(give(Field::Date, 1)), "control");
    assert_eq!(plan(&later, &[false, true]).replaced, vec![None, None]);
}

/// E4 / P14: a copy that stays never replaces: a kept copy, and someone else's file in a ticked
/// column (it is never binned).
#[test]
fn e4_a_copy_that_stays_never_replaces() {
    let cols = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").date(OLD))];
    assert_eq!(plan(&cols, &[false, true]).replaced[0], Some(give(Field::Date, 1)), "control: binned");
    assert_eq!(plan(&cols, &[false, false]).replaced, vec![None, None], "kept");
    let bens = [cols[0].clone(), one(0, 0, file("b.jpg").ben().date(OLD))];
    assert_eq!(plan(&bens, &[false, true]).replaced, vec![None, None], "Ben's file stays whatever the tick");
    let held = [cols[0].clone(), one(0, 0, File { may_bin: false, ..file("b.jpg").date(OLD) })];
    assert_eq!(plan(&held, &[false, true]).replaced, vec![None, None], "a file I may not bin stays");
}

/// E31: both dates on the same calendar day: not replaced (the time could be lost).
#[test]
fn e4_the_same_day_never_replaces() {
    let day_before = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").date("2019-06-02T07:00:00"))];
    assert_eq!(plan(&day_before, &[false, true]).replaced[0], Some(give(Field::Date, 1)), "control");
    let same_day = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").date("2019-06-03T07:00:00"))];
    assert_eq!(plan(&same_day, &[false, true]).replaced, vec![None, None]);
}

/// P5b: the same instant written in two time zones is not an earlier date, even when the
/// written day differs.
#[test]
fn e4_a_time_zone_only_difference_never_replaces() {
    let kept = file("a.jpg").date("2019-06-03T01:00:00+02:00");
    let hour_before = [one(0, 0, kept.clone()), one(0, 0, file("b.jpg").date("2019-06-02T22:00:00+00:00"))];
    assert_eq!(plan(&hour_before, &[false, true]).replaced[0], Some(give(Field::Date, 1)), "control");
    let same_instant = [one(0, 0, kept), one(0, 0, file("b.jpg").date("2019-06-02T23:00:00+00:00"))];
    assert_eq!(plan(&same_instant, &[false, true]).replaced, vec![None, None]);
}

/// E30: a date the person typed is never replaced.
#[test]
fn e4_a_typed_date_is_never_replaced() {
    let mut cols = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").date(OLD))];
    assert_eq!(plan(&cols, &[false, true]).replaced[0], Some(give(Field::Date, 1)), "control");
    cols[0].typed = true;
    assert_eq!(plan(&cols, &[false, true]).replaced, vec![None, None]);
}

/// E28: several binned copies have earlier dates: the earliest wins, one replace per kept copy.
#[test]
fn e28_the_earliest_of_several_binned_dates_wins() {
    let cols = [
        one(0, 0, file("a.jpg").date(LATE)),
        one(0, 0, file("b.jpg").date(MID)),
        one(0, 0, file("c.jpg").date(OLD)),
        one(0, 0, file("d.jpg").date(MID)),
    ];
    assert_eq!(plan(&cols, &[false, true, true, true]).replaced, vec![Some(give(Field::Date, 2)), None, None, None]);
}

/// E29: a camera's never-set clock is never copied and never replaces; an old real date is.
#[test]
fn e29_an_unset_clock_never_wins() {
    for unset in ["1970-01-01T00:00:00", "1980-01-01T00:00:00", "2000-01-01T00:00:00", "2000-01-01T00:00:00+01:00", "0000-01-01T00:00:00"] {
        let fill = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").date(unset)), one(0, 0, file("c.jpg").date(LATE))];
        assert_eq!(plan(&fill, &[false, true, true]).added[0], vec![give(Field::Date, 2)], "{unset} fills nothing");
        let swap = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").date(unset))];
        assert_eq!(plan(&swap, &[false, true]).replaced, vec![None, None], "{unset} replaces nothing");
    }
    // A scan dated 1962 is a real date: it fills and it replaces.
    let scan = "1962-07-04T00:00:00";
    let fill = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").date(scan)), one(0, 0, file("c.jpg").date(LATE))];
    assert_eq!(plan(&fill, &[false, true, true]).added[0], vec![give(Field::Date, 1)]);
    let swap = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").date(scan))];
    assert_eq!(plan(&swap, &[false, true]).replaced[0], Some(give(Field::Date, 1)));
}

/// E29: a date in the future is never copied and never replaces; without a readable "now" no
/// date is used at all.
#[test]
fn e29_a_future_date_never_wins() {
    let past = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").date("2026-12-17T11:59:59"))];
    assert_eq!(plan(&past, &[false, true]).added[0], vec![give(Field::Date, 1)], "control: a minute ago");
    let future = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").date("2031-01-01T10:00:00"))];
    assert!(plan(&future, &[false, true]).added[0].is_empty());
    let swap = [one(0, 0, file("a.jpg").date("2040-01-01T10:00:00")), one(0, 0, file("b.jpg").date("2031-01-01T10:00:00"))];
    assert_eq!(plan(&swap, &[false, true]).replaced, vec![None, None]);
    assert!(arriving_all(&past, &[false, true], "not a time").added[0].is_empty(), "no clock, no date");
}

/// E32: a binned copy earlier than two kept versions replaces both.
#[test]
fn e32_a_binned_copy_earlier_than_both_kept_replaces_both() {
    let cols = [one(0, 0, file("a.jpg").date(MID)), one(1, 1, file("b.jpg").date(LATE)), one(1, 1, file("c.jpg").date(OLD))];
    let p = plan(&cols, &[false, false, true]);
    assert_eq!(p.replaced, vec![Some(give(Field::Date, 2)), Some(give(Field::Date, 2)), None]);
    let both = vec![Move { to: 0, field: Field::Date, replace: true }, Move { to: 1, field: Field::Date, replace: true }];
    assert_eq!(moves_from_all(&p, 2), both);
    assert!(moves_from_all(&p, 0).is_empty(), "a kept copy that gives nothing moves nothing");
}

/// Spec S9: a make without a model is never filled over; a date the kept copy has is never
/// filled over either. Lead, 18 Dec 06:05Z: half a place (a latitude, a longitude or a height
/// alone) is NO place: a giver's whole place fills it.
#[test]
fn s9_part_of_a_camera_is_never_replaced_and_half_a_place_is_filled() {
    let mut half = file("a.jpg");
    half.vals.lat = Some(52.1);
    half.vals.make = Some("Canon".to_string());
    let full = file("b.jpg").date(OLD).place(52.12345, -2.23456).cam("Fuji");
    let p = plan(&[one(0, 0, half.clone()), one(0, 0, full.clone())], &[false, true]);
    assert_eq!(p.added[0], vec![give(Field::Date, 1), give(Field::Place, 1)], "the camera it has part of is not filled; its half place is");
    for (lat, lon, alt) in [(None, Some(-2.2), None), (None, None, Some(120.0)), (Some(52.1), None, Some(120.0))] {
        (half.vals.lat, half.vals.lon, half.vals.alt) = (lat, lon, alt);
        let p = plan(&[one(0, 0, half.clone()), one(0, 0, full.clone())], &[false, true]);
        assert!(p.added[0].contains(&give(Field::Place, 1)), "half a place is filled: {lat:?} {lon:?} {alt:?}");
    }
    // Control: a whole place of its own is never filled over.
    (half.vals.lat, half.vals.lon, half.vals.alt) = (Some(52.1), Some(-2.2), None);
    let p = plan(&[one(0, 0, half), one(0, 0, full.clone())], &[false, true]);
    assert_eq!(p.added[0], vec![give(Field::Date, 1)], "a whole place stays");
    // A date it has: a kept giver's earlier one is neither added nor written over it.
    let p = plan(&[one(0, 0, file("a.jpg").date(LATE)), one(0, 0, full)], &[false, false]);
    assert_eq!(p.added[0], vec![give(Field::Place, 1), give(Field::Camera, 1)]);
    assert_eq!(p.replaced, vec![None, None]);
}

/// E6: someone else's copy may give a date, place or camera; it never receives and never
/// replaces, kept or ticked.
#[test]
fn e6_bens_copy_gives_and_never_receives_or_replaces() {
    let cols = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").ben().date(OLD).place(52.5, -2.5)), one(0, 0, file("c.jpg").date(MID).cam("Fuji"))];
    let p = plan(&cols, &[false, false, true]);
    assert_eq!(p.added[0], vec![give(Field::Date, 1), give(Field::Place, 1), give(Field::Camera, 2)], "Ben's copy gives");
    assert!(p.added[1].is_empty(), "Ben's copy lacks a camera and still gets none: {p:?}");
    assert_eq!((p.keeper[1], p.replaced[1]), (None, None));
    // Ben's later date is never replaced; mine beside it is (the control).
    let cols = [one(0, 0, file("a.jpg").date(LATE)), one(0, 0, file("b.jpg").ben().date(LATE)), one(0, 0, file("c.jpg").date(OLD))];
    assert_eq!(plan(&cols, &[false, false, true]).replaced, vec![Some(give(Field::Date, 2)), None, None]);
}

/// E7 / M9: a column still being read gives nothing, receives nothing and bins nothing; so does
/// a column the ticks do not cover.
#[test]
fn e7_a_column_still_being_read_gives_nothing() {
    let mut cols = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").date(OLD).place(52.5, -2.5)), one(0, 0, file("c.jpg").date(LATE))];
    assert_eq!(plan(&cols, &[false, true, true]).added[0], vec![give(Field::Date, 1), give(Field::Place, 1)], "control: read");
    cols[1].unread = true;
    assert_eq!(plan(&cols, &[false, true, true]).added[0], vec![give(Field::Date, 2)]);
    assert_eq!(plan(&cols, &[false, false, true]).added[0], vec![give(Field::Date, 2)], "kept or ticked alike");
    // As the receiver: a stack of two, still being read, takes nothing and keeps both files.
    let mut stack = [col(0, 0, vec![file("a.jpg"), file("a2.jpg")]), one(0, 0, file("b.jpg").date(OLD))];
    let p = plan(&stack, &[false, true]);
    assert_eq!((p.keeper[0], p.stack_bin[0].clone(), p.added[0].clone()), (Some(0), vec![1], vec![give(Field::Date, 1)]), "control: read");
    stack[0].unread = true;
    let p = plan(&stack, &[false, true]);
    assert_eq!((p.keeper[0], p.stack_bin[0].clone(), p.added[0].clone()), (None, vec![], vec![]));
    // A column the ticks do not cover is out of play.
    stack[0].unread = false;
    let p = plan(&stack, &[false]);
    assert!(p.added[0].is_empty() && p.added[1].is_empty(), "{p:?}");
}

/// E11: a version of one file is kept and receives missing details like any kept copy.
#[test]
fn e11_a_version_of_one_file_receives() {
    let cols = [one(0, 0, file("a.jpg").date(OLD)), one(0, 0, file("b.jpg")), one(1, 2, file("c.jpg"))];
    let p = plan(&cols, &[false, true, false]);
    assert_eq!(p.added[2], vec![give(Field::Date, 0)]);
}

/// E16: a copy he unticked next to a kept best is a kept copy: it is filled too.
#[test]
fn e16_an_unticked_copy_next_to_a_kept_best_is_filled() {
    let cols = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg")), one(0, 0, file("c.jpg").date(OLD))];
    let p = plan(&cols, &[false, false, true]);
    assert_eq!((p.added[0].clone(), p.added[1].clone()), (vec![give(Field::Date, 2)], vec![give(Field::Date, 2)]));
}

/// Rule 8 / P5: a moment photo (a different picture) gives nothing and gets nothing.
#[test]
fn a_moment_photo_gives_and_gets_nothing() {
    let mut cols = [one(0, 0, file("a.jpg")), one(1, 1, file("b.jpg").date(OLD).place(52.5, -2.5))];
    assert_eq!(plan(&cols, &[false, true]).added[0], vec![give(Field::Date, 1), give(Field::Place, 1)], "control: not a moment");
    cols[1].moment = true;
    assert!(plan(&cols, &[false, true]).added[0].is_empty(), "ticked, it gives nothing");
    assert!(plan(&cols, &[false, false]).added[0].is_empty(), "kept, it gives nothing");
    // As the receiver.
    cols[1].moment = false;
    cols[0].moment = true;
    assert!(plan(&cols, &[false, true]).added[0].is_empty(), "it gets nothing");
    // Its later date is not replaced either.
    let mut dated = [one(0, 0, file("a.jpg").date(LATE)), one(1, 1, file("b.jpg").date(OLD))];
    assert_eq!(plan(&dated, &[false, true]).replaced[0], Some(give(Field::Date, 1)), "control");
    dated[0].moment = true;
    assert_eq!(plan(&dated, &[false, true]).replaced, vec![None, None]);
}

/// P5: a kept copy gives like a binned one, and nothing about it changes.
#[test]
fn a_kept_giver_gives_and_is_unchanged() {
    let cols = [one(0, 0, file("a.jpg")), one(1, 1, file("b.jpg").date(OLD).place(52.5, -2.5).cam("Fuji"))];
    let p = plan(&cols, &[false, false]);
    assert_eq!(p.added[0], vec![give(Field::Date, 1), give(Field::Place, 1), give(Field::Camera, 1)]);
    assert_eq!((p.keeper[1], p.added[1].clone(), p.replaced[1], p.stack_bin[1].clone()), (Some(0), vec![], None, vec![]));
    assert!(moves_from_all(&p, 1).iter().all(|m| m.to == 0 && !m.replace) && moves_from_all(&p, 1).len() == 3);
}

/// A copy of mine that cannot take details (its folder takes no write, or I may not edit it)
/// never receives.
#[test]
fn a_copy_he_cannot_write_never_receives() {
    let giver = one(0, 0, file("b.jpg").date(OLD));
    assert_eq!(plan(&[one(0, 0, file("a.jpg")), giver.clone()], &[false, true]).added[0], vec![give(Field::Date, 1)], "control");
    let p = plan(&[one(0, 0, file("a.jpg").locked()), giver.clone()], &[false, true]);
    assert_eq!((p.keeper[0], p.added[0].clone()), (Some(0), vec![]), "it is the file kept, and it is not written");
    let mut view_only = file("a.jpg");
    view_only.can.may_edit = false;
    assert!(plan(&[one(0, 0, view_only), giver], &[false, true]).added[0].is_empty());
}

/// P13: which file a kept stack keeps: the first difference decides, in this order.
#[test]
fn stack_keeper_each_step_decides_in_order() {
    let pick = |files: &[File]| stack_keeper(files).map(|i| files[i].path.clone());
    let got = |p: &str| Some(p.to_string());
    // 1: a file that can take details, before a starred, sorted, older one that can't.
    assert_eq!(pick(&[file("x.jpg").locked().star().in_sorted().at(1), file("y.jpg").at(900)]), got("y.jpg"));
    // 2: a starred or album file, before a sorted, older one.
    assert_eq!(pick(&[file("x.jpg").in_sorted().at(1), file("y.jpg").star().at(900)]), got("y.jpg"));
    // 3: a sorted folder, before an older file in an unsorted one.
    assert_eq!(pick(&[file("x.jpg").at(1), file("y.jpg").in_sorted().at(900)]), got("y.jpg"));
    // 4: the oldest file.
    assert_eq!(pick(&[file("x.jpg").at(900), file("y.jpg").at(1)]), got("y.jpg"));
    // 5: the first by path.
    assert_eq!(pick(&[file("y.jpg"), file("x.jpg")]), got("x.jpg"));
}

/// P13: the order the files arrive in never decides.
#[test]
fn stack_keeper_shuffled_input_same_answer() {
    let files = vec![
        file("e.jpg").at(5),
        file("d.jpg").star().at(9),
        file("c.jpg").star().in_sorted().at(7),
        file("b.jpg").star().in_sorted().at(7),
        file("a.jpg").ben().at(1),
    ];
    for turn in 0..files.len() {
        let mut f = files.clone();
        f.rotate_left(turn);
        assert_eq!(stack_keeper(&f).map(|i| f[i].path.as_str()), Some("b.jpg"), "turned by {turn}");
        f.reverse();
        assert_eq!(stack_keeper(&f).map(|i| f[i].path.as_str()), Some("b.jpg"), "turned by {turn}, reversed");
    }
}

/// P13: someone else's file is never the one kept for me; no file of mine = none.
#[test]
fn stack_keeper_never_picks_bens_file() {
    let mut view_only = file("mine.jpg").at(900);
    view_only.can.may_edit = false;
    // Ben's is starred, sorted and older, and mine cannot take details: still mine.
    assert_eq!(stack_keeper(&[file("ben.jpg").ben().star().in_sorted().at(1), view_only]), Some(1));
    assert_eq!(stack_keeper(&[file("ben.jpg").ben(), file("ben2.jpg").ben()]), None);
    assert_eq!(stack_keeper(&[]), None);
}

/// P13: of a kept stack only my other identical files go: never someone else's, one I may not
/// bin, a second name of the kept file's disk entry, or a file whose disk entry is not known.
#[test]
fn a_kept_stack_bins_only_his_other_identical_files() {
    let kept = file("a.jpg").star();
    let files = vec![
        kept.clone(),
        file("b.jpg"),
        file("c.jpg").ben(),
        File { may_bin: false, ..file("d.jpg") },
        File { entry: kept.entry, ..file("e.jpg") },
        File { entry: None, ..file("f.jpg") },
    ];
    let p = plan(&[col(0, 0, files.clone())], &[false]);
    assert_eq!((p.keeper[0], p.stack_bin[0].clone()), (Some(0), vec![1]));
    // The kept file's own disk entry not known: nothing goes.
    let mut blind = files;
    blind[0].entry = None;
    assert!(plan(&[col(0, 0, blind)], &[false]).stack_bin[0].is_empty());
    // A ticked column is binned by its tick, not by this rule.
    assert!(plan(&[one(0, 0, file("k.jpg")), col(0, 0, vec![file("a.jpg"), file("b.jpg")])], &[false, true]).stack_bin[1].is_empty());
}

/// P13 / E23: a date that sits on a file of the stack that goes arrives on the one file first;
/// an earlier one replaces the one file's later date.
#[test]
fn a_stack_date_on_a_file_that_goes_arrives_on_the_one_file() {
    let stack = col(0, 0, vec![file("a.jpg").star(), file("b.jpg").date(OLD), file("c.jpg")]);
    let p = plan(&[stack], &[false]);
    assert_eq!((p.keeper[0], p.stack_bin[0].clone()), (Some(0), vec![1, 2]));
    assert_eq!(p.added[0], vec![Give { field: Field::Date, from: 0, file: 1 }]);
    let stack = col(0, 0, vec![file("a.jpg").star().date(LATE), file("b.jpg").date(OLD), file("c.jpg")]);
    let p = plan(&[stack], &[false]);
    assert_eq!(p.replaced[0], Some(Give { field: Field::Date, from: 0, file: 1 }));
}

/// The order the files of a stack arrive in changes nothing: the same files are kept, binned,
/// given from and written, by path.
#[test]
fn shuffled_files_same_plan() {
    let cols = vec![
        col(0, 0, vec![file("a1.jpg").star(), file("a2.jpg").place(52.5, -2.5), file("a3.jpg")]),
        col(0, 0, vec![file("b1.jpg").date(MID).cam("Fuji"), file("b2.jpg").date(MID), file("b3.jpg").ben().date(MID)]),
        col(1, 2, vec![file("c2.jpg").date(LATE), file("c1.jpg").date(LATE).in_sorted()]),
        col(1, 2, vec![file("d1.jpg").date(OLD), file("d2.jpg").date(OLD)]),
    ];
    let bin = [false, true, false, true];
    // Every decision of the plan, with files named by path.
    let named = |cols: &[ColAll]| {
        let p = plan(cols, &bin);
        let path = |c: usize, i: usize| cols[c].files[i].path.clone();
        let mut out = Vec::new();
        for t in 0..cols.len() {
            out.push(format!("keeps {:?}", p.keeper[t].map(|k| path(t, k))));
            let mut gone: Vec<String> = p.stack_bin[t].iter().map(|&i| path(t, i)).collect();
            gone.sort();
            out.push(format!("bins {gone:?}"));
            out.extend(p.added[t].iter().map(|g| format!("adds {:?} from {}", g.field, path(g.from, g.file))));
            out.extend(p.replaced[t].iter().map(|g| format!("replaces from {}", path(g.from, g.file))));
        }
        out
    };
    let straight = named(&cols);
    for line in
        ["keeps Some(\"c1.jpg\")", "bins [\"a2.jpg\", \"a3.jpg\"]", "adds Date from d1.jpg", "adds Camera from b1.jpg", "replaces from d1.jpg"]
    {
        assert!(straight.contains(&line.to_string()), "{line} missing in {straight:?}");
    }
    let mut turned = cols.clone();
    for c in &mut turned {
        c.files.reverse();
    }
    assert_eq!(named(&turned), straight);
}

/// With one copy kept, single files and no earlier date, the new rule gives what today's does.
#[test]
fn arriving_all_equals_arriving_when_one_copy_is_kept_and_no_date_is_earlier() {
    let cols = [one(0, 0, file("a.jpg")), one(0, 0, file("b.jpg").date(MID).cam("Fuji")), one(0, 0, file("c.jpg").date(MID).place(52.5, -2.5))];
    let bin = [false, true, true];
    let old_cols: Vec<Col> = cols.iter().map(ColAll::as_col).collect();
    assert!(old_cols[0].mine && old_cols[0].has == Details::default(), "{old_cols:?}");
    assert_eq!(old_cols[1].details, Details { date: true, place: false, camera: true });
    let old: Vec<Vec<(Field, usize)>> = arriving(&old_cols, &bin).iter().map(|l| l.iter().map(|a| (a.field, a.from)).collect()).collect();
    let p = plan(&cols, &bin);
    let new: Vec<Vec<(Field, usize)>> = p.added.iter().map(|l| l.iter().map(|g| (g.field, g.from)).collect()).collect();
    assert_eq!(old[0], vec![(Field::Date, 1), (Field::Place, 2), (Field::Camera, 1)]);
    assert_eq!(new, old);
    assert!(p.replaced.iter().all(Option::is_none));
}

/// P12: he ticked the only copy that can be written: what it holds reaches no kept copy.
#[test]
fn lost_with_bin_he_ticked_the_only_writable_copy() {
    let ticked = one(0, 0, file("b.jpg").date(OLD).place(52.5, -2.5));
    let lost = |kept: File| lost_with_bin(&[one(0, 0, kept), ticked.clone()], &[false, true], NOW);
    let none = Details::default();
    assert_eq!(lost(file("a.jpg")), vec![none, none], "control: it arrives on the kept copy");
    assert_eq!(lost(file("a.jpg").locked()), vec![none, Details { date: true, place: true, camera: false }]);
    // The kept copy can't be written but has a date of its own: only the place is lost.
    assert_eq!(lost(file("a.jpg").locked().date(LATE))[1], Details { date: false, place: true, camera: false });
    // Ben's file in a ticked column stays, so nothing goes with it.
    assert_eq!(lost_with_bin(&[one(0, 0, file("a.jpg").locked()), one(0, 0, file("b.jpg").ben().date(OLD))], &[false, true], NOW), vec![none, none]);
}

/// Card 368 S3c (data review of #1208): a date that is no date (a camera's never-set clock, a
/// date in the future, text that does not read: the rule's own `usable_date`) is never given,
/// so it is not lost with its copy either. Its place still is.
#[test]
fn lost_with_bin_a_date_that_is_no_date_is_not_lost() {
    let lost = |date: &str| {
        lost_with_bin(&[one(0, 0, file("a.jpg").locked()), one(0, 0, file("b.jpg").date(date).place(52.5, -2.5))], &[false, true], NOW)[1]
    };
    assert_eq!(lost(OLD), Details { date: true, place: true, camera: false }, "control: a real date is lost");
    for junk in
        ["1970-01-01T00:00:00", "1980-01-01T00:00:00", "2000-01-01T00:00:00", "0000-00-00T00:00:00", "2099-01-01T10:00:00", "not a date at all"]
    {
        assert_eq!(lost(junk), Details { date: false, place: true, camera: false }, "{junk}");
    }
    // Both edges of "future" for a date without a zone: 14 hours after now still counts, later does not.
    assert!(lost("2026-12-18T02:00:00").date, "now + 14 h is a date");
    assert!(!lost("2026-12-18T02:00:01").date, "later than now + 14 h is no date");
}

/// P12: only moment photos stay: a different picture's date does not stand in for the one going.
#[test]
fn lost_with_bin_only_moment_photos_stay() {
    let mut cols = [one(0, 0, file("a.jpg").date(LATE)), one(1, 1, file("b.jpg").date(LATE))];
    let none = Details::default();
    assert_eq!(lost_with_bin(&cols, &[false, true], NOW), vec![none, none], "control: a kept copy has a date");
    cols[0].moment = true;
    assert_eq!(lost_with_bin(&cols, &[false, true], NOW), vec![none, Details { date: true, place: false, camera: false }]);
}

/// Card 368 S8-1, E25: two names of one disk entry are never binned, also when neither is the
/// one file (binning both names would take the picture away). Another identical file of mine
/// with its own entry still goes (the positive control in the same stack).
#[test]
fn two_names_of_one_entry_never_go_even_when_neither_is_the_one_file() {
    let kept = file("a.jpg").star();
    let twin = file("b.jpg");
    let files = vec![kept, twin.clone(), File { entry: twin.entry, ..file("c.jpg") }, file("d.jpg")];
    let p = plan(&[col(0, 0, files)], &[false]);
    assert_eq!((p.keeper[0], p.stack_bin[0].clone()), (Some(0), vec![3]));
}
