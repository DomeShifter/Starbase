//! Card 364 slice 5: the all-photos reply (`api/photos?all=1`) keeps ONE written-out copy of the
//! list per stamp and order, shared by every request until the list changes. Through the router.
//! (Byte-for-byte the same reply as before: allone_bytes_tests.rs.)

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

fn ids(g: &Got) -> Vec<String> {
    g.json["photos"].as_array().map_or(vec![], |a| a.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect())
}

/// Ann's Trip folder: p1..p3.jpg; Other: o1.jpg (4 rows).
async fn app_with_pictures(what: &str) -> (Shared, PathBuf) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    };
    for i in 1..=3 {
        put(&format!("ann/Trip/p{i}.jpg"), &jpeg(&halves(40 + i * 20, 20)));
    }
    put("ann/Other/o1.jpg", &jpeg(&halves(150, 20)));
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for f in ["ann/Trip", "ann/Other"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some("ann"), &[], "").await.status, 200);
    }
    (app, root)
}

/// The all-photos reply once every picture has been read (4 rows, none waiting).
async fn settled(app: &Shared, url: &str) -> Got {
    let t = Instant::now();
    loop {
        let g = get(app, url, Some("ann"), &[]).await;
        let rows = g.json["photos"].as_array().cloned().unwrap_or_default();
        if ids(&g).len() == 4 && g.json["waiting"] == 0 && rows.iter().all(|p| p["state"] != "pending") {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn the_all_photos_list_is_written_once_until_it_changes() {
    let (app, _root) = app_with_pictures("allone-once").await;
    settled(&app, "/api/photos?all=1").await;
    // Nothing else may move the stamp from here on (no background re-read mid-test).
    super::hold_index_lag(&app.store.root);
    let first = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(first.status, 200, "{}", first.json);
    let svc = service(&app.store).unwrap();
    let w0 = super::library::lists_written(&svc, "ann");
    assert!(w0 > 0, "positive control: the list was written out above");
    for i in 0..3 {
        let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        assert_eq!(g.bytes, first.bytes, "repeat {i}: same stamp, same reply bytes");
        assert_eq!(g.headers.get("content-length").and_then(|v| v.to_str().ok()), Some(g.bytes.len().to_string().as_str()), "repeat {i}");
    }
    assert_eq!(library::lists_written(&svc, "ann"), w0, "a repeat at the same stamp wrote the list out again");

    // A star moves the stamp: the next reply is written again and shows it (never the old text).
    let id = ids(&first)[0].clone();
    assert_eq!(send(&app, "POST", &format!("/api/files/{id}/star"), Some("ann"), &[], r#"{"on":true}"#).await.status, 200);
    let starred = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(starred.status, 200, "{}", starred.json);
    assert_ne!(starred.json["gen"], first.json["gen"], "the star moved the stamp");
    let row = starred.json["photos"].as_array().unwrap().iter().find(|p| p["id"] == id.as_str()).cloned().unwrap();
    assert_eq!(row["starred"], true, "the starred picture shows its star: {row}");
    assert_eq!(library::lists_written(&svc, "ann"), w0 + 1, "the changed list was written out once");
    let again = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(again.bytes, starred.bytes);
    assert_eq!(library::lists_written(&svc, "ann"), w0 + 1, "kept after the change too");

    // The other order is its own text (never the kept one in the wrong order) ...
    let desc = get(&app, "/api/photos?all=1&desc=1", Some("ann"), &[]).await;
    assert_eq!(desc.status, 200, "{}", desc.json);
    assert_ne!(ids(&desc), ids(&starred), "the other order is its own text");
    assert_eq!(library::lists_written(&svc, "ann"), w0 + 2);
    // ... and a narrowed list is never the kept full text.
    let fav = get(&app, "/api/photos?all=1&fav=1", Some("ann"), &[]).await;
    assert_eq!(fav.status, 200, "{}", fav.json);
    assert_eq!(ids(&fav), vec![id.clone()], "favourites only: {}", fav.json);
    let asc = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(asc.bytes, starred.bytes, "back to the first order: the same bytes as before");
}

/// The kept text counts against the kept lists' memory cap, and is let go as soon as the list
/// changes (a counts poll after a star), not held until the next all-photos reply.
#[tokio::test]
async fn the_kept_text_is_counted_and_let_go_when_the_list_changes() {
    let (app, _root) = app_with_pictures("allone-bytes").await;
    settled(&app, "/api/photos?all=1").await;
    super::hold_index_lag(&app.store.root);
    let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let text = serde_json::to_string(&g.json["photos"]).unwrap().len();
    let svc = service(&app.store).unwrap();
    let with = super::library::kept_bytes(&svc, "ann").expect("ann's list is kept");
    assert!(with > text, "the kept size counts the text ({text}) too: {with}");
    let id = ids(&g)[0].clone();
    assert_eq!(send(&app, "POST", &format!("/api/files/{id}/star"), Some("ann"), &[], r#"{"on":true}"#).await.status, 200);
    let c = get(&app, "/api/photos?counts=1", Some("ann"), &[]).await;
    assert_eq!(c.status, 200, "{}", c.json);
    assert_eq!(c.json["favourites"], 1, "positive control: the poll took the star in: {}", c.json);
    let without = super::library::kept_bytes(&svc, "ann").expect("ann's list is kept");
    assert!(without + text * 3 / 4 <= with, "the out-of-date text was let go: {with} -> {without} (text {text})");
}
