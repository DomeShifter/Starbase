//! Card 368 S13b: check 10 ("Earliest date taken") ranks by the date TAKEN with the shared
//! design-crate rule Keep uses (`taken::earlier_day` + `usable_date`); the save time decides
//! only when the dates do not (same day, no date on either, a file that could not be read).

use super::best_copy::*;
use starbase_design::taken::earlier_day;

const NOW: &str = "2026-12-20T12:00:00";

/// Two versions that tie on checks 1-9 (different picture data: the saved-again branch).
fn v(key: &str, taken: Option<&str>, saved: i64) -> Version {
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
        oldest_s: saved,
        taken: taken_of([taken], false, NOW),
    }
}

fn cell(r: &Ranking, i: usize) -> &Cell {
    r.per[i].cells.iter().find(|c| c.check == Check::Oldest).expect("row 10")
}

fn decided(r: &Ranking, i: usize) -> Option<Check> {
    r.per[i].lost.as_ref().and_then(|l| l.check)
}

const EARLY: i64 = 1_600_000_000;
const LATE: i64 = 1_700_000_000;

#[test]
fn check10_earlier_day_taken_wins_over_the_save_time() {
    // b was saved first, but a was taken a day earlier: a is the best copy.
    let (a, b) = (v("a", Some("2013-05-16T10:00:00"), LATE), v("b", Some("2013-05-17T09:00:00"), EARLY));
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 1)), (0, Some(Check::Oldest)));
    assert_eq!(why_key(&r, 1, false), "lost.later_taken", "the date decided");
    assert_eq!(cell(&r, 1).value, serde_json::json!("2013-05-17T09:00:00"), "the row shows the date taken");
    assert_eq!((cell(&r, 1).recorded, cell(&r, 1).outcome), ("rec", "lost"));
    assert_eq!(r.per[r.best].cells.iter().find(|c| c.check == Check::Oldest).map(|c| c.outcome), Some("best"));
    assert!(reason_line(&r).contains("Earliest date taken"), "{}", reason_line(&r));
}

#[test]
fn check10_same_day_falls_back_to_the_save_time() {
    // Same day, a's time earlier: the day does not differ, so b (saved first) wins.
    let (a, b) = (v("a", Some("2013-05-16T08:00:00"), LATE), v("b", Some("2013-05-16T20:00:00"), EARLY));
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Oldest)));
    assert_eq!(why_key(&r, 0, false), "lost.newer_file", "the save time decided, not the date");
    assert_eq!(cell(&r, 0).value, serde_json::json!("2013-05-16T08:00:00"));
}

#[test]
fn check10_a_dated_copy_beats_an_undated_one() {
    let (a, b) = (v("a", None, EARLY), v("b", Some("2016-01-02T10:00:00"), LATE));
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Oldest)), "no date never beats a date");
    assert_eq!(why_key(&r, 0, false), "lost.later_taken");
    assert_eq!((cell(&r, 0).value.clone(), cell(&r, 0).recorded), (serde_json::Value::Null, "none"), "No date taken");
    // Neither dated: the save time, as before.
    let r = rank(&[v("a", None, LATE), v("b", None, EARLY)], None);
    assert_eq!((r.best, why_key(&r, 0, false)), (1, "lost.newer_file"));
}

#[test]
fn check10_same_rule_as_keep_mixed_zones() {
    // A = 16th 22:30 UTC written as the 17th; B = 16th 23:50 UTC. By the moment A is earlier
    // and the written days differ, so Keep's rule (`earlier_day`) says A: check 10 agrees, and
    // Keep would never replace A's date with B's.
    let (a_t, b_t) = ("2013-05-17T00:30:00+02:00", "2013-05-16T23:50:00+00:00");
    assert!(earlier_day(a_t, b_t) && !earlier_day(b_t, a_t));
    let r = rank(&[v("a", Some(a_t), LATE), v("b", Some(b_t), EARLY)], None);
    assert_eq!((r.best, why_key(&r, 1, false)), (0, "lost.later_taken"));
    // 23:59 and 00:01 of the next day (no zones) are different days: the 16th wins.
    let r = rank(&[v("a", Some("2013-05-17T00:01:00"), EARLY), v("b", Some("2013-05-16T23:59:00"), LATE)], None);
    assert_eq!(r.best, 1);
}

#[test]
fn check10_blind_falls_back_to_save_time_and_never_sets_reading() {
    // V1 could not be read to tell its date (blind), saved first; V2 dated 2013, saved later.
    // Its key sorts after V2's, so a skipped check (a tie) would pick V2 by path order.
    let mut v1 = v("z", None, EARLY);
    v1.taken = taken_of([Some("2010-01-01T10:00:00")], true, NOW);
    assert_eq!(v1.taken, Fact::Unread);
    let v2 = v("a", Some("2013-05-16T10:00:00"), LATE);
    let r = rank(&[v1, v2], None);
    assert_eq!((r.best, decided(&r, 1)), (0, Some(Check::Oldest)), "the save time decides, never path order");
    assert_eq!(why_key(&r, 1, false), "lost.newer_file");
    assert!(!r.reading, "a picture that cannot be read never leaves the group 'still reading'");
    assert_eq!(cell(&r, 0).outcome, "best");
    assert_eq!(cell(&r, 1).outcome, "lost", "never 'na'");
}

#[test]
fn check10_unset_and_future_are_no_date() {
    for bad in ["1980-01-01T00:00:00", "1970-01-01T00:00:00", "0000-00-00T00:00:00", "2099-03-04T10:00:00", "not a date"] {
        assert_eq!(taken_of([Some(bad)], false, NOW), Fact::None, "{bad}");
        let r = rank(&[v("a", Some(bad), EARLY), v("b", Some("2016-01-02T10:00:00"), LATE)], None);
        assert_eq!(r.best, 1, "{bad} is no date: the dated copy wins");
    }
}

#[test]
fn taken_of_is_the_earliest_usable_date_of_the_version_files() {
    let got = taken_of([Some("2016-01-02T10:00:00"), None, Some("1980-01-01T00:00:00"), Some("2014-07-01T09:00:00")], false, NOW);
    assert_eq!(got, Fact::Rec("2014-07-01T09:00:00".into()));
    assert_eq!(taken_of([None, None], false, NOW), Fact::None);
    assert_eq!(taken_of([Some("2014-07-01T09:00:00")], true, NOW), Fact::Unread, "blind: never a guess");
}

#[test]
fn check10_ranks_by_date_but_never_picks_the_group_centre() {
    // Three versions (different picture data) tie on checks 1-9; c was taken earliest but saved
    // last. The ranking itself goes by the date taken (c first) ...
    let vs = [v("a", Some("2015-01-01T10:00:00"), EARLY), v("b", None, EARLY - 10), v("c", Some("2014-01-01T10:00:00"), LATE)];
    assert!(vs.iter().all(|x| branch(x, &vs[0]) == Branch::Resave || x.key == "a"));
    let r = rank(&vs, None);
    assert_eq!(r.best, 2);
    assert_eq!(ranked(&vs, &[0, 1, 2]).first(), Some(&2));
    assert_eq!((why_key(&r, 0, false), why_key(&r, 1, false)), ("lost.later_taken", "lost.later_taken"));
    // ... but option B (owner: groups must not regroup) builds the group around the save-time
    // best, b (saved first), as on main: pairs a-b and a-c give {b, a}; c (alike to a only) is
    // left out. By the date c would be the centre and the group {c, a}.
    use super::lookalike_route::stars_with_sets;
    assert_eq!(stars_with_sets(&vs, &[(0, 1), (0, 2)], &[]), vec![(1, vec![0])]);
}
