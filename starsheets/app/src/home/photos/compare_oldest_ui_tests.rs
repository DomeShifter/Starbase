//! Card 368 slice S13f-1: what the page paints on the "Earliest date taken" row (read from the
//! drawn targets: the tick's "wins"), on James's group. From #1313's `compare_oldest_ui_tests.rs`.
use super::super::compare_model::tests::{scene_s1_dates, scene_s1_only, scene_s1_three};
use super::tests::{drawn, open_all};
use egui_kittest::kittest::Queryable;

fn wins_on_row10(h: &egui_kittest::Harness<'static, super::super::PhotoMode>, n: usize) -> Vec<usize> {
    (0..n).filter(|ci| drawn(&h.ctx, &format!("look:cmp:wins:10:{ci}")).is_some()).collect()
}

#[test]
fn kittest_one_wins_on_the_earliest_date_taken_row() {
    let h = open_all(scene_s1_dates(&[]));
    assert_eq!(wins_on_row10(&h, 4), vec![0], "only version 1's best copy (taken 2013) wins; version 2's (2014) does not");
    assert!(h.query_by_label_contains("Earliest date taken").is_some(), "the row's name");
    assert!(h.query_by_label_contains("Jun 2014").is_some(), "the later version still shows its date");
}

#[test]
fn kittest_the_same_day_across_versions_draws_no_wins() {
    let h = open_all(scene_s1_dates(&[(2, Some("2013-05-16T09:00:00Z"), "best")]));
    assert_eq!(wins_on_row10(&h, 4), Vec::<usize>::new());
}

#[test]
fn kittest_three_versions_draw_one_wins() {
    // A 2013, C 2014, E 2015: only A (the first column, always in view) wins.
    let h = open_all(scene_s1_three(&[]));
    assert_eq!(wins_on_row10(&h, 6), vec![0], "one winner among three versions");
}

#[test]
fn kittest_two_lone_versions_draw_wins_on_the_earlier() {
    let h = open_all(scene_s1_only(&[0, 2], &[]));
    assert_eq!(wins_on_row10(&h, 2), vec![0], "A (2013) wins; C (2014) does not");
}

#[test]
fn kittest_wins_is_on_the_kept_copy_not_a_same_day_bin_copy() {
    let h = open_all(scene_s1_dates(&[(1, Some("2013-05-16T09:00:00Z"), "better")]));
    assert_eq!(wins_on_row10(&h, 4), vec![0]);
}

#[test]
fn kittest_a_version_still_being_read_draws_no_wins() {
    let h = open_all(scene_s1_only(&[0, 2], &[(2, Some("unread"), "best")]));
    assert_eq!(wins_on_row10(&h, 2), Vec::<usize>::new());
}

#[test]
fn kittest_a_bin_copy_taken_a_day_earlier_draws_the_wins() {
    let h = open_all(scene_s1_dates(&[(1, Some("2013-05-15T10:00:00Z"), "better")]));
    assert_eq!(wins_on_row10(&h, 4), vec![1], "B, taken the day before A");
}
