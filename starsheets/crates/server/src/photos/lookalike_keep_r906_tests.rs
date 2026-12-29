//! Review r906 (card 319 v3 S5b round 2), through the real HTTP route: the page's default and
//! its `arriving` list say exactly what a v3 Keep then moves (the place too, also into a folder
//! shared with others: James 2026-12-12; M2: a moment photo moves nothing and receives nothing;
//! L2: a stack receives on its own receiver file).

use super::http::send;
use super::lookalike_keep_moves_tests::{EXIF, KEEP, TIFF, binned, body, four, ids_of, prop, set_side};
use super::lookalike_v3_tests::{app_with, group, meta, only_pairs, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};
use std::collections::BTreeSet;

type Moved = BTreeSet<(String, &'static str)>;

const DATE: &str = "2024-05-01T10:00:00";

/// Date, place and camera in the file's sidecar now.
fn details_now(app: &Shared, path: &str) -> [bool; 3] {
    [
        prop(app, path, EXIF, "DateTimeOriginal").is_some(),
        prop(app, path, EXIF, "GPSLatitude").is_some(),
        prop(app, path, TIFF, "Make").is_some() || prop(app, path, TIFF, "Model").is_some(),
    ]
}

fn give_date(app: &Shared, path: &str, date: &str) {
    set_side(app, path, &[(EXIF, "exif", "DateTimeOriginal", date)]);
    meta(app, path, Some(date), None, None);
}

/// The differential check: Keeps `name`'s group with the page's default ticks (every file of a
/// column whose `v3.default` is "bin", nothing chosen) and asserts that the details Keep wrote
/// (a date, place or camera newly in a kept file's sidecar) are exactly what the answer listed
/// in `arriving`, on that column's receiver. Returns the photos by name and Keep's reply.
async fn keep_matches_arriving(app: &Shared, user: &str, name: &str) -> (HashMap<String, Value>, u16, Value) {
    let (g, p) = group(app, user, name).await;
    let paths: HashMap<String, String> = ids_of(app).into_iter().map(|(p, i)| (i, p)).collect();
    let (mut bin, mut want, mut before) = (Vec::new(), Moved::new(), HashMap::new());
    for ph in g["photos"].as_array().into_iter().flatten() {
        let files: Vec<String> =
            ph["version"]["files"].as_array().into_iter().flatten().filter_map(|f| f["id"].as_str().map(str::to_string)).collect();
        for f in &files {
            before.insert(f.clone(), details_now(app, &paths[f]));
        }
        if ph["v3"]["default"] == "bin" {
            bin.extend(files.iter().cloned());
        }
        let to = ph["v3"]["receiver"].as_str().or(ph["id"].as_str()).unwrap_or_default().to_string();
        for a in ph["v3"]["arriving"].as_array().into_iter().flatten() {
            let f = match a["field"].as_str() {
                Some("date") => "date",
                Some("place") => "place",
                Some("camera") => "camera",
                x => panic!("unknown field {x:?}"),
            };
            want.insert((to.clone(), f));
        }
    }
    let ticks: Vec<&str> = bin.iter().map(String::as_str).collect();
    let r = send(app, "POST", KEEP, Some(user), &[], &body(&g, &ticks, &[])).await;
    let mut got = Moved::new();
    for (id, was) in &before {
        if !app.store.full(&paths[id]).is_file() {
            continue;
        }
        let now = details_now(app, &paths[id]);
        for (i, f) in ["date", "place", "camera"].into_iter().enumerate() {
            if now[i] && !was[i] {
                got.insert((id.clone(), f));
            }
        }
    }
    assert_eq!(got, want, "Keep moved exactly what the page listed arriving (keep {}: {}); group {g}", r.status, r.json);
    (p, r.status, r.json)
}

/// James 2026-12-12 ("Copy the location."): ada's T folder is shared with ben; b, a lesser copy
/// of a, has a place (and a date) a lacks. b is binned by default like any lesser copy, its date
/// and place are listed arriving on a, and Keep moves exactly that (and d's camera onto c), the
/// place into the shared folder too.
#[tokio::test]
async fn location_moves_into_a_shared_folder() {
    let (app, _th, ids) = four("lk-r906-m1", &["ada", "ben"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    set_side(
        &app,
        "ada/T/b.jpg",
        &[(EXIF, "exif", "DateTimeOriginal", DATE), (EXIF, "exif", "GPSLatitude", "51,30.0N"), (EXIF, "exif", "GPSLongitude", "0,7.0W")],
    );
    meta(&app, "ada/T/b.jpg", Some(DATE), Some((51.5, -0.1167)), None);
    set_side(&app, "ada/T/d.jpg", &[(TIFF, "tiff", "Make", "Canon")]);
    meta(&app, "ada/T/d.jpg", None, None, Some("Canon"));
    let folder = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ada/T").unwrap().0;
    let view = crate::sharing::Share { people: vec![("ben".into(), crate::sharing::Role::View)], ..Default::default() };
    crate::sharing::set(&app.store, crate::sharing::Item::Folder(&folder), &view).unwrap();
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    assert_eq!((p["b.jpg"]["v3"]["default"].clone(), p["b.jpg"]["v3"]["default_reason"].clone()), (json!("bin"), json!("moves:date+place")), "{p:?}");
    let b = p["b.jpg"]["id"].clone();
    assert_eq!(p["a.jpg"]["v3"]["arriving"], json!([{"field": "date", "from": b}, {"field": "place", "from": b}]), "{p:?}");
    let mut want = vec![id("b.jpg"), id("d.jpg")];
    want.sort();
    assert_eq!((status, binned(&r)), (200, want), "{r}");
    assert_eq!(details_now(&app, "ada/T/a.jpg"), [true, true, false], "a in the shared folder gets b's date and place");
}

/// For a failed assertion: every pair in the index, and whether a scan or a read was still going on.
fn pairs_now(app: &Shared, th: &std::collections::HashMap<String, String>) -> String {
    let svc = service(&app.store).unwrap();
    let name = |k: String| th.iter().find(|(_, t)| **t == k).map_or(k.clone(), |(p, _)| p.clone());
    let rows: Vec<String> = svc.with_db(|ix| {
        let mut s = ix.conn().prepare("SELECT a, b, COALESCE(verdict, -1), COALESCE(reason, '') FROM lookalike_pair").unwrap();
        let row = |r: &rusqlite::Row| Ok(format!("{} + {}: {} {}", name(r.get(0)?), name(r.get(1)?), r.get::<_, i64>(2)?, r.get::<_, String>(3)?));
        s.query_map([], row).unwrap().map(Result::unwrap).collect()
    });
    format!("scanning {}, waiting and being read {:?}, pairs {rows:#?}", svc.scan_busy(), svc.queued())
}

/// M2 (rule 8): a moment photo moves nothing. (1) m1 ticked (chosen, with its moment pair) is
/// binned and its date goes nowhere. (2) and (3): see below (round 3 L5 and M4).
#[tokio::test]
async fn r906_m2_a_moment_photo_moves_nothing_and_receives_nothing() {
    let f = [
        ("ada/M/m1.jpg", (88, 66)),
        ("ada/M/a1.jpg", (80, 60)),
        ("ada/M/b1.jpg", (72, 54)),
        ("ada/N/a2.jpg", (120, 90)),
        ("ada/N/m2.jpg", (112, 84)),
        ("ada/N/b2.jpg", (104, 78)),
        ("ada/P/m3.jpg", (100, 75)),
        ("ada/P/a3.jpg", (96, 72)),
        ("ada/P/b3.jpg", (92, 69)),
        ("ada/P/c3.jpg", (84, 63)),
    ];
    let (app, th) = app_with("lk-r906-m2", &["ada"], &f).await;
    super::hold_index_lag(&app.store.root);
    only_pairs(
        &app,
        &th,
        &[
            ("ada/M/m1.jpg", "ada/M/a1.jpg", "moment"),
            ("ada/M/m1.jpg", "ada/M/b1.jpg", "moment"),
            ("ada/M/a1.jpg", "ada/M/b1.jpg", "saved"),
            ("ada/N/a2.jpg", "ada/N/m2.jpg", "moment"),
            ("ada/N/a2.jpg", "ada/N/b2.jpg", "saved"),
            ("ada/P/m3.jpg", "ada/P/a3.jpg", "moment"),
            ("ada/P/m3.jpg", "ada/P/b3.jpg", "colours"),
            ("ada/P/m3.jpg", "ada/P/c3.jpg", "colours"),
            ("ada/P/b3.jpg", "ada/P/c3.jpg", "saved"),
        ],
    )
    .await;
    let ids = ids_of(&app);
    give_date(&app, "ada/M/m1.jpg", DATE);
    give_date(&app, "ada/N/b2.jpg", DATE);
    let (g, p) = group(&app, "ada", "m1.jpg").await;
    assert_eq!(p["m1.jpg"]["v3"]["default"], json!("moment"), "{g}");
    let m1 = ids["ada/M/m1.jpg"].as_str();
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[m1], &[m1])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![m1.to_string()]), "{}", r.json);
    assert!(!details_now(&app, "ada/M/a1.jpg")[0], "the moment photo's date never moves to a1");
    assert!(!details_now(&app, "ada/M/b1.jpg")[0], "nor to b1");
    // (2) Round 3 L5 (lead 2026-12-12): only the moment photo m2 moves nothing. a2 also has a
    // moment link, but b2 is a re-save of it (the same picture): b2 ticked gives its date to a2
    // (the page marks a2 `moment: false`, m2 `moment: true`); m2's camera never moves.
    set_side(&app, "ada/N/m2.jpg", &[(TIFF, "tiff", "Make", "Canon")]);
    meta(&app, "ada/N/m2.jpg", None, None, Some("Canon"));
    let (g, p) = group(&app, "ada", "b2.jpg").await;
    assert!(p.contains_key("a2.jpg") && p.contains_key("m2.jpg"), "one group: {g}");
    assert_eq!((p["a2.jpg"]["v3"]["moment"].clone(), p["m2.jpg"]["v3"]["moment"].clone()), (json!(false), json!(true)), "{g}");
    let b2 = ids["ada/N/b2.jpg"].as_str();
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[b2], &[b2])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![b2.to_string()]), "{}", r.json);
    assert_eq!(details_now(&app, "ada/N/a2.jpg"), [true, false, false], "a2 gets b2's date, never m2's camera");
    assert_eq!(details_now(&app, "ada/N/m2.jpg"), [false, false, true], "the moment photo m2 receives nothing");
    // (3) Round 3 M4, a group with a moment photo under the page's default ticks: a3 is taken a
    // moment apart from m3 (the group's best, which b3 and c3 are colour changes of); b3 and c3
    // are re-saves (c3 the lesser, with a date b3 lacks). c3 is binned by default, its date
    // arrives on b3, Keep moves exactly that; the moment photo a3's camera never moves.
    give_date(&app, "ada/P/c3.jpg", DATE);
    set_side(&app, "ada/P/a3.jpg", &[(TIFF, "tiff", "Make", "Canon")]);
    meta(&app, "ada/P/a3.jpg", None, None, Some("Canon"));
    // The index was written directly (not through a request): the cached answer (card 312 P2)
    // must not be served from before it.
    super::lookalike_cache::changed(&app.store.root);
    let (p, status, r) = keep_matches_arriving(&app, "ada", "c3.jpg").await;
    assert!(p.contains_key("m3.jpg") && p.contains_key("a3.jpg"), "one group: {p:?} {}", pairs_now(&app, &th));
    assert_eq!(p["a3.jpg"]["v3"]["moment"], json!(true), "{p:?} {}", pairs_now(&app, &th));
    let c3 = ids["ada/P/c3.jpg"].clone();
    assert_eq!(p["b3.jpg"]["v3"]["arriving"], json!([{"field": "date", "from": c3}]), "{p:?} {}", pairs_now(&app, &th));
    assert_eq!((status, binned(&r)), (200, vec![c3]), "{r} {}", pairs_now(&app, &th));
    assert_eq!(details_now(&app, "ada/P/b3.jpg"), [true, false, false], "b3 gets c3's date, never a3's camera");
    assert_eq!(details_now(&app, "ada/P/m3.jpg"), [false, false, false], "m3 gets nothing from a3");
}

/// Round 3 M3: a's folder is on read-only storage, so a can't receive (Keep could not write its
/// sidecar). The page names no receiver for a, and b's date (b is a's re-save) arrives on the
/// next eligible kept copy, c (the other version's best), in the same order Keep uses; Keep
/// moves exactly that, and nothing is written next to a.
#[tokio::test]
async fn r906_m3_a_read_only_receiver_passes_to_the_next_kept_copy() {
    let ro = "ada/RO906";
    let (a, b, c, d) = (format!("{ro}/a.jpg"), "ada/T/b.jpg".to_string(), "ada/T/c.jpg".to_string(), "ada/T/d.jpg".to_string());
    let f = [(a.as_str(), (80, 60)), (b.as_str(), (72, 54)), (c.as_str(), (64, 48)), (d.as_str(), (56, 42))];
    let (app, th) = app_with("lk-r906-m3", &["ada"], &f).await;
    super::hold_index_lag(&app.store.root);
    pairs(
        &app,
        &th,
        &[
            (a.as_str(), b.as_str(), "saved"),
            (a.as_str(), c.as_str(), "colours"),
            (a.as_str(), d.as_str(), "colours"),
            (b.as_str(), c.as_str(), "colours"),
            (b.as_str(), d.as_str(), "colours"),
            (c.as_str(), d.as_str(), "saved"),
        ],
    );
    let ids = ids_of(&app);
    give_date(&app, &b, DATE);
    super::edits::set_read_only(ro);
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    assert_eq!(p["a.jpg"]["v3"]["receiver"], Value::Null, "a can't receive: {p:?}");
    assert_eq!(p["c.jpg"]["v3"]["arriving"], json!([{"field": "date", "from": ids[&b]}]), "{p:?}");
    let mut want = vec![ids[&b].clone(), ids[&d].clone()];
    want.sort();
    assert_eq!((status, binned(&r)), (200, want), "{r}");
    assert_eq!(details_now(&app, &a), [false, false, false], "nothing written into the read-only folder");
    assert!(details_now(&app, &c)[0], "c got b's date");
}

/// Two re-saves of one picture, equal on checks 1-9 (same pixels, size, folder and save time).
/// Returns the app, the ids, and (best, lesser) as the page ranks them before any detail is given.
async fn tie_scene(name: &str) -> (Shared, std::collections::HashMap<String, String>, &'static str, &'static str) {
    let (w, h) = (80u32, 60u32);
    let mirror = image::RgbImage::from_fn(w, h, |x, _| if x < w / 2 { image::Rgb([0, 0, 255]) } else { image::Rgb([255, 0, 0]) });
    let f = [("ada/TI/a.jpg", super::tests::jpeg(&super::tests::halves(w, h))), ("ada/TI/b.jpg", super::tests::jpeg(&mirror))];
    let when = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let (app, th) = super::lookalike_v3_tests::app_with_bytes(name, &["ada"], &f, Some(when)).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[("ada/TI/a.jpg", "ada/TI/b.jpg", "saved")]);
    let ids = ids_of(&app).into_iter().collect();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    assert_eq!(g["photos"][0]["version"]["why"]["key"], json!("kept.no_difference"), "a real tie: {g}");
    let (best, lesser) = if g["photos"][0]["name"] == "a.jpg" { ("a.jpg", "b.jpg") } else { ("b.jpg", "a.jpg") };
    (app, ids, best, lesser)
}

/// Round 3 M4: a tie (a and b equal on every check: same pixels, size, folder and time). A detail
/// only the lesser holds arrives on the copy the page ranks first, and Keep moves exactly that.
/// Card 368 S13b (owner 19 Dec: a copy with no date never beats one with a date): both copies are
/// dated on the same day, so check 10 falls back to the save time and the tie stays; the moving
/// detail is the lesser's camera (a date alone on the lesser now makes it the best copy: see the
/// next test).
#[tokio::test]
async fn r906_m4_a_tie_keep_moves_what_the_page_lists() {
    let (app, ids, best, lesser) = tie_scene("lk-r906-tie").await;
    give_date(&app, &format!("ada/TI/{best}"), DATE);
    set_side(&app, &format!("ada/TI/{lesser}"), &[(EXIF, "exif", "DateTimeOriginal", DATE), (TIFF, "tiff", "Make", "Canon")]);
    meta(&app, &format!("ada/TI/{lesser}"), Some(DATE), None, Some("Canon"));
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    assert_eq!(p[best]["best"], json!(true), "the same-day dates leave the tie as it was: {p:?}");
    let from = ids[&format!("ada/TI/{lesser}")].clone();
    assert_eq!(p[best]["v3"]["arriving"], json!([{"field": "camera", "from": from}]), "{p:?}");
    assert_eq!((status, binned(&r)), (200, vec![from]), "{r}");
    assert_eq!(details_now(&app, &format!("ada/TI/{best}")), [true, false, true], "the lesser's camera on the best copy");
}

/// Card 368 S13b, the flipped M4 scene (owner 19 Dec: a copy with no date never beats one with a
/// date): in the same tie, only the page's lesser gets a date. That copy now wins check 10 and is
/// the best copy; the undated one is ticked for the Bin, nothing moves, Keep leaves the dated copy
/// byte for byte as it was and bins the other.
#[tokio::test]
async fn r906_m4_a_tie_where_only_one_copy_is_dated_keeps_the_dated_copy() {
    let (app, ids, first, dated) = tie_scene("lk-r906-tie-dated").await;
    let (dated_path, first_path) = (format!("ada/TI/{dated}"), format!("ada/TI/{first}"));
    give_date(&app, &dated_path, DATE);
    let side = format!("{dated_path}.xmp");
    let bytes_before = (std::fs::read(app.store.full(&dated_path)).unwrap(), std::fs::read(app.store.full(&side)).unwrap());
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    assert_eq!((p[dated]["best"].clone(), p[first]["best"].clone()), (json!(true), json!(false)), "the dated copy is best: {p:?}");
    assert_eq!(p[dated]["reason"], json!("Earliest date taken"), "{p:?}");
    assert_eq!((p[first]["v3"]["default"].clone(), p[dated]["v3"]["default"].clone()), (json!("bin"), json!("keep")), "{p:?}");
    assert_eq!(p[dated]["v3"]["arriving"], json!([]), "nothing moves: {p:?}");
    assert_eq!((status, binned(&r)), (200, vec![ids[&first_path].clone()]), "{r}");
    let bytes_after = (std::fs::read(app.store.full(&dated_path)).unwrap(), std::fs::read(app.store.full(&side)).unwrap());
    assert!(bytes_before == bytes_after, "the kept dated copy and its sidecar are unchanged");
    assert!(!app.store.full(&first_path).exists(), "the undated copy went to the Bin");
}

/// The receiver's folder is shared with ben AFTER the page was loaded. Sharing plays no part in
/// what moves (James 2026-12-12: "Copy the location."), so Keep goes ahead: b's place and camera
/// arrive on a in the now shared folder.
#[tokio::test]
async fn sharing_the_receivers_folder_after_the_page_still_keeps_and_moves_the_place() {
    let (app, _th, ids) = four("lk-r906-share", &["ada", "ben"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    set_side(
        &app,
        "ada/T/b.jpg",
        &[(TIFF, "tiff", "Make", "Canon"), (EXIF, "exif", "GPSLatitude", "51,30.0N"), (EXIF, "exif", "GPSLongitude", "0,7.0W")],
    );
    meta(&app, "ada/T/b.jpg", None, Some((51.5, -0.1167)), Some("Canon"));
    let (g, p) = group(&app, "ada", "a.jpg").await;
    assert!(p["a.jpg"]["v3"].get("place_private").is_none(), "the answer has no sharing flag: {g}");
    let ticks: Vec<String> = p
        .values()
        .filter(|ph| ph["v3"]["default"] == "bin")
        .flat_map(|ph| ph["version"]["files"].as_array().cloned().unwrap_or_default())
        .filter_map(|f| f["id"].as_str().map(str::to_string))
        .collect();
    assert!(!ticks.is_empty(), "{g}");
    let folder = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ada/T").unwrap().0;
    let view = crate::sharing::Share { people: vec![("ben".into(), crate::sharing::Role::View)], ..Default::default() };
    crate::sharing::set(&app.store, crate::sharing::Item::Folder(&folder), &view).unwrap();
    let t: Vec<&str> = ticks.iter().map(String::as_str).collect();
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &t, &[])).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(binned(&r.json).contains(&ids["ada/T/b.jpg"]), "{}", r.json);
    assert_eq!(details_now(&app, "ada/T/a.jpg"), [false, true, true], "b's place and camera on a");
}

/// L2: a is a stack of two identical files; its second file has a date, its receiver (the first)
/// has none. b's date arrives on the receiver, and Keep writes exactly that.
#[tokio::test]
async fn r906_l2_a_stack_receives_on_its_own_receiver_file() {
    let f = [("ada/S/a.jpg", (80, 60)), ("ada/U/a.jpg", (80, 60)), ("ada/S/b.jpg", (72, 54))];
    let (app, th) = app_with("lk-r906-l2", &["ada"], &f).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[("ada/S/a.jpg", "ada/S/b.jpg", "saved"), ("ada/U/a.jpg", "ada/S/b.jpg", "saved")]);
    let ids = ids_of(&app);
    let paths: HashMap<String, String> = ids.iter().map(|(p, i)| (i.clone(), p.clone())).collect();
    let (g, p) = group(&app, "ada", "a.jpg").await;
    let files: Vec<String> =
        p["a.jpg"]["version"]["files"].as_array().into_iter().flatten().filter_map(|f| f["id"].as_str().map(str::to_string)).collect();
    assert_eq!(files.len(), 2, "the two identical files are one stack: {g}");
    give_date(&app, &paths[&files[1]], "2020-01-01T00:00:00");
    give_date(&app, "ada/S/b.jpg", DATE);
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    assert_eq!(p["a.jpg"]["v3"]["arriving"], json!([{"field": "date", "from": ids["ada/S/b.jpg"]}]), "{p:?}");
    assert_eq!((status, binned(&r)), (200, vec![ids["ada/S/b.jpg"].clone()]), "{r}");
    assert_eq!(prop(&app, &paths[&files[0]], EXIF, "DateTimeOriginal").as_deref(), Some(DATE));
    assert_eq!(prop(&app, &paths[&files[1]], EXIF, "DateTimeOriginal").as_deref(), Some("2020-01-01T00:00:00"), "the other row keeps its own");
}

/// The differential check over a plain two-version group: b's camera arrives on a, d's date on c
/// (each version's best), and Keep moves exactly those.
#[tokio::test]
async fn keep_moves_exactly_what_the_page_lists_arriving_two_versions() {
    let (app, _th, ids) = four("lk-r906-diff", &["ada"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    set_side(&app, "ada/T/b.jpg", &[(TIFF, "tiff", "Make", "Canon")]);
    meta(&app, "ada/T/b.jpg", None, None, Some("Canon"));
    give_date(&app, "ada/T/d.jpg", DATE);
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    assert_eq!(p["a.jpg"]["v3"]["arriving"], json!([{"field": "camera", "from": ids["ada/T/b.jpg"]}]), "{p:?}");
    assert_eq!(p["c.jpg"]["v3"]["arriving"], json!([{"field": "date", "from": ids["ada/T/d.jpg"]}]), "{p:?}");
    assert_eq!(status, 200, "{r}");
}

// ---- Card 368 SH (critic M2): the page's `has` is the receiver file's own, never the stack's.

/// A three-file stack `a` (one folder each) and its lesser re-save `b`; gives the app, the ids by
/// path, the paths by id and the stack's file ids in the page's order.
async fn stack3(tag: &str) -> (Shared, HashMap<String, String>, HashMap<String, String>, Vec<String>) {
    let (x, y, z, b) = (format!("ada/{tag}x/a.jpg"), format!("ada/{tag}y/a.jpg"), format!("ada/{tag}z/a.jpg"), format!("ada/{tag}t/b.jpg"));
    let f = [(x.as_str(), (80, 60)), (y.as_str(), (80, 60)), (z.as_str(), (80, 60)), (b.as_str(), (72, 54))];
    let (app, th) = app_with(&format!("lk-368sh-{tag}"), &["ada"], &f).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(x.as_str(), b.as_str(), "saved"), (y.as_str(), b.as_str(), "saved"), (z.as_str(), b.as_str(), "saved")]);
    let ids = ids_of(&app);
    let paths: HashMap<String, String> = ids.iter().map(|(p, i)| (i.clone(), p.clone())).collect();
    let (g, p) = group(&app, "ada", "a.jpg").await;
    let files: Vec<String> =
        p["a.jpg"]["version"]["files"].as_array().into_iter().flatten().filter_map(|f| f["id"].as_str().map(str::to_string)).collect();
    assert_eq!(files.len(), 3, "the three identical files are one stack: {g}");
    (app, ids, paths, files)
}

/// The page's `has` of every column that names a receiver is what that file's own details file
/// records on disk now (what Keep reads before it writes).
fn has_is_the_receivers_own(app: &Shared, paths: &HashMap<String, String>, p: &HashMap<String, Value>) {
    let mut seen = 0;
    for (name, ph) in p {
        let Some(r) = ph["v3"]["receiver"].as_str() else { continue };
        let d = details_now(app, &paths[r]);
        assert_eq!(ph["v3"]["has"], json!({"date": d[0], "place": d[1], "camera": d[2]}), "{name}: has = its receiver's own; {ph}");
        seen += 1;
    }
    assert_eq!(seen, 2, "both columns name a receiver: {p:?}");
}

/// Only the stack's SECOND file has a date; its receiver (the first) has none. The page says the
/// receiver has no date (`has`), that the stack gives one (`gives`), and that b's date arrives;
/// Keep then writes exactly that onto the receiver. (Red on main: `has.date` was true.)
#[tokio::test]
async fn a_stack_whose_second_file_has_the_date_says_the_receiver_has_none() {
    let (app, ids, paths, files) = stack3("m2a").await;
    let b = &ids["ada/m2at/b.jpg"];
    give_date(&app, &paths[&files[1]], "2020-01-01T00:00:00");
    give_date(&app, &paths[b], DATE);
    // Before Keep: the page against the disk as it is now.
    has_is_the_receivers_own(&app, &paths, &group(&app, "ada", "a.jpg").await.1);
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    let v = &p["a.jpg"]["v3"];
    assert_eq!(v["receiver"], json!(files[0]), "{v}");
    assert_eq!(v["has"], json!({"date": false, "place": false, "camera": false}), "the receiver's own, not the stack's: {v}");
    assert_eq!(v["gives"], json!({"date": true, "place": false, "camera": false}), "what any file of the stack has: {v}");
    assert_eq!(v["arriving"], json!([{"field": "date", "from": b}]), "{v}");
    assert_eq!((status, binned(&r)), (200, vec![b.clone()]), "{r}");
    assert_eq!(prop(&app, &paths[&files[0]], EXIF, "DateTimeOriginal").as_deref(), Some(DATE), "Keep wrote what the page showed");
    assert_eq!(prop(&app, &paths[&files[1]], EXIF, "DateTimeOriginal").as_deref(), Some("2020-01-01T00:00:00"));
    assert_eq!(details_now(&app, &paths[&files[2]]), [false, false, false], "the third file is not written");
}

/// The other way round: only the receiver (the first file) has the date. The page says it has
/// one, nothing arrives, and Keep leaves its date as it was.
#[tokio::test]
async fn a_stack_whose_receiver_has_the_date_says_so_and_nothing_arrives() {
    let (app, ids, paths, files) = stack3("m2b").await;
    let b = &ids["ada/m2bt/b.jpg"];
    give_date(&app, &paths[&files[0]], "2020-01-01T00:00:00");
    give_date(&app, &paths[b], DATE);
    // Before Keep: the page against the disk as it is now.
    has_is_the_receivers_own(&app, &paths, &group(&app, "ada", "a.jpg").await.1);
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    let v = &p["a.jpg"]["v3"];
    assert_eq!(v["receiver"], json!(files[0]), "{v}");
    assert_eq!(v["has"], json!({"date": true, "place": false, "camera": false}), "{v}");
    assert_eq!(v["arriving"], json!([]), "{v}");
    assert_eq!((status, binned(&r)), (200, vec![b.clone()]), "{r}");
    assert_eq!(prop(&app, &paths[&files[0]], EXIF, "DateTimeOriginal").as_deref(), Some("2020-01-01T00:00:00"), "never replaced");
    assert_eq!(details_now(&app, &paths[&files[1]]), [false, false, false]);
}

/// The receiver is not the stack's first file: the first file's folder is read-only and holds
/// the stack's only date. `has` follows the receiver the page names (the second file, no date),
/// b's date arrives there, and Keep writes it there and nowhere else.
#[tokio::test]
async fn a_stack_whose_first_file_is_read_only_has_what_its_next_file_has() {
    let (app, ids, paths, files) = stack3("m2c").await;
    let b = &ids["ada/m2ct/b.jpg"];
    give_date(&app, &paths[&files[0]], "2020-01-01T00:00:00");
    give_date(&app, &paths[b], DATE);
    super::edits::set_read_only(super::index::split(&paths[&files[0]]).0);
    // Before Keep: the page against the disk as it is now.
    has_is_the_receivers_own(&app, &paths, &group(&app, "ada", "a.jpg").await.1);
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    let v = &p["a.jpg"]["v3"];
    assert_eq!(v["receiver"], json!(files[1]), "the first file can't be written: {v}");
    assert_eq!(v["has"], json!({"date": false, "place": false, "camera": false}), "the receiver's own: {v}");
    assert_eq!(v["gives"], json!({"date": true, "place": false, "camera": false}), "{v}");
    assert_eq!(v["arriving"], json!([{"field": "date", "from": b}]), "{v}");
    assert_eq!((status, binned(&r)), (200, vec![b.clone()]), "{r}");
    assert_eq!(prop(&app, &paths[&files[1]], EXIF, "DateTimeOriginal").as_deref(), Some(DATE));
    assert_eq!(prop(&app, &paths[&files[0]], EXIF, "DateTimeOriginal").as_deref(), Some("2020-01-01T00:00:00"), "the read-only file is untouched");
}
