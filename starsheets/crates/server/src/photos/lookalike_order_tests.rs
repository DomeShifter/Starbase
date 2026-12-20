//! Card 368 S3a (spec P2, M4-M6; James 17 Dec + Q2): the best-copy checks in the new order,
//! camera original 4th and file size 5th, through the real HTTP routes. Only the order of the
//! lists changed: every check keeps its id, so an open tab of today's app still names each row.
//!
//! The scene: a.jpg and b.jpg are two re-saves of one size in pixels and one save quality.
//! a.jpg records a place and is 1,200 bytes; b.jpg records none and is 1,300 bytes (8% bigger).
//! Under the old order the place decided (a.jpg); now the bigger file does (b.jpg).

use super::http::get;
use super::lookalike_reviewed_tests::{PLACE, best_of, keep_all, listed, padded, twins_of, undo};
use super::lookalike_v3_tests::{app_with_bytes, meta, only_pairs, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const A: &str = "ada/T/a.jpg";
const B: &str = "ada/T/b.jpg";
/// The check ids in the order James chose (spec P2).
const ORDER: [u64; 10] = [1, 2, 3, 4, 9, 5, 6, 7, 8, 10];
/// The answer of this scene as the fixed server sent it, in the app's folder: the app's own test
/// of the same name reads it with today's parsing code (compare_model_tests.rs).
const APP_FIXTURE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/src/home/photos/lookalikes_order_s3a.json"));

/// ada's library (see the file's top) and each file's thumbnail key. Both files were saved at
/// the same second, so "oldest file" decides nothing and the answer is the same on every run.
async fn scene(what: &str) -> (Shared, HashMap<String, String>) {
    let [a, b] = twins_of(1200, 1300);
    scene_of(what, &[(A, a), (B, b)], &[(A, B, "saved")]).await
}

/// ada's library of `files` with exactly the pairs `list`; the first file records a place.
async fn scene_of(what: &str, files: &[(&str, Vec<u8>)], list: &[(&str, &str, &str)]) -> (Shared, HashMap<String, String>) {
    let saved = std::time::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    let (app, th) = app_with_bytes(what, &["ada"], files, Some(saved)).await;
    // The worker is done and no pair is left: it has no marks to read.
    only_pairs(&app, &th, &[]).await;
    // Both files' marks are stored BEFORE their pair exists, by the worker's own two calls
    // (`shot_of`). A pair whose marks are missing sends the worker to read them in the
    // background, and it stores what it read whenever it gets there: after `set_notes` under
    // load, which put both back to "no camera notes" (1 run in 20, 17 Dec).
    let svc = service(&app.store).unwrap();
    for (path, bytes) in files {
        let m = crate::photos::copy_marks::copy_marks(bytes);
        let edited = crate::photos::copy_marks::edited_name(path);
        svc.with_db(|ix| crate::photos::lookalike::marks_save(ix, &th[*path], &m, edited, true)).unwrap();
    }
    pairs(&app, &th, list);
    let unread = svc.with_db(|ix| crate::photos::lookalike::marks_stale(ix, 10)).unwrap();
    assert!(unread.is_empty(), "the worker would read marks behind the test: {unread:?}");
    meta(&app, files[0].0, None, PLACE, None);
    (app, th)
}

/// Data review of #1185 (17 Dec): the copies that lost follow the order the checks are asked in,
/// and that order picks each version's best copy, so it decides what is binned by default.
/// a.jpg (2,000 bytes, a place) is the best. b.jpg (1,800 bytes) lost at file size, asked 5th;
/// c.jpg (2,000 bytes, no place) lost at the place, asked 7th. b and c are re-saves of each
/// other and each is a colour change of a.jpg, so they are one version of their own: its best
/// is c.jpg, the bigger file, and b.jpg is the one to bin. Sorted by check id (9 before 6) the
/// smaller b.jpg was kept and c.jpg binned.
#[tokio::test]
async fn of_two_copies_that_lost_the_bigger_file_is_kept_not_the_one_whose_check_has_the_higher_id() {
    const C: &str = "ada/T/c.jpg";
    let [a, b] = twins_of(2000, 1800);
    let mut c = halves(80, 60);
    for x in 4..20 {
        for y in 4..20 {
            c.put_pixel(x, y, image::Rgb([230, 230, 0]));
        }
    }
    let files = [(A, a), (B, b), (C, padded(jpeg(&c), 2000))];
    let (app, _) = scene_of("lk-order-losers", &files, &[(A, B, "colours"), (A, C, "colours"), (B, C, "saved")]).await;
    let (g, p) = listed(&app, "a.jpg").await;
    let sizes: Vec<Value> = ["a.jpg", "b.jpg", "c.jpg"].iter().map(|n| p[*n]["size"].clone()).collect();
    assert_eq!((best_of(&p).as_str(), g["files_n"].clone(), sizes), ("a.jpg", json!(3), vec![json!(2000), json!(1800), json!(2000)]), "setup: {g}");
    let v3 = |n: &str, field: &str| p[n]["v3"][field].clone();
    assert_eq!((v3("a.jpg", "version_best"), v3("a.jpg", "default")), (p["a.jpg"]["id"].clone(), json!("keep")), "{g}");
    // b and c are one version; its best is c.jpg, the bigger file.
    assert_eq!((v3("b.jpg", "version"), v3("b.jpg", "version_best")), (v3("c.jpg", "version"), p["c.jpg"]["id"].clone()), "{g}");
    assert_eq!(v3("c.jpg", "version_best"), p["c.jpg"]["id"], "{g}");
    assert_eq!((v3("c.jpg", "default"), v3("b.jpg", "default")), (json!("keep"), json!("bin")), "{g}");
    // Why a.jpg is the best: the checks it won, in the order they are asked (file size, place).
    assert_eq!(p["a.jpg"]["version"]["why"]["checks"], json!([9, 6]), "{g}");
}

fn ids(cells: &Value) -> Vec<u64> {
    cells.as_array().into_iter().flatten().filter_map(|c| c["check"].as_u64()).collect()
}

/// The "camera notes kept" mark of one picture as stored (what "camera original" is read from).
fn notes(app: &Shared, thumb: &str) -> Option<bool> {
    service(&app.store)
        .unwrap()
        .with_db(|ix| ix.conn().query_row("SELECT notes FROM lookalike_shot WHERE thumb = ?1", [thumb], |r| r.get(0)).unwrap())
}

fn set_notes(app: &Shared, thumb: &str, to: Option<bool>) {
    let n = service(&app.store)
        .unwrap()
        .with_db(|ix| ix.conn().execute("UPDATE lookalike_shot SET notes = ?2 WHERE thumb = ?1", rusqlite::params![thumb, to]).unwrap());
    assert_eq!(n, 1, "no stored marks for {thumb}");
}

/// M5: the cells of every copy (the Compare table's and the old group-best ones) and the rule
/// panel's lists come in the new order, each check under the id it always had.
#[tokio::test]
async fn the_answer_lists_checks_in_the_new_order_with_the_old_ids() {
    let (app, _) = scene("lk-order-ids").await;
    let (g, p) = listed(&app, "a.jpg").await;
    assert_eq!((p["a.jpg"]["size"].clone(), p["b.jpg"]["size"].clone()), (json!(1200), json!(1300)), "setup: {g}");
    for n in ["a.jpg", "b.jpg"] {
        assert_eq!(ids(&p[n]["v3"]["cells"]), ORDER, "{n} v3: {g}");
        assert_eq!(ids(&p[n]["version"]["cells"]), ORDER, "{n} version: {g}");
    }
    // The bigger file is the best; a.jpg lost at file size, still check 9, with its old words.
    assert_eq!(best_of(&p), "b.jpg", "{g}");
    assert_eq!(p["a.jpg"]["v3"]["decided_by"]["check"], json!(9), "{g}");
    assert_eq!(p["a.jpg"]["v3"]["decided_by"]["mine"]["bytes"], json!(1200), "{g}");
    assert_eq!(p["a.jpg"]["version"]["why"]["key"], json!("lost.smaller_file"), "{g}");
    let cell = |n: &str, check: u64| p[n]["v3"]["cells"].as_array().unwrap().iter().find(|c| c["check"] == json!(check)).cloned().unwrap();
    assert_eq!((cell("a.jpg", 9)["outcome"].clone(), cell("a.jpg", 6)["outcome"].clone()), (json!("lost"), json!("better")), "{g}");
    assert_eq!(cell("a.jpg", 6)["value"]["lat"], json!(51.5), "check 6 is still the place: {g}");
    // The rule panel: re-saved pairs ask file size 5th; same-picture pairs are as before.
    let all = get(&app, "/api/photos/lookalikes", Some("ada"), &[]).await;
    assert_eq!(all.json["rule"], json!({"same": [1, 2, 5, 6, 7, 8, 10], "resave": [1, 2, 3, 4, 9, 6, 7, 8, 10]}), "{}", all.json["rule"]);
}

/// Old tabs: today's app reads this very answer and names every row (the app's test of the same
/// name parses the file compared here). What the app needs to model a column at all is checked
/// here too: all 10 ids, each once.
#[tokio::test]
async fn todays_app_names_every_row_of_the_new_answer_correctly() {
    let (app, _) = scene("lk-order-app").await;
    let (g, p) = listed(&app, "a.jpg").await;
    let real: Vec<Value> =
        ["a.jpg", "b.jpg"].iter().map(|n| json!({"name": n, "cells": p[*n]["v3"]["cells"], "decided_by": p[*n]["v3"]["decided_by"]})).collect();
    for c in &real {
        let mut seen = ids(&c["cells"]);
        seen.sort();
        assert_eq!(seen, (1..=10).collect::<Vec<u64>>(), "the app models nothing without all 10 checks: {g}");
    }
    let real = Value::Array(real);
    let fixture: Value = serde_json::from_str(APP_FIXTURE).expect("lookalikes_order_s3a.json is not JSON");
    assert_eq!(real, fixture, "the app's fixture is not the server's answer. The server's answer:\n{real}\n");
}

/// Card 390 S3a: the same answer (the app's fixture) with no stored date facts and with facts
/// for other sizes and times only (all ignored). This scene's pictures hold no date, so its
/// builds store none: its "full" table is the empty one. Neither fixture scene (this one, the
/// viewer's) has a dated row, so neither proves anything about facts that ARE used: the dated
/// scene's whole answer is compared in `date_facts_tests::the_whole_dated_answer_is_the_same_
/// byte_for_byte_whatever_facts_are_stored`.
#[tokio::test]
async fn the_answer_is_the_same_whatever_date_facts_are_stored() {
    let (app, _) = scene("lk-order-facts").await;
    let fixture: Value = serde_json::from_str(APP_FIXTURE).expect("lookalikes_order_s3a.json is not JSON");
    for state in ["empty", "other"] {
        super::date_facts_tests::facts_state(&app, state);
        let (g, p) = listed(&app, "a.jpg").await;
        let real: Vec<Value> =
            ["a.jpg", "b.jpg"].iter().map(|n| json!({"name": n, "cells": p[*n]["v3"]["cells"], "decided_by": p[*n]["v3"]["decided_by"]})).collect();
        assert_eq!(Value::Array(real), fixture, "{state}: the answer changed: {g}");
    }
}

/// Card 390 S3b: the same answer (the app's fixture) with no kept details files, the ones the
/// last build kept (this scene's pictures have none: "none" kept and answered without a read)
/// and copies for other keys holding a rated and dated details file (ignored).
#[tokio::test]
async fn the_answer_is_the_same_whatever_details_files_are_kept() {
    let (app, _) = scene("s390g-order").await;
    let fixture: Value = serde_json::from_str(APP_FIXTURE).expect("lookalikes_order_s3a.json is not JSON");
    for state in ["empty", "full", "other"] {
        super::side_facts_tests::sides_state(&app, state);
        let (g, p) = listed(&app, "a.jpg").await;
        let real: Vec<Value> =
            ["a.jpg", "b.jpg"].iter().map(|n| json!({"name": n, "cells": p[*n]["v3"]["cells"], "decided_by": p[*n]["v3"]["decided_by"]})).collect();
        assert_eq!(Value::Array(real), fixture, "{state}: the answer changed: {g}");
    }
}

/// M6: ada reviewed the group ("Keep all") while a.jpg was the best copy. The new order makes
/// b.jpg the best, which changes the group's key: the group stays hidden, because the mark is
/// held by its files (SK). While she reviews it a.jpg is the best under either order: it is the
/// camera original then (notes kept; b.jpg's are stripped), which beats a bigger file.
#[tokio::test]
async fn a_reviewed_group_whose_best_changes_under_the_new_order_stays_hidden() {
    let (app, th) = scene("lk-order-reviewed").await;
    let was = (notes(&app, &th[A]), notes(&app, &th[B]));
    set_notes(&app, &th[A], Some(true));
    set_notes(&app, &th[B], Some(false));
    let (g, p) = listed(&app, "a.jpg").await;
    assert_eq!((best_of(&p).as_str(), g["files_n"].clone()), ("a.jpg", json!(2)), "{g}");
    keep_all(&app, &g).await;
    assert!(listed(&app, "a.jpg").await.0.is_null(), "Keep all did not hide the group");
    // Neither is a camera original any more: only the order of file size and place decides.
    set_notes(&app, &th[A], was.0);
    set_notes(&app, &th[B], was.1);
    assert!(listed(&app, "a.jpg").await.0.is_null(), "a reviewed group showed again because the new order changed its best copy");
    assert!(app.store.full(A).exists() && app.store.full(B).exists());
    // Positive control: without the mark the same read lists it, b.jpg the best under a new key.
    undo(&app, &g["key"]).await;
    let (g2, p2) = listed(&app, "a.jpg").await;
    assert!(!g2.is_null(), "Undo did not show the group again");
    assert_eq!(best_of(&p2), "b.jpg", "the bigger file is not the best: {g2}");
    assert_ne!(g2["key"], g["key"], "the test never changed the group's key: {g2}");
}
