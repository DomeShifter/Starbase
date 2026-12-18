//! Card 368 S4a on the Exact copies page (spec 3c, S1, S5, E9, E18): Keep there is the same path,
//! so with `"fill": 2` a kept exact copy's missing date is filled from the other copies, kept
//! or binned; a date in a kept copy's details file (typed) is never touched. Details are stored
//! beside the file, never inside it, so a HEIC receiver takes a date like any other; a group
//! of videos still keeps and bins as before. Through the real HTTP routes.

use super::http::{get, send};
use super::lookalike_fill_tests::{NEW, date_of, give};
use super::lookalike_giver_tests::OLD;
use super::lookalike_keep_moves_tests::{KEEP, binned, side_of};
use super::lookalike_v3_tests::app_with_bytes;
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const DIRS: [&str; 3] = ["A", "B", "C"];

/// Three identical files `name` in ada/A, ada/B and ada/C, and each one's id by folder.
async fn three(what: &str, name: &str, bytes: Vec<u8>) -> (Shared, HashMap<&'static str, String>) {
    let paths: Vec<String> = DIRS.iter().map(|d| format!("ada/{d}/{name}")).collect();
    let files: Vec<(&str, Vec<u8>)> = paths.iter().map(|p| (p.as_str(), bytes.clone())).collect();
    let (app, _) = app_with_bytes(what, &["ada"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    let index: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let ids = DIRS.iter().zip(&paths).map(|(d, p)| (*d, index[p].clone())).collect();
    (app, ids)
}

/// The Exact copies group holding file `id`, as ada sees it now.
async fn exact(app: &Shared, id: &str) -> Value {
    super::lookalike_cache::changed(&app.store.root);
    let g = get(app, "/api/photos/duplicates", Some("ada"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let has = |g: &&Value| g["photos"].as_array().into_iter().flatten().any(|p| p["id"] == id);
    g.json["groups"].as_array().into_iter().flatten().find(has).cloned().unwrap_or_else(|| panic!("no Exact copies group with {id}: {}", g.json))
}

/// A filling Keep on Exact copies: `bin` are his ticks, `shown` what the page drew for them.
fn fill_body(g: &Value, bin: &[&str], shown: Value) -> String {
    json!({"exact": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": bin, "fill": 2, "shown": shown}).to_string()
}

/// B (kept) has the earlier date in its details file, C (binned) a later one, A (kept) none:
/// A takes B's date, the earliest, and B is byte-identical afterwards.
async fn kept_copy_is_filled(what: &str, name: &str, bytes: Vec<u8>) {
    let (app, ids) = three(what, name, bytes.clone()).await;
    let path = |d: &str| format!("ada/{d}/{name}");
    give(&app, &path("B"), OLD);
    give(&app, &path("C"), NEW);
    let b_before = side_of(&app, &path("B"));
    let g = exact(&app, &ids["A"]).await;
    let shown = json!([{"to": ids["A"], "field": "date", "from": ids["B"]}]);
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &fill_body(&g, &[&ids["C"]], shown)).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![ids["C"].clone()]), "{}", r.json);
    assert_eq!(date_of(&app, &path("A")).as_deref(), Some(OLD), "the kept copy without a date takes the earliest one, from a copy that stays");
    assert_eq!(side_of(&app, &path("B")), b_before, "a date in a kept copy's details file is never touched");
    for d in ["A", "B"] {
        assert_eq!(std::fs::read(app.store.full(&path(d))).unwrap(), bytes, "{d}: the file itself is never written");
    }
}

/// Spec 3c (S1, E9): an Exact copies group fills the kept copy; one with a typed date keeps it.
#[tokio::test]
async fn p5_exact_group_fills_the_kept_copy_and_one_with_a_typed_date_keeps_it() {
    kept_copy_is_filled("fill-exact", "p.jpg", jpeg(&halves(60, 40))).await;
}

/// E18 (S5): the receiver is a HEIC file: the date is stored beside it, the file is not written.
#[tokio::test]
async fn p5_a_heic_receiver_takes_the_date() {
    kept_copy_is_filled("fill-exact-heic", "p.heic", b"not a picture Starbase can decode: an iPhone HEIC".to_vec()).await;
}

/// E18 (S5): a group of two identical videos keeps and bins as before, flag or no flag, and
/// writes no details file when nothing is missing.
#[tokio::test]
async fn exact_keep_of_two_videos_still_works() {
    for fill in [false, true] {
        let (app, ids) =
            three(if fill { "fill-exact-video" } else { "fill-exact-video-old" }, "clip.mp4", b"two identical video files".to_vec()).await;
        let g = exact(&app, &ids["A"]).await;
        assert_eq!(g["photos"].as_array().map(Vec::len), Some(3), "setup: the identical videos are one group: {g}");
        let mut gone = vec![ids["B"].clone(), ids["C"].clone()];
        gone.sort();
        let mut body: Value = serde_json::from_str(&fill_body(&g, &[&ids["B"], &ids["C"]], json!([]))).unwrap();
        if !fill {
            let b = body.as_object_mut().unwrap();
            b.remove("fill");
            b.remove("shown");
        }
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await;
        assert_eq!((r.status, binned(&r.json)), (200, gone), "fill {fill}: {}", r.json);
        let there = |d: &str| app.store.full(&format!("ada/{d}/clip.mp4")).is_file();
        assert!(there("A") && !there("B") && !there("C"), "fill {fill}");
        assert_eq!(side_of(&app, "ada/A/clip.mp4"), None, "fill {fill}: nothing was missing, nothing is written");
    }
}
