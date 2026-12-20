//! Card 368 S13b: check 10 ("Earliest date taken") ranks by the date TAKEN with the shared
//! design-crate rule Keep uses (`taken::earlier_day` + `usable_date`). Owner, 20 Dec: the save
//! time decides nothing; same day, no date on either or a file that could not be read is a TIE,
//! and the final pick is neutral (content fingerprint, then path).

use super::best_copy::*;
use starbase_design::taken::earlier_day;

const NOW: &str = "2026-12-20T12:00:00";

/// Two versions that tie on checks 1-9 (different picture data: the saved-again branch).
/// `tie` = the neutral key as the route builds it (`h:<fingerprint>`).
fn v(key: &str, taken: Option<&str>, tie: &str) -> Version {
    Version {
        key: key.into(),
        mine: true,
        owner: None,
        pixels: (6000, 4000),
        scan: Some(format!("scan-{key}")),
        quality: Fact::Rec(95),
        original: Fact::Rec(Original { yes: true, why: Vec::new(), software: None }),
        people: Fact::None,
        place: Fact::None,
        notes: Fact::Rec(true),
        folder: FolderKind::Sorted,
        folders: 1,
        size: 5_000_000,
        edit: false,
        tie: format!("h:{tie}"),
        taken: taken_of([taken], false, NOW),
    }
}

fn cell(r: &Ranking, i: usize) -> &Cell {
    r.per[i].cells.iter().find(|c| c.check == Check::Oldest).expect("row 10")
}

fn decided(r: &Ranking, i: usize) -> Option<Check> {
    r.per[i].lost.as_ref().and_then(|l| l.check)
}

/// Fingerprints: LOW sorts first (the neutral pick), HIGH after it. Every test below gives the
/// copy that sorts first by PATH the HIGH fingerprint, so a path tie-break would pick it.
const LOW: &str = "0a";
const HIGH: &str = "f0";

#[test]
fn check10_earlier_day_taken_wins() {
    // a has the higher fingerprint, but was taken a day earlier: a is the best copy.
    let (a, b) = (v("a", Some("2013-05-16T10:00:00"), HIGH), v("b", Some("2013-05-17T09:00:00"), LOW));
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 1)), (0, Some(Check::Oldest)));
    assert_eq!(why_key(&r, 1, false), "lost.later_taken", "the date decided");
    assert_eq!(cell(&r, 1).value, serde_json::json!("2013-05-17T09:00:00"), "the row shows the date taken");
    assert_eq!((cell(&r, 1).recorded, cell(&r, 1).outcome), ("rec", "lost"));
    assert_eq!(r.per[r.best].cells.iter().find(|c| c.check == Check::Oldest).map(|c| c.outcome), Some("best"));
    assert!(reason_line(&r).contains("Earliest date taken"), "{}", reason_line(&r));
}

#[test]
fn check10_same_day_is_a_tie_and_the_neutral_pick_decides() {
    // Same day, a's time earlier: the time of day decides nothing; the fingerprint picks b.
    let (a, b) = (v("a", Some("2013-05-16T08:00:00"), HIGH), v("b", Some("2013-05-16T20:00:00"), LOW));
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 0)), (1, None), "a tie: no check decided");
    assert_eq!(why_key(&r, 0, false), "lost.no_difference");
    assert_eq!(why_key(&r, 1, false), "kept.no_difference");
    assert_eq!((cell(&r, 0).value.clone(), cell(&r, 0).outcome), (serde_json::json!("2013-05-16T08:00:00"), "same"));
}

#[test]
fn check10_a_dated_copy_beats_an_undated_one() {
    let (a, b) = (v("a", None, LOW), v("b", Some("2016-01-02T10:00:00"), HIGH));
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Oldest)), "no date never beats a date");
    assert_eq!(why_key(&r, 0, false), "lost.later_taken");
    assert_eq!((cell(&r, 0).value.clone(), cell(&r, 0).recorded), (serde_json::Value::Null, "none"), "No date taken");
    // Neither dated: a tie, the fingerprint picks (never the path).
    let r = rank(&[v("a", None, HIGH), v("b", None, LOW)], None);
    assert_eq!((r.best, why_key(&r, 0, false)), (1, "lost.no_difference"));
}

#[test]
fn check10_same_rule_as_keep_mixed_zones() {
    // A = 16th 22:30 UTC written as the 17th; B = 16th 23:50 UTC. By the moment A is earlier
    // and the written days differ, so Keep's rule (`earlier_day`) says A: check 10 agrees, and
    // Keep would never replace A's date with B's.
    let (a_t, b_t) = ("2013-05-17T00:30:00+02:00", "2013-05-16T23:50:00+00:00");
    assert!(earlier_day(a_t, b_t) && !earlier_day(b_t, a_t));
    let r = rank(&[v("a", Some(a_t), HIGH), v("b", Some(b_t), LOW)], None);
    assert_eq!((r.best, why_key(&r, 1, false)), (0, "lost.later_taken"));
    // 23:59 and 00:01 of the next day (no zones) are different days: the 16th wins.
    let r = rank(&[v("a", Some("2013-05-17T00:01:00"), LOW), v("b", Some("2013-05-16T23:59:00"), HIGH)], None);
    assert_eq!(r.best, 1);
}

#[test]
fn check10_blind_is_a_tie_and_never_sets_reading() {
    // V1 could not be read to tell its date (blind); V2 dated 2013. A blind date is never a
    // guess either way: check 10 ties, the fingerprint picks V1, and the row says unread.
    let mut v1 = v("z", None, LOW);
    v1.taken = taken_of([Some("2010-01-01T10:00:00")], true, NOW);
    assert_eq!(v1.taken, Fact::Unread);
    let v2 = v("a", Some("2013-05-16T10:00:00"), HIGH);
    let vs = [v1, v2];
    let r = rank(&vs, None);
    assert_eq!((r.best, decided(&r, 1)), (0, None), "a tie, never a date guessed");
    assert_eq!(why_key(&r, 1, false), "lost.no_difference");
    assert!(!r.reading, "a picture that cannot be read never leaves the group 'still reading'");
    assert_eq!((cell(&r, 0).outcome, cell(&r, 0).recorded), ("best", "unread"));
    assert_eq!(cell(&r, 1).outcome, "na", "an unreadable date is never shown as 'same'");
    let d = decide(&r, &vs, &[]);
    assert_eq!(d[1].0, Bucket::Bin, "main's rule for a loser of the same version, unchanged");
    // Check 10 itself answers a TIE (Some(Equal)), never "cannot compare" (None), for every
    // pair whose dates do not decide: blind vs dated, both blind, both undated, the same day.
    // (rank and the cells treat None and Equal alike today; this pins the check's own answer
    // so a caller that tells them apart, like the unread checks 3-7, never sees a blind date
    // as "still reading".)
    use std::cmp::Ordering::Equal;
    let blind = vs[0].clone();
    let dated = vs[1].clone();
    let undated = v("u", None, LOW);
    let same_day = v("s", Some("2013-05-16T22:30:00"), LOW);
    for (a, b, what) in [
        (&blind, &dated, "blind vs dated"),
        (&dated, &blind, "dated vs blind"),
        (&blind, &blind, "both blind"),
        (&blind, &undated, "blind vs undated"),
        (&undated, &undated, "both undated"),
        (&dated, &same_day, "the same day"),
    ] {
        assert_eq!(check(Check::Oldest, a, b), Some(Equal), "{what}: check 10 is a tie, never None");
    }
}

#[test]
fn check10_unset_and_future_are_no_date() {
    for bad in ["1980-01-01T00:00:00", "1970-01-01T00:00:00", "0000-00-00T00:00:00", "2099-03-04T10:00:00", "not a date"] {
        assert_eq!(taken_of([Some(bad)], false, NOW), Fact::None, "{bad}");
        let r = rank(&[v("a", Some(bad), LOW), v("b", Some("2016-01-02T10:00:00"), HIGH)], None);
        assert_eq!(r.best, 1, "{bad} is no date: the dated copy wins");
    }
    // Owner 20 Dec: no wider never-set-clock rule. A camera date minutes after the reset moment
    // is an ordinary date and wins as the earliest.
    let r = rank(&[v("a", Some("2000-01-01T00:05:00"), HIGH), v("b", Some("2014-06-01T10:00:00"), LOW)], None);
    assert_eq!((r.best, why_key(&r, 1, false)), (0, "lost.later_taken"));
}

#[test]
fn taken_of_is_the_earliest_usable_date_of_the_version_files() {
    let got = taken_of([Some("2016-01-02T10:00:00"), None, Some("1980-01-01T00:00:00"), Some("2014-07-01T09:00:00")], false, NOW);
    assert_eq!(got, Fact::Rec("2014-07-01T09:00:00".into()));
    assert_eq!(taken_of([None, None], false, NOW), Fact::None);
    assert_eq!(taken_of([Some("2014-07-01T09:00:00")], true, NOW), Fact::Unread, "blind: never a guess");
}

#[test]
fn check10_decides_the_group_best_version() {
    // Three versions (different picture data) tie on checks 1-9; c was taken earliest: c is the
    // group's best version (M4: the centre a group is built around can change).
    let vs = [v("a", Some("2015-01-01T10:00:00"), LOW), v("b", None, "00"), v("c", Some("2014-01-01T10:00:00"), HIGH)];
    assert!(vs.iter().all(|x| branch(x, &vs[0]) == Branch::Resave || x.key == "a"));
    let r = rank(&vs, None);
    assert_eq!(r.best, 2);
    assert_eq!(ranked(&vs, &[0, 1, 2]).first(), Some(&2));
    assert_eq!((why_key(&r, 0, false), why_key(&r, 1, false)), ("lost.later_taken", "lost.later_taken"));
}

#[test]
fn the_neutral_pick_is_the_fingerprint_then_the_path() {
    // Whole tie, given in either order: the lower fingerprint wins whatever the path.
    for flip in [false, true] {
        let (a, b) = (v("a", None, HIGH), v("b", None, LOW));
        let vs = if flip { [b, a] } else { [a, b] };
        let r = rank(&vs, None);
        assert_eq!(vs[r.best].key, "b", "flip {flip}");
    }
    // No fingerprint yet on either: the route's path key ("p:<path>") decides, a before b.
    let (mut a, mut b) = (v("a", None, LOW), v("b", None, LOW));
    (a.tie, b.tie) = ("p:a".into(), "p:b".into());
    assert_eq!(rank(&[b, a], None).best, 1);
}

/// Card 368 S13b (plan row 9, r906): losers equally close to the best copy are ordered against
/// each other by every check, not by the date alone. c and d both lost to a on the picture size;
/// c is bigger than d, so c comes before d even though only d has a date and d's fingerprint
/// sorts first (the route takes each version's best copy from this order, and Keep with it).
/// Two copies that differ only by the date taken go earlier day first.
#[test]
fn equally_close_losers_go_by_every_check_then_the_date() {
    let a = v("a", None, HIGH);
    let mut c = v("c", None, HIGH);
    c.pixels = (5000, 3000);
    let mut d = v("d", Some("2016-01-02T10:00:00"), LOW);
    d.pixels = (4000, 2000);
    let r = rank(&[d.clone(), c.clone(), a.clone()], None);
    assert_eq!(r.order, vec![2, 1, 0], "a, then the bigger c, then the smaller dated d");
    let mut e = v("e", Some("2015-01-02T10:00:00"), HIGH);
    e.pixels = (4000, 2000);
    let r = rank(&[d, e, a], None);
    assert_eq!(r.order, vec![2, 1, 0], "equal but for the date: e, taken a year earlier, before d");
}
