//! Card 319 S5c (rule 10): Look-alikes "Keep all N files" through the real HTTP route. It bins
//! nothing, hides the group while every file id in it is marked (a new copy shows it again),
//! `on: false` undoes it, "Not duplicates" marks and another person's marks are untouched, the
//! per-person row cap counts, and the scan's sweep (never a page load) drops marks of keys no picture
//! has any more.

use super::dups_keep::{KeptBy, MAX_KEPT_ROWS, TOO_MANY, kept_by};
use super::http::{get, send};
use super::lookalike_route::dismissed;
use super::lookalike_route_tests::{group_with, indexed, saved_pair};
use super::*;
use crate::{Shared, auth};
use serde_json::json;

const KEEPALL: &str = "/api/photos/lookalikes/keepall";

async fn groups(app: &Shared, user: &str, folder: &str) -> serde_json::Value {
    for _ in 0..20 {
        if service(&app.store).is_some_and(|s| s.backfill_marks(1000) == 0) {
            break;
        }
    }
    let g = super::lookalike_v3_tests::checked_lookalikes(app, user, &format!("/api/photos/lookalikes?folder={folder}")).await;
    assert_eq!(g.status, 200, "{}", g.json);
    g.json
}

fn names(v: &serde_json::Value) -> Vec<Vec<String>> {
    v["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| g["photos"].as_array().into_iter().flatten().filter_map(|p| p["name"].as_str().map(str::to_string)).collect())
        .collect()
}

fn has(v: &serde_json::Value, name: &str) -> bool {
    names(v).iter().any(|g| g.iter().any(|n| n == name))
}

fn marks(app: &Shared, user: &str) -> usize {
    service(&app.store).unwrap().with_db(|ix| kept_by(ix, user, KeptBy::Lookalike).unwrap()).values().map(|s| s.len()).sum()
}

#[tokio::test]
async fn keep_all_hides_until_a_new_copy_and_undo_shows_again() {
    let root = tmp("lookalikes-keepall");
    super::watcher_for(&root);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for u in ["kan", "kbo"] {
        auth::add(&s, u, u, &format!("{u}password")).unwrap();
    }
    let a = jpeg(&halves(80, 60));
    for (p, b) in [
        ("kan/Ls/a.jpg", a.clone()),
        ("kan/Ls/b.jpg", jpeg(&halves(60, 40))),
        ("kan/Ls/e.jpg", jpeg(&halves(50, 70))),
        ("kan/Ls/f.jpg", jpeg(&halves(30, 50))),
        ("kbo/Ls/a.jpg", a.clone()),
        ("kbo/Ls/b.jpg", jpeg(&halves(60, 40))),
    ] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for (u, f) in [("kan", "kan/Ls"), ("kbo", "kbo/Ls")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(u), &[], "").await.status, 200);
    }
    let t = indexed(&app, "kan", "kan/Ls", 4).await;
    let tb = indexed(&app, "kbo", "kbo/Ls", 2).await;
    saved_pair(&app, &t["a.jpg"], &t["b.jpg"]);
    saved_pair(&app, &t["e.jpg"], &t["f.jpg"]);
    saved_pair(&app, &tb["a.jpg"], &tb["b.jpg"]);

    // A "Not duplicates" mark on Ann's other group, which Keep all must never touch.
    let other = group_with(&app, "kan", "kan/Ls", "e.jpg").await;
    let body = json!({"pairs": other["pairs"]}).to_string();
    assert_eq!(send(&app, "POST", "/api/photos/lookalikes/dismiss", Some("kan"), &[], &body).await.status, 200);
    let not_dups = service(&app.store).unwrap().with_db(|ix| dismissed(ix, "kan").unwrap());
    assert!(!not_dups.is_empty());

    // Keep all: 200, nothing binned, the group gone from the list; Bob's same-key group stays.
    let g0 = group_with(&app, "kan", "kan/Ls", "a.jpg").await;
    let files = g0["files_n"].as_u64().unwrap() as usize;
    let k = send(&app, "POST", KEEPALL, Some("kan"), &[], &json!({"key": g0["key"], "stamp": g0["stamp"]}).to_string()).await;
    assert_eq!(k.status, 200, "Keep all refused: {}", k.json);
    assert_eq!(k.json["binned"], 0, "{}", k.json);
    assert_eq!(marks(&app, "kan"), files, "one mark per file id");
    assert_eq!(marks(&app, "kbo"), 0, "another person's marks are untouched");
    assert!(app.store.full("kan/Ls/a.jpg").exists() && app.store.full("kan/Ls/b.jpg").exists(), "Keep all binned a file");
    let v = groups(&app, "kan", "kan/Ls").await;
    assert!(!has(&v, "a.jpg"), "the kept group still shows: {v}");
    assert!(has(&groups(&app, "kbo", "kbo/Ls").await, "a.jpg"), "Ann's Keep all hid Bob's group");
    assert_eq!(service(&app.store).unwrap().with_db(|ix| dismissed(ix, "kan").unwrap()).len(), not_dups.len() + files);

    // Bob cannot use Ann's stamp; a made-up stamp writes nothing.
    let k = send(&app, "POST", KEEPALL, Some("kbo"), &[], &json!({"key": g0["key"], "stamp": g0["stamp"]}).to_string()).await;
    assert_eq!((k.status, k.json["reload"].clone()), (409, json!(true)), "{}", k.json);
    let k = send(&app, "POST", KEEPALL, Some("kan"), &[], &json!({"key": g0["key"], "stamp": "0000000000000000"}).to_string()).await;
    assert_eq!(k.status, 409, "{}", k.json);
    assert_eq!(marks(&app, "kbo"), 0);

    // Undo (`on: false`) shows it again; the Not duplicates marks stay.
    let k = send(&app, "POST", KEEPALL, Some("kan"), &[], &json!({"key": g0["key"], "on": false}).to_string()).await;
    assert_eq!(k.status, 200, "{}", k.json);
    assert_eq!(marks(&app, "kan"), 0);
    assert!(has(&groups(&app, "kan", "kan/Ls").await, "a.jpg"), "Undo did not show the group again");
    assert_eq!(service(&app.store).unwrap().with_db(|ix| dismissed(ix, "kan").unwrap()), not_dups, "Undo touched Not duplicates");

    // Keep all again, then a new copy (a new file id) arrives: the group shows again.
    let g0 = group_with(&app, "kan", "kan/Ls", "a.jpg").await;
    let k = send(&app, "POST", KEEPALL, Some("kan"), &[], &json!({"key": g0["key"], "stamp": g0["stamp"]}).to_string()).await;
    assert_eq!(k.status, 200, "{}", k.json);
    assert!(!has(&groups(&app, "kan", "kan/Ls").await, "a.jpg"));
    std::fs::write(app.store.full("kan/Ls/a2.jpg"), &a).unwrap();
    indexed(&app, "kan", "kan/Ls", 5).await;
    let v = groups(&app, "kan", "kan/Ls").await;
    assert!(has(&v, "a.jpg"), "a group with a NEW file stayed hidden: {v}");

    // Card 332 S4 (spec-332-v2 §7, Slices row S4): the scan no longer sweeps marks; a mark of a
    // key no picture has stays (a restore brings the pictures back) and hides nothing.
    let live = marks(&app, "kan");
    service(&app.store)
        .unwrap()
        .with_db(|ix| super::dups_keep::write_kept(ix, "kan", KeptBy::Lookalike, "feedfacefeedface", &["gone".into()], true).unwrap());
    assert_eq!(marks(&app, "kan"), live + 1);
    super::lookalike_cache::changed(&app.store.root);
    groups(&app, "kan", "kan/Ls").await;
    assert_eq!(marks(&app, "kan"), live + 1, "a page load deleted a mark (only the scan's sweep may)");
    let svc = service(&app.store).unwrap();
    super::testkit::settle(&svc);
    svc.full_scan();
    assert_eq!(marks(&app, "kan"), live + 1, "a full scan deleted a Keep all mark");
    service(&app.store).unwrap().with_db(|ix| super::dups_keep::write_kept(ix, "kan", KeptBy::Lookalike, "feedfacefeedface", &[], false).unwrap());

    // MAX_KEPT_ROWS counts Exact and Look-alikes rows together: past it, 409 and nothing written.
    let g0 = group_with(&app, "kan", "kan/Ls", "a.jpg").await;
    let k = send(&app, "POST", KEEPALL, Some("kan"), &[], &json!({"key": g0["key"], "on": false}).to_string()).await;
    assert_eq!(k.status, 200);
    let fill: Vec<String> = (0..MAX_KEPT_ROWS - 1).map(|i| format!("id{i}")).collect();
    // Card 332 S4: the cap counts groups some picture has now, so the filler rows use a live key.
    let live_key = g0["key"].as_str().unwrap().to_string();
    service(&app.store).unwrap().with_db(|ix| super::dups_keep::keep_all(ix, "kan", &live_key, &fill, true).unwrap());
    let g0 = group_with(&app, "kan", "kan/Ls", "a.jpg").await;
    let k = send(&app, "POST", KEEPALL, Some("kan"), &[], &json!({"key": g0["key"], "stamp": g0["stamp"]}).to_string()).await;
    assert_eq!((k.status, k.json["error"].clone()), (409, json!(TOO_MANY)), "{}", k.json);
    assert_eq!(marks(&app, "kan"), 0, "a refused Keep all wrote marks");
    assert!(has(&groups(&app, "kan", "kan/Ls").await, "a.jpg"));
}
