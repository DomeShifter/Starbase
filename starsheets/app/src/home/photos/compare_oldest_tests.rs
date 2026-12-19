//! Card 368 slice S12-C: ONE "wins" on the Oldest row. A version whose kept copy gets another
//! version's date taken (the server's `v3.plan.replaced`, worked out by the design crate's
//! `arriving_all`, the function Keep runs) has no win of its own there and says so. The scene is
//! James's 17 Dec group (`scene_s1_plans`): A, B version 1 (B goes to the Bin), C, D version 2
//! (D goes to the Bin). Every plan below is shaped as `lookalike_route` writes it.
use super::super::compare_ui::date_note;
use super::super::lookalikes::LGroup;
use super::tests::scene_s1_plans;
use super::*;
use serde_json::{Value as Json, json};

fn plan(field: &str, from: &str) -> Json {
    json!({"keeper": "C-0-0", "goes": [], "added": [],
           "replaced": {"field": field, "from": from, "file": "A-0-0", "value": "2013-05-16T10:00:00", "was": "2014-06-09T10:00:00"},
           "typed": false})
}

fn row10(g: &LGroup) -> Vec<(Mark, Option<i64>)> {
    let m = Model::build(g, true).unwrap();
    m.rows.iter().find(|r| r.check == 10).unwrap().cells.iter().map(|c| (c.mark, c.gets_date_of)).collect()
}

fn wins(r: &[(Mark, Option<i64>)]) -> usize {
    r.iter().filter(|c| c.0 == Mark::Best).count()
}

/// James 19 Dec: "Oldest file has two wins, one for each version ... there should only be one winner".
#[test]
fn a_version_that_gets_the_other_versions_date_has_no_win_of_its_own() {
    let before = row10(&scene_s1_plans(&[]));
    assert_eq!(wins(&before), 2, "today: one win per version");
    assert!(before.iter().all(|c| c.1.is_none()), "no plan, no note");
    let r = row10(&scene_s1_plans(&[(2, plan("date", "A"))]));
    assert_eq!(wins(&r), 1, "one winner on the page");
    assert_eq!(r[0].0, Mark::Best, "version 1's best copy wins");
    // The scene numbers its versions 1 and 2 as the server's `version` (the page prints it +1).
    assert_eq!(r[2].1, Some(1), "the kept copy of the second version gets the date of the first (A's version)");
    assert_eq!(r.iter().filter(|c| c.1.is_some()).count(), 1, "the note is on that one cell");
    assert_eq!(date_note(1), "gets the date of Version 2", "the page counts the server's version +1");
}

/// The page promises only what the plan does: every doubt leaves each version its own winner.
#[test]
fn nothing_is_promised_unless_the_plan_names_a_kept_copy_of_another_version() {
    for (name, plans) in [
        ("a copy that goes to the Bin is not a kept giver", vec![(2, plan("date", "B"))]),
        ("the same version, a copy that goes", vec![(2, plan("date", "D"))]),
        ("the same version, a kept copy", vec![(2, plan("date", "C"))]),
        ("a copy the group does not have", vec![(2, plan("date", "Z"))]),
        ("not a date", vec![(2, plan("place", "A"))]),
        ("a Bin column never gets a note", vec![(3, plan("date", "A"))]),
        ("a plan that is not an object", vec![(2, json!("replaced"))]),
        ("a plan with a non-text giver", vec![(2, json!({"replaced": {"field": "date", "from": 7}}))]),
    ] {
        let r = row10(&scene_s1_plans(&plans));
        assert_eq!(wins(&r), 2, "{name}: each version keeps its own winner");
        assert!(r.iter().all(|c| c.1.is_none()), "{name}: no note");
    }
}

/// The plan was worked out for the server's own ticks: a flipped tick, or a version made best by
/// hand, promises nothing (the same trust `details` uses).
#[test]
fn a_changed_tick_or_a_reworked_version_promises_nothing() {
    let mut g = scene_s1_plans(&[(2, plan("date", "A"))]);
    assert_eq!(wins(&row10(&g)), 1);
    g.pics[1].ticked = false; // B was a Bin copy by default: now kept
    let r = row10(&g);
    assert_eq!(wins(&r), 2);
    assert!(r.iter().all(|c| c.1.is_none()));
    let mut g = scene_s1_plans(&[(2, plan("date", "A"))]);
    g.pics[2].v3.as_mut().unwrap().reworked = true;
    assert!(row10(&g).iter().all(|c| c.1.is_none()), "a reworked version: no note");
    // A moment photo (a different picture that stays) neither gets nor gives a date.
    for moment in [2, 0] {
        let mut g = scene_s1_plans(&[(2, plan("date", "A"))]);
        g.pics[moment].v3.as_mut().unwrap().moment = true;
        assert!(row10(&g).iter().all(|c| c.1.is_none()), "a moment photo (column {moment}): no note");
    }
}

/// An answer from a server that sends no plan at all (or a `null` one) keeps today's marks.
#[test]
fn a_missing_plan_keeps_todays_marks() {
    let none = row10(&scene_s1_plans(&[(2, Json::Null)]));
    assert_eq!(wins(&none), 2);
    assert!(none.iter().all(|c| c.1.is_none()));
}

/// A tie: two versions with an equal earliest date have no replace in the server's plan (null):
/// both keep their win and nobody gets a note.
#[test]
fn equal_earliest_dates_are_a_tie_with_two_wins_and_no_note() {
    let r = row10(&scene_s1_plans(&[
        (0, json!({"keeper": "A-0-0", "goes": [], "added": [], "replaced": null, "typed": false})),
        (2, json!({"keeper": "C-0-0", "goes": [], "added": [], "replaced": null, "typed": false})),
    ]));
    assert_eq!(wins(&r), 2);
    assert!(r.iter().all(|c| c.1.is_none()));
}

#[test]
fn parse_reads_the_plans_date_giver_exactly() {
    let g = scene_s1_plans(&[(2, plan("date", "A")), (3, plan("place", "A"))]);
    let of = |i: usize| g.pics[i].v3.as_ref().unwrap().compare.date_from.clone();
    assert_eq!(of(2).as_deref(), Some("A"));
    assert_eq!(of(3), None, "a place is not a date");
    assert_eq!(of(0), None);
}

// ---- the page and Keep are ONE function: the design crate's `arriving_all` -------------------

use starbase_design::lookalike_arrive::{Can, ColAll, File, Vals, arriving_all};

fn dated(path: &str, date: &str, own: bool) -> File {
    File {
        path: path.to_string(),
        can: Can { own, may_edit: own, writable: own },
        may_bin: own,
        entry: Some(7),
        time: 100,
        vals: Vals { taken: Some(date.to_string()), ..Vals::default() },
        ..File::default()
    }
}

/// James's group as the design crate reads it: A, B = version 1 (B goes to the Bin), C, D =
/// version 2 (D goes). A's file is dated 2013, C's 2014; `own_a` = whether A's file is mine.
fn design_cols(own_a: bool, apart: bool) -> Vec<ColAll> {
    let col = |v: usize, best: usize, f: File| ColAll { version: v, version_best: best, files: vec![f], ..ColAll::default() };
    let mut cols = vec![
        col(0, 0, dated("a.jpg", "2013-05-16T10:00:00", own_a)),
        col(0, 0, dated("b.jpg", "2019-06-03T18:00:00", true)),
        col(1, 2, dated("c.jpg", "2014-06-09T10:00:00", true)),
        col(1, 2, dated("d.jpg", "2019-06-03T18:00:00", true)),
    ];
    if apart {
        cols[0].apart = vec![2];
        cols[2].apart = vec![0];
    }
    cols
}

/// What `lookalike_route` writes into `v3.plan` from the design plan, column by column.
fn server_plans(cols: &[ColAll]) -> Vec<(usize, Json)> {
    let plan = arriving_all(cols, &[false, true, false, true], "2026-12-17T12:00:00");
    let ids = ["A", "B", "C", "D"];
    (0..cols.len())
        .map(|k| {
            let replaced = plan.replaced[k].map(|g| {
                json!({"field": g.field.id(), "from": ids[g.from], "file": format!("{}-0-0", ids[g.from]), "value": cols[g.from].files[g.file].vals.taken, "was": cols[k].files[0].vals.taken})
            });
            (k, json!({"keeper": format!("{}-0-0", ids[k]), "goes": [], "added": [], "replaced": replaced, "typed": false}))
        })
        .collect()
}

/// The note appears on exactly the columns the design plan replaces: the same fixture, both
/// readers. The control first (the replace happens), then every case where it must not.
#[test]
fn the_page_notes_exactly_what_the_design_plan_replaces() {
    for (name, own_a, apart, noted) in [
        ("control: my own kept file of version 1 gives", true, false, true),
        ("someone else's file never gives", false, false, false),
        ("a Not duplicates mark between the versions: nothing crosses", true, true, false),
    ] {
        let cols = design_cols(own_a, apart);
        let plans = server_plans(&cols);
        let replaces = plans.iter().filter(|(_, p)| !p["replaced"].is_null()).count();
        assert_eq!(replaces, usize::from(noted), "{name}: the plan itself");
        let r = row10(&scene_s1_plans(&plans));
        assert_eq!(r.iter().filter(|c| c.1.is_some()).count(), replaces, "{name}: the page notes what the plan replaces");
        assert_eq!(wins(&r), 2 - replaces, "{name}: a win only where the plan keeps the version's own date");
    }
}
