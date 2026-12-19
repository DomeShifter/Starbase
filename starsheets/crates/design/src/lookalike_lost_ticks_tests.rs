//! Card 368 S11: `lookalike_arrive::blocked` and `lost_for_ticks`, moved here from the server so
//! the page (S5b) and a filling Keep read ONE rule. Behaviour-neutral: these pin what the server's
//! copy answered (its route tests in `lookalike_fill_readonly_tests.rs` still run on the server).
//! Every "not lost" check first shows the same read seeing it lost (its control).

use crate::lookalike_arrive::*;
use crate::lookalike_rule::Details;

const NOW: &str = "2026-12-17T12:00:00";
const OLD: &str = "2013-05-16T10:00:00";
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

fn dated(path: &str, d: &str) -> File {
    let mut f = file(path);
    f.vals.taken = Some(d.to_string());
    f
}

fn placed(mut f: File) -> File {
    (f.vals.lat, f.vals.lon) = (Some(52.5), Some(-2.5));
    f
}

/// Mine, but its folder takes no write.
fn locked(mut f: File) -> File {
    f.can.writable = false;
    f
}

fn one(f: File) -> ColAll {
    ColAll { files: vec![f], ..ColAll::default() }
}

const NONE: Details = Details { date: false, place: false, camera: false };
const DATE: Details = Details { date: true, place: false, camera: false };

/// Which columns `blocked` names under the ticks `bin`.
fn blocked_cols(cols: &[ColAll], bin: &[bool]) -> Vec<usize> {
    let plan = arriving_all(cols, bin, NOW);
    (0..cols.len()).filter(|&t| blocked(cols, &plan, t)).collect()
}

/// A kept copy of mine whose folder takes no write is blocked; a writable one, a binned one, a
/// moment photo and a column still being read are not.
#[test]
fn blocked_is_a_kept_copy_of_mine_that_cannot_be_written() {
    let bin = [false, true];
    assert_eq!(blocked_cols(&[one(locked(file("a.jpg"))), one(file("b.jpg"))], &bin), vec![0], "control: the read-only kept copy");
    assert_eq!(blocked_cols(&[one(file("a.jpg")), one(file("b.jpg"))], &bin), Vec::<usize>::new(), "writable");
    // The read-only copy ticked: it is not kept, so not blocked.
    assert_eq!(blocked_cols(&[one(file("a.jpg")), one(locked(file("b.jpg")))], &bin), Vec::<usize>::new(), "binned");
    let moment = ColAll { moment: true, ..one(locked(file("a.jpg"))) };
    assert_eq!(blocked_cols(&[moment, one(file("b.jpg"))], &bin), Vec::<usize>::new(), "moment photo");
    let unread = ColAll { unread: true, ..one(locked(file("a.jpg"))) };
    assert_eq!(blocked_cols(&[unread, one(file("b.jpg"))], &bin), Vec::<usize>::new(), "still being read");
    // I may not edit it: blocked too.
    let mut no_edit = file("a.jpg");
    no_edit.can.may_edit = false;
    assert_eq!(blocked_cols(&[one(no_edit), one(file("b.jpg"))], &bin), vec![0]);
}

/// Nothing blocked: `lost_for_ticks` is exactly `lost_with_bin` (the agreement with P12).
#[test]
fn nothing_blocked_agrees_with_lost_with_bin() {
    let scenes: [(Vec<ColAll>, Vec<bool>); 4] = [
        (vec![one(file("a.jpg")), one(placed(dated("b.jpg", OLD)))], vec![false, true]),
        (vec![one(dated("a.jpg", LATE)), one(dated("b.jpg", OLD))], vec![false, true]),
        // Everything ticked: what the copies hold is lost with them (the read is not blind).
        (vec![one(placed(dated("a.jpg", OLD))), one(dated("b.jpg", LATE))], vec![true, true]),
        (vec![one(file("a.jpg")), one(dated("b.jpg", OLD)), one(placed(file("c.jpg")))], vec![false, true, true]),
    ];
    let mut saw_lost = false;
    for (cols, bin) in &scenes {
        assert!(blocked_cols(cols, bin).is_empty());
        let lost = lost_for_ticks(cols, bin, NOW);
        saw_lost |= lost.iter().any(|d| *d != NONE);
        assert_eq!(lost, lost_with_bin(cols, bin, NOW), "{cols:?} {bin:?}");
    }
    assert!(saw_lost, "control: some scene loses a detail");
}

/// P14 through a read-only kept copy: its later date would be replaced by the ticked copy's
/// earlier one were it writable, so that date is lost with the ticked copy, although
/// `lost_with_bin` alone says no (the kept copy has a date of its own). Writable: the date
/// moves and nothing is lost.
#[test]
fn an_earlier_date_a_read_only_kept_copy_cannot_take_is_lost() {
    let bin = [false, true];
    let giver = one(dated("b.jpg", OLD));
    let ro = [one(locked(dated("a.jpg", LATE))), giver.clone()];
    assert_eq!(lost_with_bin(&ro, &bin, NOW), vec![NONE, NONE]);
    assert_eq!(lost_for_ticks(&ro, &bin, NOW), vec![NONE, DATE]);
    let rw = [one(dated("a.jpg", LATE)), giver.clone()];
    assert!(arriving_all(&rw, &bin, NOW).replaced[0].is_some_and(|g| g.from == 1), "control: writable, it replaces");
    assert_eq!(lost_for_ticks(&rw, &bin, NOW), vec![NONE, NONE]);
    // Not ticked, the earlier copy stays: nothing goes, nothing is lost.
    assert_eq!(lost_for_ticks(&ro, &[false, false], NOW), vec![NONE, NONE]);
}

/// E30: a typed date is never replaced, so a read-only kept copy with a typed later date loses
/// nothing to the earlier one (the control above shows the untyped case losing it).
#[test]
fn a_typed_date_on_a_read_only_kept_copy_loses_nothing() {
    let kept = ColAll { typed: true, ..one(locked(dated("a.jpg", LATE))) };
    assert_eq!(lost_for_ticks(&[kept, one(dated("b.jpg", OLD))], &[false, true], NOW), vec![NONE, NONE]);
}

/// The same day is no earlier date (P14): nothing replaced, nothing lost.
#[test]
fn the_same_day_on_a_read_only_kept_copy_loses_nothing() {
    let cols = [one(locked(dated("a.jpg", "2013-05-16T18:00:00"))), one(dated("b.jpg", OLD))];
    assert_eq!(lost_for_ticks(&cols, &[false, true], NOW), vec![NONE, NONE]);
}

/// Without any date of its own, the read-only kept copy loses the ticked copy's date and place
/// (`lost_with_bin`), and `lost_for_ticks` says the same.
#[test]
fn a_read_only_kept_copy_without_details_loses_what_the_ticked_copy_holds() {
    let cols = [one(locked(file("a.jpg"))), one(placed(dated("b.jpg", OLD)))];
    let want = vec![NONE, Details { date: true, place: true, camera: false }];
    assert_eq!(lost_with_bin(&cols, &[false, true], NOW), want);
    assert_eq!(lost_for_ticks(&cols, &[false, true], NOW), want);
}

/// Two kept copies, one read-only: the earlier date still replaces the writable one's later
/// date, but the read-only one can't take it, so it counts as lost (the page warns, Keep refuses
/// an unwarned list).
#[test]
fn one_of_two_kept_copies_read_only_still_loses_the_date() {
    let cols = [one(dated("a.jpg", LATE)), one(locked(dated("c.jpg", LATE))), one(dated("b.jpg", OLD))];
    let bin = [false, false, true];
    assert_eq!(blocked_cols(&cols, &bin), vec![1]);
    assert_eq!(lost_for_ticks(&cols, &bin, NOW), vec![NONE, NONE, DATE]);
    let open = [one(dated("a.jpg", LATE)), one(dated("c.jpg", LATE)), one(dated("b.jpg", OLD))];
    assert_eq!(lost_for_ticks(&open, &bin, NOW), vec![NONE; 3], "control: both writable");
}
