//! Card 368 S13b: check 10 through GET /api/photos/lookalikes. Two copies of one picture that
//! tie on checks 1-9 (not identical copies: their bytes differ); a.jpg is written first (saved
//! first, and first by path), b.jpg was TAKEN years earlier. Row 10 shows each copy's date taken.
//! Option B (owner: the date never chooses which pictures form a group, nor the copy a group is
//! built around): a.jpg stays the group's best copy, as on main; b.jpg wins row 10 against it
//! (a close call, "better" on row 10). The two are one Compare version (same look, not identical
//! copies), whose kept copy is the group's centre, so b.jpg's default is still Bin, as on main:
//! option B moves the best copy by the date only inside a set of IDENTICAL copies.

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
    // Was (#1352 at 025c9afc): b.jpg kept, a.jpg Bin, "lost.later_taken" (the date chose the centre).
    assert_eq!(super::lookalike_reviewed_tests::best_of(&p), "a.jpg", "the centre stays the save-time best: {g}");
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default")), (json!("keep"), json!("bin")), "as on main: {g}");
    // Seen 20 Dec, handed to the lead (not decided here): the older per-group counts follow the
    // close call (b.jpg "stay"), so the group says 0 to free while its version's default is Bin.
    assert_eq!((g["bin_n"].clone(), g["lost_counts"]["close_call"].clone()), (json!(0), json!(1)), "{g}");
    assert_eq!(p["b.jpg"]["version"]["why"]["key"], json!("close_call"), "{g}");
    assert_eq!((cell("a.jpg")["outcome"].clone(), cell("b.jpg")["outcome"].clone()), (json!("best"), json!("better")), "{g}");
}

/// Card 368 option B (owner: the date may change the best copy, NOT which pictures form a group).
/// a.jpg, b.jpg, c.jpg tie on checks 1-9; the pairs are a-b and b-c only (a group is a star around
/// its centre). Was (#1352 at 025c9afc) "a reviewed group whose MEMBERS change": a.jpg's date
/// moved the centre and c.jpg left. Now the group, its centre and its members stay as they were
/// when a date changes: the reviewed group stays hidden and Undo shows the SAME group again.
#[tokio::test]
async fn check10_reviewed_group_keeps_its_members_when_a_date_changes() {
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
    let (g, p) = listed(&app, "a.jpg").await;
    assert!(!g.is_null(), "no group holds a.jpg");
    let names = |p: &std::collections::HashMap<String, serde_json::Value>| -> Vec<String> {
        let mut n: Vec<String> = p.keys().cloned().collect();
        n.sort();
        n
    };
    let (best0, names0, files0) = (best_of(&p), names(&p), g["files_n"].clone());
    keep_all(&app, &g).await;
    assert!(listed(&app, "a.jpg").await.0.is_null(), "Keep all did not hide the group");
    // a.jpg is now taken first of all (it would be the centre by the date).
    meta(&app, a, Some("2010-01-01T10:00:00"), None, None);
    assert!(listed(&app, "a.jpg").await.0.is_null(), "a date change showed the reviewed group again");
    for f in [a, b, c] {
        assert!(app.store.full(f).exists(), "{f}: a page load moved a file");
    }
    // Undo: the very same group (centre and members) shows again.
    undo(&app, &g["key"]).await;
    let (g2, p2) = listed(&app, "a.jpg").await;
    assert!(!g2.is_null(), "Undo did not show the group again");
    assert_eq!((best_of(&p2), names(&p2), g2["files_n"].clone()), (best0, names0, files0), "the group changed after a date change: {g2}");
}

/// Delta review of #1352, the other way: was "a reviewed group that GAINS a file when check 10
/// moves the best copy" (b.jpg's earlier date made it the centre and c.jpg joined). Option B: a
/// date change never adds a member, so the reviewed group stays hidden and c.jpg never joins it.
#[tokio::test]
async fn check10_reviewed_group_never_gains_a_file_by_a_date() {
    use super::lookalike_reviewed_tests::{keep_all, listed, padded, twins_of};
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
    assert!(!g.is_null(), "no group holds a.jpg");
    let had_c = p.contains_key("c.jpg");
    keep_all(&app, &g).await;
    assert!(listed(&app, "a.jpg").await.0.is_null(), "Keep all did not hide the group");
    // b.jpg is now taken first of all, and c.jpg is alike to b.jpg.
    meta(&app, b, Some("2005-01-01T10:00:00"), None, None);
    assert!(listed(&app, "a.jpg").await.0.is_null(), "a date change reshaped the reviewed group (it showed again)");
    let (gc, pc2) = listed(&app, "c.jpg").await;
    assert!(had_c || gc.is_null() || !pc2.contains_key("a.jpg"), "c.jpg joined a.jpg's group by a date: {gc}");
    for f in [a, b, c] {
        assert!(app.store.full(f).exists(), "{f}: a page load moved a file");
    }
}
