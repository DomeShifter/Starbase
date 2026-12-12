//! Review r906 (card 319 v3 S5b round 2), through the real HTTP route: the page's default and
//! its `arriving` list say exactly what a v3 Keep then moves (M1: a place never goes into a
//! folder shared with others, so the copy holding it is kept by default; M2: a moment photo
//! moves nothing and receives nothing; L2: a stack receives on its own receiver file).

use super::http::send;
use super::lookalike_keep_moves_tests::{EXIF, KEEP, TIFF, binned, body, four, ids_of, prop, set_side};
use super::lookalike_v3_tests::{app_with, group, meta, pairs};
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

/// M1 (lead decision 2026-12-12): ada's T folder is shared with ben; b, a lesser copy of a,
/// has a place (and a date) a lacks. The place can't move to a shared folder, so b is Keep by
/// default ("place_private"), nothing arrives from it, and Keep bins and moves exactly what the
/// page listed (d's camera onto c), b untouched.
#[tokio::test]
async fn r906_m1_a_place_stays_out_of_a_shared_folder_by_default_and_keep_agrees() {
    let (app, _th, ids) = four("lk-r906-m1", &["ada", "ben"], "ada/T").await;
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
    assert_eq!((p["b.jpg"]["v3"]["default"].clone(), p["b.jpg"]["v3"]["default_reason"].clone()), (json!("keep"), json!("place_private")), "{p:?}");
    assert_eq!(p["a.jpg"]["v3"]["arriving"], json!([]), "nothing arrives on a from b: {p:?}");
    assert_eq!((status, binned(&r)), (200, vec![id("d.jpg")]), "{r}");
    assert!(app.store.full("ada/T/b.jpg").is_file(), "b stays");
    assert_eq!(details_now(&app, "ada/T/a.jpg"), [false, false, false], "a gets neither b's place nor its date");
}

/// M2 (rule 8): a moment photo moves nothing. (1) m1 ticked (chosen, with its moment pair) is
/// binned and its date goes nowhere. (2) a2 (ranked first) is taken a moment apart from m2, so
/// both are moment photos; b2, a re-save of a2, ticked: every kept copy of mine is a moment
/// photo, never a target, so b2's date stays with b2 (in the Bin).
#[tokio::test]
async fn r906_m2_a_moment_photo_moves_nothing_and_receives_nothing() {
    let f = [
        ("ada/M/m1.jpg", (88, 66)),
        ("ada/M/a1.jpg", (80, 60)),
        ("ada/M/b1.jpg", (72, 54)),
        ("ada/N/a2.jpg", (120, 90)),
        ("ada/N/m2.jpg", (112, 84)),
        ("ada/N/b2.jpg", (104, 78)),
    ];
    let (app, th) = app_with("lk-r906-m2", &["ada"], &f).await;
    pairs(
        &app,
        &th,
        &[
            ("ada/M/m1.jpg", "ada/M/a1.jpg", "moment"),
            ("ada/M/m1.jpg", "ada/M/b1.jpg", "moment"),
            ("ada/M/a1.jpg", "ada/M/b1.jpg", "saved"),
            ("ada/N/a2.jpg", "ada/N/m2.jpg", "moment"),
            ("ada/N/a2.jpg", "ada/N/b2.jpg", "saved"),
        ],
    );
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
    let (g, p) = group(&app, "ada", "b2.jpg").await;
    assert!(p.contains_key("a2.jpg") && p.contains_key("m2.jpg"), "one group: {g}");
    let b2 = ids["ada/N/b2.jpg"].as_str();
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[b2], &[b2])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![b2.to_string()]), "{}", r.json);
    assert_eq!(details_now(&app, "ada/N/m2.jpg"), [false, false, false], "the moment photo m2 receives nothing");
    assert_eq!(details_now(&app, "ada/N/a2.jpg"), [false, false, false], "a2 (taken a moment apart from m2) receives nothing");
}

/// L2: a is a stack of two identical files; its second file has a date, its receiver (the first)
/// has none. b's date arrives on the receiver, and Keep writes exactly that.
#[tokio::test]
async fn r906_l2_a_stack_receives_on_its_own_receiver_file() {
    let f = [("ada/S/a.jpg", (80, 60)), ("ada/U/a.jpg", (80, 60)), ("ada/S/b.jpg", (72, 54))];
    let (app, th) = app_with("lk-r906-l2", &["ada"], &f).await;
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
    set_side(&app, "ada/T/b.jpg", &[(TIFF, "tiff", "Make", "Canon")]);
    meta(&app, "ada/T/b.jpg", None, None, Some("Canon"));
    give_date(&app, "ada/T/d.jpg", DATE);
    let (p, status, r) = keep_matches_arriving(&app, "ada", "a.jpg").await;
    assert_eq!(p["a.jpg"]["v3"]["arriving"], json!([{"field": "camera", "from": ids["ada/T/b.jpg"]}]), "{p:?}");
    assert_eq!(p["c.jpg"]["v3"]["arriving"], json!([{"field": "date", "from": ids["ada/T/d.jpg"]}]), "{p:?}");
    assert_eq!(status, 200, "{r}");
}
