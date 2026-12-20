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
    // One version only: the same (the Best copy, never the Bin copy).
    let g = scene_s1_only(&[0, 1], &[(1, Some("2013-05-16T09:00:00Z"), "better")]);
    assert_eq!(ticked(&g), vec![0], "one version: the kept copy");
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
