//! Card 368 slice S12-C: what the page paints for the one Oldest winner (read from the drawn
//! targets: the tick's "wins", the green note), on James's group with the server's plan.
use super::super::compare_model::tests::scene_s1_plans;
use super::tests::{drawn, open_all};
use egui_kittest::kittest::Queryable;
use serde_json::json;

fn replaced_from_a() -> serde_json::Value {
    json!({"keeper": "C-0-0", "goes": [], "added": [],
           "replaced": {"field": "date", "from": "A", "file": "A-0-0", "value": "2013-05-16T10:00:00", "was": "2014-06-09T10:00:00"},
           "typed": false})
}

#[test]
fn kittest_one_wins_on_the_oldest_row_and_the_other_version_says_where_its_date_comes_from() {
    let h = open_all(scene_s1_plans(&[(2, replaced_from_a())]));
    let wins: Vec<usize> = (0..4).filter(|ci| drawn(&h.ctx, &format!("look:cmp:wins:10:{ci}")).is_some()).collect();
    assert_eq!(wins, vec![0], "only version 1's best copy wins the Oldest row");
    let notes: Vec<usize> = (0..4).filter(|ci| drawn(&h.ctx, &format!("look:cmp:note:10:{ci}")).is_some()).collect();
    assert_eq!(notes, vec![2], "only the kept copy that gets a date says so");
    // The scene's first version is numbered 1 (the page prints it +1).
    assert_eq!(h.query_all_by_label("gets the date of Version 2").count(), 1);
    assert!(h.query_by_label_contains("saved first wins, across all versions").is_some(), "the row's rule");
}

#[test]
fn kittest_without_a_plan_each_version_keeps_its_own_win_and_no_note_is_drawn() {
    let h = open_all(scene_s1_plans(&[]));
    let wins = (0..4).filter(|ci| drawn(&h.ctx, &format!("look:cmp:wins:10:{ci}")).is_some()).count();
    assert_eq!(wins, 2);
    assert_eq!(h.query_all_by_label_contains("gets the date of").count(), 0);
}
