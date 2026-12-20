//! Card 368 slice S13f-1 (design review MUST 6; James 19 Dec: "there should only be one
//! winner"): the "Earliest date taken" row has ONE tick across versions. James's 17 Dec group
//! (`scene_s1_dates`): A (best) and B (Bin) are version 1, C (best) and D (Bin) version 2; each
//! version's own outcomes give its best copy a tick, so before S13f-1 the page ticked "earliest"
//! on both A (2013) and C (2014). The decision is the shared rule `taken::earlier_day` (the one
//! Keep and the server's check 10 ask) on the server's row-10 values. Shaped after #1313's
//! `compare_oldest_tests.rs` (its plan-based giver is not used: no note in this slice).
use super::super::lookalikes::LGroup;
use super::tests::{scene_s1_dates, scene_s1_only, scene_s1_three};
use super::*;

/// Row 10's marks, column by column.
fn row10(g: &LGroup) -> Vec<Mark> {
    let m = Model::build(g, true).unwrap();
    m.rows.iter().find(|r| r.check == 10).unwrap().cells.iter().map(|c| c.mark).collect()
}

/// The columns with the tick on row 10.
fn ticked(g: &LGroup) -> Vec<usize> {
    row10(g).iter().enumerate().filter(|(_, m)| **m == Mark::Best).map(|(i, _)| i).collect()
}

/// James 19 Dec: one winner on the page, the version taken on the earliest day.
#[test]
fn two_versions_taken_on_different_days_have_one_tick() {
    let g = scene_s1_dates(&[]);
    assert_eq!(ticked(&g), vec![0], "only A (version 1, taken 2013) is the earliest; C (2014) is not");
    let m = Model::build(&g, true).unwrap();
    let c = &m.rows.iter().find(|r| r.check == 10).unwrap().cells[2];
    assert_eq!((c.mark, c.value.as_str()), (Mark::Plain, Some("2014-06-09T10:00:00Z")), "C still shows its date, without a tick");
    // The other way round: version 2's best taken a year before A, so the tick moves to C.
    let g = scene_s1_dates(&[(2, Some("2012-03-01T10:00:00Z"), "best")]);
    assert_eq!(ticked(&g), vec![2], "the earliest day wins, never the latest");
}

/// Same day across versions: the server's rule breaks it by the save time, which the page has
/// for no whole version, so no version is called the earliest (never two ticks, never a guess).
#[test]
fn the_same_day_across_versions_gives_no_tick() {
    let g = scene_s1_dates(&[(2, Some("2013-05-16T09:00:00Z"), "best")]);
    assert_eq!(ticked(&g), Vec::<usize>::new(), "A and C were taken the same day");
    let m = Model::build(&g, true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 10).unwrap();
    assert!(row.cells[0].value.is_string() && row.cells[2].value.is_string(), "both still show their date");
}

/// Dated beats undated, whichever version has the date.
#[test]
fn a_version_with_no_date_taken_leaves_the_tick_to_the_dated_one() {
    let g = scene_s1_dates(&[(2, None, "same"), (3, None, "same")]);
    assert_eq!(ticked(&g), vec![0], "version 2 has no date taken");
    let r = row10(&g);
    assert_eq!((r[2], r[3]), (Mark::NotRecorded, Mark::NotRecorded), "C and D say \"No date taken\"");
    let g = scene_s1_dates(&[(0, None, "same"), (1, None, "same")]);
    assert_eq!(ticked(&g), vec![2], "version 1 has no date taken: C (2014) is the earliest");
    // No date anywhere: no tick.
    let g = scene_s1_dates(&[(0, None, "same"), (1, None, "same"), (2, None, "same"), (3, None, "same")]);
    assert_eq!(ticked(&g), Vec::<usize>::new());
}

/// Three versions: A 2013, C 2014, E 2015 (each with a Bin copy taken later).
#[test]
fn three_versions_have_one_tick() {
    assert_eq!(ticked(&scene_s1_three(&[])), vec![0], "A, the earliest of three");
    assert_eq!(ticked(&scene_s1_three(&[(4, Some("2012-01-01T10:00:00Z"), "best")])), vec![4], "E, taken first");
    assert_eq!(ticked(&scene_s1_three(&[(4, Some("2013-05-16T20:00:00Z"), "best")])), Vec::<usize>::new(), "A and E the same day");
    // Lead correction (20 Dec): the tick is TRUE, so a Bin copy taken a day before every other
    // copy gets it (F, version 3's Bin copy, 2012); Keep moves its date onto the kept copy.
    assert_eq!(ticked(&scene_s1_three(&[(5, Some("2012-01-01T10:00:00Z"), "better")])), vec![5], "F, taken first of all copies");
}

// ---- delta review of #1352 at f1b196f1: the ONE tick is placed, not only kept -------------------

/// The earliest version has one copy (wins() never ticks a lone copy): it still gets the tick.
#[test]
fn a_lone_copy_of_the_earliest_version_gets_the_tick() {
    let g = scene_s1_only(&[0, 2, 3], &[]);
    assert_eq!(ticked(&g), vec![0], "A alone in version 1, taken 2013, is the earliest");
}

/// Two versions of one copy each (the common case): the earlier one is ticked, either way round.
#[test]
fn two_lone_versions_tick_the_earlier_one() {
    assert_eq!(ticked(&scene_s1_only(&[0, 2], &[])), vec![0], "A 2013 before C 2014");
    assert_eq!(ticked(&scene_s1_only(&[0, 2], &[(2, Some("2012-03-01T10:00:00Z"), "best")])), vec![1], "C 2012 before A 2013");
    assert_eq!(ticked(&scene_s1_only(&[0, 2], &[(2, None, "best")])), vec![0], "dated beats undated");
    assert_eq!(ticked(&scene_s1_only(&[0, 2], &[(2, Some("2013-05-16T20:00:00Z"), "best")])), Vec::<usize>::new(), "same day: none");
}

/// Inside the earliest version a Bin copy taken the same day and saved earlier is "better" on the
/// row by the save time; the tick still goes on the Best copy, the one Keep keeps.
#[test]
fn the_tick_is_on_the_kept_copy_never_on_a_same_day_bin_copy() {
    let g = scene_s1_dates(&[(1, Some("2013-05-16T09:00:00Z"), "better")]);
    assert_eq!(ticked(&g), vec![0], "A (kept), not B (Bin, saved earlier the same day)");
    // The column order never decides it: B drawn first, the tick is still on A.
    let mut g = scene_s1_dates(&[(1, Some("2013-05-16T09:00:00Z"), "better")]);
    g.pics.swap(0, 1);
    assert_eq!(ticked(&g), vec![1], "A (kept) in the second column");
    // One version only, every copy taken the same day: equal, as on the other measured rows: no
    // tick (re-review of #1352 at d2b1c824).
    let g = scene_s1_only(&[0, 1], &[(1, Some("2013-05-16T09:00:00Z"), "better")]);
    assert_eq!(ticked(&g), Vec::<usize>::new(), "one version, one day: no winner");
}

/// A version still being read (server "unread", the page's Reading): nobody is called earliest.
#[test]
fn a_version_still_being_read_leaves_no_tick() {
    assert_eq!(ticked(&scene_s1_only(&[0, 2], &[(2, Some("unread"), "best")])), Vec::<usize>::new());
    assert_eq!(row10(&scene_s1_only(&[0, 2], &[(2, Some("unread"), "best")]))[1], Mark::Reading);
    assert_eq!(ticked(&scene_s1_dates(&[(2, Some("unread"), "best")])), Vec::<usize>::new());
}

/// Lead correction (20 Dec), James's 17 Dec point 2 "the Bin copy is the older file": a Bin copy
/// taken a DAY earlier than its version's best copy (and every other copy) gets the tick.
#[test]
fn a_bin_copy_taken_a_day_earlier_than_its_versions_best_gets_the_tick() {
    let g = scene_s1_dates(&[(1, Some("2013-05-15T10:00:00Z"), "better")]);
    assert_eq!(ticked(&g), vec![1], "B (Bin, 15 May) before A (kept, 16 May)");
    let g = scene_s1_only(&[0, 1], &[(1, Some("2013-05-15T10:00:00Z"), "better")]);
    assert_eq!(ticked(&g), vec![1], "one version: the same");
}

// ---- re-review of #1352 at d2b1c824 --------------------------------------------------------

/// A date taken is the file's own fact: a version where "Make this the best copy" was used
/// (reworked) still counts, and taken first it gets the tick.
#[test]
fn a_reworked_version_taken_earliest_gets_the_tick() {
    let mut g = scene_s1_dates(&[(2, Some("2010-01-01T10:00:00Z"), "best")]);
    for i in [2, 3] {
        g.pics[i].v3.as_mut().unwrap().reworked = true;
    }
    assert_eq!(ticked(&g), vec![2], "C (version 2, reworked) taken 2010, before A 2013");
}

/// One version, every copy taken the same day: no tick, and no quiet "same" either: "same" is
/// only drawn on a row some copy wins (S13a `same_marks`), as on the file size row of an
/// all-equal version. The same day shared ACROSS versions: no tick and no "same", for that reason.
#[test]
fn the_same_day_shows_no_tick_and_no_same() {
    let r = row10(&scene_s1_only(&[0, 1], &[]));
    assert_eq!(r, vec![Mark::Plain, Mark::Plain], "one version, both 16 May 2013");
    let r = row10(&scene_s1_dates(&[(2, Some("2013-05-16T09:00:00Z"), "best")]));
    assert!(r.iter().all(|m| *m != Mark::Best && *m != Mark::Same), "{r:?}");
}

/// A `recorded` word the page does not know: unknown, so nobody is called earliest.
#[test]
fn an_unknown_recorded_word_leaves_no_tick() {
    assert_eq!(ticked(&scene_s1_only(&[0, 2], &[(2, Some("unknown"), "best")])), Vec::<usize>::new());
    assert_eq!(ticked(&scene_s1_dates(&[(3, Some("unknown"), "worse")])), Vec::<usize>::new());
}

/// Two Bin copies on the earliest day, the kept copy later: the tick goes on the one taken at
/// the earlier time (then the smaller id), whatever order the columns come in.
#[test]
fn two_bin_copies_on_the_earliest_day_tick_the_earlier_time_in_any_order() {
    let scene = || {
        let mut g = scene_s1_dates(&[
            (0, Some("2013-05-20T10:00:00Z"), "best"),
            (1, Some("2013-05-16T15:00:00Z"), "better"),
            (3, Some("2013-05-16T09:00:00Z"), "better"),
        ]);
        g.pics[3].v3.as_mut().unwrap().version = 1; // D joins version 1 as a second Bin copy
        g
    };
    let id = |g: &LGroup| ticked(g).iter().map(|&i| g.pics[i].pic.id.clone()).collect::<Vec<_>>();
    let g = scene();
    assert_eq!(id(&g), vec!["D".to_string()], "D (09:00) before B (15:00), A is 20 May");
    let mut g = scene();
    g.pics.swap(1, 3);
    assert_eq!(id(&g), vec!["D".to_string()], "the other order: still D");
}
