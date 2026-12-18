//! Card 368 S4a on the Exact copies page (spec 3c, S1, E9): Keep there is the same path, so with
//! `"fill": 2` a kept exact copy's missing date is filled from the other copies, kept or binned;
//! a date in a kept copy's details file (typed) is never touched. Through the real HTTP routes.
//!
//! Not here yet (spec E18, S5): "a HEIC receiver takes the date" and "a group of two videos
//! still works". `app_with_bytes` waits for every file to be read and never sees a file Photos
//! can't decode, so those two need a set-up of their own.

use super::http::{get, send};
use super::lookalike_fill_tests::{NEW, date_of, give};
use super::lookalike_giver_tests::OLD;
use super::lookalike_keep_moves_tests::{KEEP, binned, side_of};
use super::lookalike_v3_tests::app_with_bytes;
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const DIRS: [&str; 3] = ["A", "B", "C"];

/// The Exact copies group holding file `id`, as ada sees it now.
async fn exact(app: &Shared, id: &str) -> Value {
    super::lookalike_cache::changed(&app.store.root);
    let g = get(app, "/api/photos/duplicates", Some("ada"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let has = |g: &&Value| g["photos"].as_array().into_iter().flatten().any(|p| p["id"] == id);
    g.json["groups"].as_array().into_iter().flatten().find(has).cloned().unwrap_or_else(|| panic!("no Exact copies group with {id}: {}", g.json))
}

/// Spec 3c (S1, E9): three identical files. B (kept) has the earlier date in its details file,
/// C (binned) a later one, A (kept) none: A takes B's date, the earliest, from a copy that
/// stays, and B, whose date is typed, is byte-identical afterwards.
#[tokio::test]
async fn p5_exact_group_fills_the_kept_copy_and_one_with_a_typed_date_keeps_it() {
    let bytes = jpeg(&halves(60, 40));
    let path = |d: &str| format!("ada/{d}/p.jpg");
    let paths: Vec<String> = DIRS.map(path).to_vec();
    let files: Vec<(&str, Vec<u8>)> = paths.iter().map(|p| (p.as_str(), bytes.clone())).collect();
    let (app, _) = app_with_bytes("fill-exact", &["ada"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    let index: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let id = |d: &str| index[&path(d)].clone();
    give(&app, &path("B"), OLD);
    give(&app, &path("C"), NEW);
    let b_before = side_of(&app, &path("B"));
    let g = exact(&app, &id("A")).await;
    // His ticks: only C goes. What the page shows for them: B's date arrives on A.
    let shown = json!([{"to": id("A"), "field": "date", "from": id("B")}]);
    let body = json!({"exact": {"key": g["key"], "stamp": g["stamp"]}, "bin": [id("C")], "chosen": [id("C")], "fill": 2, "shown": shown});
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("C")]), "{}", r.json);
    assert_eq!(date_of(&app, &path("A")).as_deref(), Some(OLD), "the kept copy without a date takes the earliest one, from a copy that stays");
    assert_eq!(side_of(&app, &path("B")), b_before, "a date in a kept copy's details file is never touched");
    for d in ["A", "B"] {
        assert_eq!(std::fs::read(app.store.full(&path(d))).unwrap(), bytes, "{d}: the picture file is never written");
    }
}
