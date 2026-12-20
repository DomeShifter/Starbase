//! Card 368 S13b: check 10 through GET /api/photos/lookalikes. Two copies of one picture that
//! tie on checks 1-9; a.jpg is written first (saved first, and first by path), b.jpg was TAKEN
//! years earlier. The answer's best copy is b.jpg, row 10 shows each copy's date taken, and the
//! loser says "taken later" (before S13b: a.jpg won by its save time / path).

use super::lookalike_fill_date_tests::{OLD_EXIF, SAVED, SAVED_EXIF, taken, two};
use super::lookalike_giver_tests::{fresh, v3};
use super::*;
use serde_json::json;

#[tokio::test]
async fn lookalikes_check10_through_get() {
    let pic = jpeg(&halves(80, 60));
    let app = two("lk-check10-get", taken(&pic, SAVED_EXIF), taken(&pic, OLD_EXIF)).await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let cell = |n: &str| v3(&p, n, "cells").as_array().unwrap().iter().find(|c| c["check"] == json!(10)).cloned().unwrap();
    assert!(cell("a.jpg")["value"].as_str().is_some_and(|d| d.starts_with(SAVED)), "row 10 is a.jpg's date taken: {g}");
    assert!(cell("b.jpg")["value"].as_str().is_some_and(|d| d.starts_with("2013-05-16T10:00:00")), "b.jpg's date taken: {g}");
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "a.jpg", "default")), (json!("keep"), json!("bin")), "the earliest date taken is kept: {g}");
    assert_eq!(p["a.jpg"]["version"]["why"]["key"], json!("lost.later_taken"), "{g}");
    assert_eq!(cell("a.jpg")["outcome"], json!("lost"), "{g}");
}

/// Review "Missing tests (S13b)": a reviewed group whose MEMBERS change when check 10 moves the
/// best copy. a.jpg, b.jpg, c.jpg tie on checks 1-9; the pairs are a-b and b-c only (a group is a
/// star around its best copy). b.jpg is taken first, so it is the best and the group holds all
/// three; ada reviews it ("Keep all"). Then a.jpg's date is set to an earlier day: a.jpg becomes
/// the best and c.jpg (not alike to a.jpg) leaves the group. What the page does: the new group
/// {a, b} is held by the one mark on {a, b, c}, so it STAYS HIDDEN (nothing is written or moved);
/// Undo (the key the group had when reviewed) shows it again, now around a.jpg with 2 files.
#[tokio::test]
async fn check10_reviewed_group_whose_members_change() {
    use super::lookalike_reviewed_tests::{best_of, keep_all, listed, padded, twins_of, undo};
    use super::lookalike_v3_tests::{app_with_bytes, meta, only_pairs};
    let (a, b, c) = ("ada/T/a.jpg", "ada/T/b.jpg", "ada/T/c.jpg");
    let [pa, pb] = twins_of(1600, 1600);
    let mut third = halves(80, 60);
    for x in 4..20 {
        for y in 4..20 {
            third.put_pixel(x, y, image::Rgb([0, 0, 200]));
        }
    }
    let pc = padded(jpeg(&third), 1600);
    let (app, th) = app_with_bytes("lk-check10-members", &["ada"], &[(a, pa), (b, pb), (c, pc)], None).await;
    only_pairs(&app, &th, &[(a, b, "saved"), (b, c, "saved")]).await;
    meta(&app, a, Some("2016-02-02T10:00:00"), None, None);
    meta(&app, b, Some("2013-05-16T10:00:00"), None, None);
    meta(&app, c, Some("2016-02-02T10:00:00"), None, None);
    let (g, p) = listed(&app, "b.jpg").await;
    assert_eq!((best_of(&p).as_str(), g["files_n"].clone()), ("b.jpg", json!(3)), "b.jpg taken first is the best of three: {g}");
    keep_all(&app, &g).await;
    assert!(listed(&app, "b.jpg").await.0.is_null(), "Keep all did not hide the group");
    // Check 10 moves the best copy: a.jpg is now taken first.
    meta(&app, a, Some("2010-01-01T10:00:00"), None, None);
    assert!(listed(&app, "a.jpg").await.0.is_null(), "the group around a.jpg (a subset of the reviewed files) showed again");
    for f in [a, b, c] {
        assert!(app.store.full(f).exists(), "{f}: a page load moved a file");
    }
    // Positive control: without the mark the members really changed.
    undo(&app, &g["key"]).await;
    let (g2, p2) = listed(&app, "a.jpg").await;
    assert!(!g2.is_null(), "Undo did not show the group again");
    assert_eq!(best_of(&p2), "a.jpg", "{g2}");
    assert_eq!(g2["files_n"], json!(2), "c.jpg is not alike to a.jpg, so it left the group: {g2}");
    assert!(!p2.contains_key("c.jpg"), "{g2}");
}

/// Delta review of #1352: the other way, a reviewed group that GAINS a file when check 10 moves
/// the best copy. Pairs a-b and b-c only. a.jpg is taken first, so the group is the star around
/// a.jpg: {a, b}; ada reviews it. Then b.jpg's date is set to an earlier day: b.jpg becomes the
/// best and c.jpg (alike to b.jpg) joins: {a, b, c}. No mark holds c.jpg, so the group SHOWS
/// AGAIN (nothing written, moved or marked by the page load).
#[tokio::test]
async fn check10_reviewed_group_that_gains_a_file_shows_again() {
    use super::lookalike_reviewed_tests::{best_of, keep_all, listed, padded, twins_of};
    use super::lookalike_v3_tests::{app_with_bytes, meta, only_pairs};
    let (a, b, c) = ("ada/T/a.jpg", "ada/T/b.jpg", "ada/T/c.jpg");
    let [pa, pb] = twins_of(1600, 1600);
    let mut third = halves(80, 60);
    for x in 4..20 {
        for y in 4..20 {
            third.put_pixel(x, y, image::Rgb([0, 0, 200]));
        }
    }
    let pc = padded(jpeg(&third), 1600);
    let (app, th) = app_with_bytes("lk-check10-gains", &["ada"], &[(a, pa), (b, pb), (c, pc)], None).await;
    only_pairs(&app, &th, &[(a, b, "saved"), (b, c, "saved")]).await;
    meta(&app, a, Some("2010-01-01T10:00:00"), None, None);
    meta(&app, b, Some("2013-05-16T10:00:00"), None, None);
    meta(&app, c, Some("2016-02-02T10:00:00"), None, None);
    let (g, p) = listed(&app, "a.jpg").await;
    assert_eq!((best_of(&p).as_str(), g["files_n"].clone()), ("a.jpg", json!(2)), "a.jpg taken first: the group is {{a, b}}: {g}");
    keep_all(&app, &g).await;
    assert!(listed(&app, "a.jpg").await.0.is_null(), "Keep all did not hide the group");
    // Check 10 moves the best copy: b.jpg is now taken first, and c.jpg is alike to b.jpg.
    meta(&app, b, Some("2005-01-01T10:00:00"), None, None);
    let (g2, p2) = listed(&app, "a.jpg").await;
    assert!(!g2.is_null(), "a reviewed group that gained c.jpg stayed hidden");
    assert_eq!((best_of(&p2).as_str(), g2["files_n"].clone()), ("b.jpg", json!(3)), "{g2}");
    for f in [a, b, c] {
        assert!(app.store.full(f).exists(), "{f}: a page load moved a file");
    }
}
