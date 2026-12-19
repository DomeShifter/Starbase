//! Card 368 S12-B (James 19 Dec, "Date taken only"): Keep gives the group's earliest date taken
//! to every version's kept copy. P14 now also takes the earlier date of a KEPT copy of another
//! version (not only of a copy that goes to the Bin). Every "never" test first shows the same
//! read seeing the replace when it is allowed (its control).

use crate::lookalike_arrive::*;

const NOW: &str = "2026-12-17T12:00:00";
const OLD: &str = "2013-05-16T10:00:00";
const MID: &str = "2016-08-01T09:30:00";
const LATE: &str = "2019-06-03T18:00:00";

/// A file of mine that can take details and may go to the Bin, dated `date`.
fn file(path: &str, date: &str) -> File {
    File {
        path: path.to_string(),
        can: Can { own: true, may_edit: true, writable: true },
        may_bin: true,
        entry: Some(path.bytes().fold(7u64, |e, b| e.wrapping_mul(131).wrapping_add(u64::from(b)))),
        time: 100,
        vals: Vals { taken: Some(date.to_string()), ..Vals::default() },
        ..File::default()
    }
}

fn one(version: usize, version_best: usize, f: File) -> ColAll {
    ColAll { version, version_best, files: vec![f], ..ColAll::default() }
}

fn date_from(from: usize) -> Option<Give> {
    Some(Give { field: Field::Date, from, file: 0 })
}

fn plan(cols: &[ColAll], bin: &[bool]) -> Plan {
    arriving_all(cols, bin, NOW)
}

/// Version 1 = columns 0 (best, kept) and 1 (re-save, binned); version 2 = columns 2 (best,
/// kept) and 3 (re-save, binned). The kept copies are dated `v1` and `v2`, the re-saves LATE.
fn two_versions(v1: &str, v2: &str) -> [ColAll; 4] {
    [one(0, 0, file("a.jpg", v1)), one(0, 0, file("b.jpg", LATE)), one(1, 2, file("c.jpg", v2)), one(1, 2, file("d.jpg", LATE))]
}
const TICKS: [bool; 4] = [false, true, false, true];

/// Version 1's kept copy has the earlier date: Version 2's kept copy gets it; Version 1's
/// stays as it is. The keeper of each column is the one it was.
#[test]
fn s12_version_1s_earlier_date_goes_to_version_2s_kept_copy() {
    let cols = two_versions(OLD, MID);
    let p = plan(&cols, &TICKS);
    assert_eq!(p.replaced, vec![None, None, date_from(0), None], "{p:?}");
    assert_eq!(p.keeper, vec![Some(0), None, Some(0), None], "which file is kept is unchanged");
    assert!(p.added.iter().all(Vec::is_empty), "a replace, never a fill: {p:?}");
    assert_eq!(moves_from_all(&p, 0), vec![Move { to: 2, field: Field::Date, replace: true }]);
}

/// The other way round: Version 2's own date is earlier, so Version 1 gets it. One winner.
#[test]
fn s12_version_2s_earlier_date_goes_to_version_1s_kept_copy() {
    let p = plan(&two_versions(MID, OLD), &TICKS);
    assert_eq!(p.replaced, vec![date_from(2), None, None, None], "{p:?}");
}

/// The earliest date of the whole group wins on every kept copy, wherever it is: a binned copy
/// of Version 1 dated earliest reaches both versions' kept copies directly.
#[test]
fn s12_the_groups_earliest_date_reaches_every_kept_copy() {
    let mut cols = two_versions(MID, LATE);
    cols[1] = one(0, 0, file("b.jpg", OLD));
    let p = plan(&cols, &TICKS);
    assert_eq!(p.replaced, vec![date_from(1), None, date_from(1), None], "{p:?}");
    // Three versions, the earliest on the third's kept copy: both others get it.
    let three = [one(0, 0, file("a.jpg", LATE)), one(1, 1, file("c.jpg", MID)), one(2, 2, file("e.jpg", OLD))];
    let p = plan(&three, &[false, false, false]);
    assert_eq!(p.replaced, vec![date_from(2), date_from(2), None], "{p:?}");
}

/// A kept copy of the SAME version never gives a replacing date. Control: the same two copies
/// as different versions do.
#[test]
fn s12_a_kept_copy_of_the_same_version_never_replaces() {
    let other = [one(0, 0, file("a.jpg", LATE)), one(1, 1, file("c.jpg", OLD))];
    assert_eq!(plan(&other, &[false, false]).replaced[0], date_from(1), "control: another version");
    let same = [one(0, 0, file("a.jpg", LATE)), one(0, 0, file("c.jpg", OLD))];
    assert_eq!(plan(&same, &[false, false]).replaced, vec![None, None], "the same version");
    // A column the ticks do not cover is never "kept".
    assert_eq!(plan(&other, &[false]).replaced, vec![None, None], "no tick for the giver");
}

/// The S9 limits hold for a kept giver too: a typed date on the receiver, the same written day,
/// a later date, a never-set clock, a date in the future.
#[test]
fn s12_the_s9_limits_hold_for_a_kept_giver() {
    let pair = |kept: &str, giver: &str| [one(0, 0, file("a.jpg", kept)), one(1, 1, file("c.jpg", giver))];
    assert_eq!(plan(&pair(LATE, OLD), &[false, false]).replaced[0], date_from(1), "control");
    let mut typed = pair(LATE, OLD);
    typed[0].typed = true;
    assert_eq!(plan(&typed, &[false, false]).replaced, vec![None, None], "a typed date is never replaced");
    assert_eq!(plan(&pair("2013-05-16T18:00:00", OLD), &[false, false]).replaced, vec![None, None], "the same day");
    for junk in ["1970-01-01T00:00:00", "2099-01-01T00:00:00", "not a date"] {
        let p = plan(&pair(LATE, junk), &[false, false]);
        assert_eq!(p.replaced, vec![None, None], "{junk} gives nothing");
    }
}

/// A moment photo neither gives nor gets; a column still being read gives nothing.
#[test]
fn s12_a_moment_photo_or_an_unread_copy_never_gives_or_gets() {
    let cols = [one(0, 0, file("a.jpg", LATE)), one(1, 1, file("c.jpg", OLD))];
    assert_eq!(plan(&cols, &[false, false]).replaced[0], date_from(1), "control");
    for (what, k) in [("moment giver", 1), ("moment receiver", 0)] {
        let mut m = cols.clone();
        m[k].moment = true;
        assert_eq!(plan(&m, &[false, false]).replaced, vec![None, None], "{what}");
    }
    let mut unread = cols.clone();
    unread[1].unread = true;
    assert_eq!(plan(&unread, &[false, false]).replaced, vec![None, None], "a copy still being read");
}

/// Data review of b74cbff3, MUST 1: a kept copy of another version gives its date only when it
/// is my OWN file that I keep. Someone else's copy (shared with me, or shared by name with edit
/// rights) never gives and never receives. Control: my own copy of that version gives.
#[test]
fn s12_someone_elses_kept_copy_never_gives_or_gets() {
    let mine = [one(0, 0, file("a.jpg", LATE)), one(1, 1, file("c.jpg", OLD))];
    assert_eq!(plan(&mine, &[false, false]).replaced[0], date_from(1), "control: my own copy gives");
    for can in [Can { own: false, may_edit: false, writable: true }, Can { own: false, may_edit: true, writable: true }] {
        let mut ben = file("ben/c.jpg", OLD);
        (ben.can, ben.may_bin) = (can, false);
        let cols = [one(0, 0, file("a.jpg", LATE)), one(1, 1, ben.clone())];
        let p = plan(&cols, &[false, false]);
        assert_eq!((p.replaced[0], p.keeper[1], p.replaced[1]), (None, None, None), "{can:?}: {p:?}");
        // Ben's copy later: nothing of his is written, mine keeps its own.
        ben.vals.taken = Some(LATE.to_string());
        let cols = [one(0, 0, file("a.jpg", OLD)), one(1, 1, ben)];
        assert_eq!(plan(&cols, &[false, false]).replaced, vec![None, None], "{can:?}");
    }
}

/// Data review of b74cbff3, MUST 1: Ada's read-only kept copy K (2019) and her lesser copy L
/// going to the Bin (2016); Ben's shared copy of another version stays, dated 2013. The 2016
/// date is still flagged as lost (the page warns and L's default turns to Keep, as on main):
/// a date that is only in Ben's file never silences it. Intended change: when the earlier date
/// is on my OWN kept copy of another version, it survives there, so L is not flagged.
#[test]
fn s12_a_date_only_in_someone_elses_file_never_silences_the_lost_flag() {
    use crate::lookalike_rule::Details;
    let (none, date) = (Details::default(), Details { date: true, ..Details::default() });
    let mut k = file("a.jpg", LATE);
    k.can.writable = false;
    let ticks = [false, true, false];
    let mut ben = file("ben/c.jpg", OLD);
    (ben.can, ben.may_bin) = (Can { own: false, may_edit: false, writable: true }, false);
    let theirs = [one(0, 0, k.clone()), one(0, 0, file("l.jpg", MID)), one(1, 2, ben)];
    assert_eq!(lost_for_ticks(&theirs, &ticks, NOW), vec![none, date, none], "Ben's date silences L's flag");
    let mine = [one(0, 0, k), one(0, 0, file("l.jpg", MID)), one(1, 2, file("c.jpg", OLD))];
    assert_eq!(lost_for_ticks(&mine, &ticks, NOW), vec![none, none, none], "intended: my own other version keeps the earlier date");
}

/// Data review of b74cbff3, MUST 2: A and B are marked "Not duplicates"; C links to both. No date
/// moves between A and B, directly or through the versions they head; C, unmarked, still gets
/// the earliest date. A mark written on one side only counts too, and a mark naming a column
/// that is not in the group is a doubt: no kept copy gives across versions at all.
#[test]
fn s12_no_date_crosses_a_not_duplicates_mark() {
    let abc = [one(0, 0, file("a.jpg", OLD)), one(1, 1, file("b.jpg", MID)), one(2, 2, file("c.jpg", LATE))];
    let free = [false, false, false];
    assert_eq!(plan(&abc, &free).replaced, vec![None, date_from(0), date_from(0)], "control: no mark");
    let mut marked = abc.clone();
    (marked[0].apart, marked[1].apart) = (vec![1], vec![0]);
    assert_eq!(plan(&marked, &free).replaced, vec![None, None, date_from(0)], "A's date never reaches B");
    let mut one_side = abc.clone();
    one_side[1].apart = vec![0];
    assert_eq!(plan(&one_side, &free).replaced, vec![None, None, date_from(0)], "a mark on B's side only");
    // Through the versions they head: A2 is kept in A's version with the earliest date.
    let heads = [one(0, 0, file("a.jpg", MID)), one(0, 0, file("a2.jpg", OLD)), one(1, 2, file("b.jpg", LATE)), one(2, 3, file("c.jpg", LATE))];
    let kept = [false; 4];
    assert_eq!(plan(&heads, &kept).replaced, vec![None, None, date_from(1), date_from(1)], "control: no mark");
    let mut h = heads.clone();
    h[0].apart = vec![2];
    assert_eq!(plan(&h, &kept).replaced, vec![None, None, None, date_from(1)], "A2's date never reaches B through A");
    let mut doubt = abc.clone();
    doubt[0].apart = vec![9];
    assert_eq!(plan(&doubt, &free).replaced, vec![None, None, None], "a mark that can't be placed: nothing given");
}

/// Reviewer SHOULD: the camera that arrives with `"fill": 2` is chosen as before this slice
/// (the date's copy = an earlier copy that goes to the Bin), never because another version's kept
/// copy could give the date: Keep with fill 2 never takes that date.
#[test]
fn s12_the_camera_still_follows_the_bin_copys_date() {
    let cam = |mut f: File, m: &str| {
        (f.vals.make, f.vals.model) = (Some(m.to_string()), Some(m.to_string()));
        f
    };
    let cols = [one(0, 0, file("a.jpg", MID)), one(1, 1, cam(file("o.jpg", OLD), "O")), one(0, 0, cam(file("l.jpg", "2015-02-02T10:00:00"), "L"))];
    let p = plan(&cols, &[false, false, true]);
    assert_eq!(p.replaced[0], date_from(1), "with fill 3 the other version's date replaces: {p:?}");
    assert_eq!(p.added[0], vec![Give { field: Field::Camera, from: 2, file: 0 }], "the camera of the Bin copy with the earlier date: {p:?}");
}

/// Reviewer SHOULD: a version with two kept copies, the earliest date on one of them. Its
/// sibling never takes that date (same version); it takes the earliest date it may: the other
/// version's. The other version takes the earliest of the group.
#[test]
fn s12_two_kept_copies_of_one_version_and_the_earliest_on_a_sibling() {
    let cols = [one(0, 0, file("k1.jpg", LATE)), one(0, 0, file("k2.jpg", OLD)), one(1, 2, file("o.jpg", MID))];
    let p = plan(&cols, &[false, false, false]);
    assert_eq!(p.replaced, vec![date_from(2), None, date_from(1)], "{p:?}");
}

/// A kept giver stays, so its date never counts as going to the Bin: the page warns of nothing.
#[test]
fn s12_a_kept_giver_is_never_lost() {
    let cols = two_versions(OLD, MID);
    assert!(lost_for_ticks(&cols, &TICKS, NOW).iter().all(|d| !d.date), "{:?}", lost_for_ticks(&cols, &TICKS, NOW));
}
