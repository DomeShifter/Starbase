//! Card 312 P3.2: each picture's ThumbHash. The server works it out when the thumbnails are made,
//! keeps it in the index (`photos.th`) and sends it in each row (`th`, base64), so the grid can
//! draw the picture's colours before its preview arrives. An index from before (schema 16, no
//! hashes) still opens; its pictures list without `th` (today's grey tile) until their thumbnails
//! are next made; nothing is worked out at start-up.

use super::http::{Got, get, send};
use super::testkit::settle;
use super::*;
use base64::Engine;

use crate::{Shared, auth};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD_NO_PAD;

fn put(s: &Store, p: &str, b: &[u8]) {
    std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
    std::fs::write(s.full(p), b).unwrap();
}

/// Ann's Trip: wide.jpg (2:1, red left, blue right) and tall.jpg (1:2). Photos on for ann/Trip.
async fn app_with_pictures(what: &str) -> (Shared, PathBuf) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ada", "Ada", "adapassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    put(&s, "ann/Trip/wide.jpg", &jpeg(&halves(400, 200)));
    put(&s, "ann/Trip/tall.jpg", &jpeg(&halves(100, 200)));
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Trip", Some("ann"), &[], "").await.status, 200);
    (app, root)
}

fn rows(g: &Got) -> Vec<Value> {
    g.json["photos"].as_array().cloned().unwrap_or_default()
}

fn row_named<'a>(rows: &'a [Value], name: &str) -> &'a Value {
    rows.iter().find(|p| p["name"] == name).unwrap_or_else(|| panic!("no {name} in {rows:?}"))
}

/// Waits until ann's full list has both pictures read and each carries a `th`.
async fn listed_with_hashes(app: &Shared) -> Vec<Value> {
    let t = Instant::now();
    loop {
        let g = get(app, "/api/photos?all=1&sort=taken&desc=1", Some("ann"), &[]).await;
        let r = rows(&g);
        if r.len() == 2 && r.iter().all(|p| p["state"] == "ready" && p["th"].is_string()) {
            return r;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "the listed rows never carried a th: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The server stores and sends a hash once a picture's preview is made: the row's `th` decodes
/// to the picture's shape and colours (red left, blue right), the index keeps the same bytes, and
/// a timeline month's reply carries it too.
#[tokio::test]
async fn the_server_stores_and_sends_a_hash_after_a_preview_is_made() {
    let (app, root) = app_with_pictures("th-sends").await;
    let r = listed_with_hashes(&app).await;
    for (name, ratio) in [("wide.jpg", 2.0f32), ("tall.jpg", 0.5)] {
        let p = row_named(&r, name);
        let th = B64.decode(p["th"].as_str().unwrap()).unwrap();
        // A ThumbHash's length follows from its shape (no alpha: 5 header bytes + 4 bits per
        // colour term): 2:1 or 1:2 keeps a 7x4 brightness grid, 18 + 5 + 5 terms = 14 bytes, so
        // 19 in all (a square one is 24).
        assert_eq!(th.len(), 19, "{name}: a 2:1 or 1:2 ThumbHash is 19 bytes");
        let got = thumbhash::thumb_hash_to_approximate_aspect_ratio(&th).unwrap();
        assert!((got / ratio - 1.0).abs() < 0.2, "{name}: shape {got} vs {ratio}");
        let (w, h, rgba) = thumbhash::thumb_hash_to_rgba(&th).unwrap();
        let px = |x: usize, y: usize| &rgba[(y * w + x) * 4..(y * w + x) * 4 + 3];
        let (left, right) = (px(w / 8, h / 2), px(w - 1 - w / 8, h / 2));
        assert!(left[0] > left[2] + 40, "{name}: left is red: {left:?}");
        assert!(right[2] > right[0] + 40, "{name}: right is blue: {right:?}");
        // Kept in the index (the same bytes).
        let svc = service(&app.store).unwrap();
        assert_eq!(svc.row(&format!("ann/Trip/{name}")).unwrap().th.as_deref(), Some(th.as_slice()), "{name}: kept in the index");
    }
    // A timeline month's reply sends the same rows with their hashes.
    let g = get(&app, "/api/photos?all=1&months=1&tz=0", Some("ann"), &[]).await;
    let months: Vec<String> = g.json["months"].as_array().unwrap().iter().map(|m| m["m"].as_str().unwrap().to_string()).collect();
    let mut seen = 0;
    for m in months {
        let g = get(&app, &format!("/api/photos?all=1&month={m}&tz=0&sort=taken&desc=1"), Some("ann"), &[]).await;
        for p in rows(&g) {
            assert_eq!(p["th"], row_named(&r, p["name"].as_str().unwrap())["th"], "month {m}: {p}");
            seen += 1;
        }
    }
    assert_eq!(seen, 2, "both pictures came in a month");
    let _ = std::fs::remove_dir_all(root);
}

/// No mass work at start-up: hashes forgotten (as in an index from before) stay forgotten through
/// a rescan, and those rows list without `th`; a picture whose thumbnails are made again (its file
/// changed) gets its hash back, and only it.
#[tokio::test]
async fn hashes_fill_in_when_the_preview_is_next_made_not_at_a_rescan() {
    let (app, root) = app_with_pictures("th-fill").await;
    listed_with_hashes(&app).await;
    let svc = service(&app.store).unwrap();
    // A row turns "ready" with its hash while the worker may still hold the picture (a second pass,
    // or the scan the enable started): wait until nothing is queued or working, or it writes the
    // hash back after the UPDATE below (the flake at the first assert, 1 run in ~16).
    settle(&svc);
    assert_eq!(svc.db().conn().execute("UPDATE photos SET th = NULL", []).unwrap(), 2);
    rescan(&svc);
    settle(&svc);
    for name in ["wide.jpg", "tall.jpg"] {
        assert_eq!(svc.row(&format!("ann/Trip/{name}")).unwrap().th, None, "{name}: no recompute at a rescan");
    }
    let g = get(&app, "/api/photos?all=1&sort=taken&desc=1", Some("ann"), &[]).await;
    for p in rows(&g) {
        assert!(p.get("th").is_none(), "a row without a hash sends no th (grey tile): {p}");
    }
    // wide.jpg changes: its thumbnails are made again, and with them its hash.
    put(&app.store, "ann/Trip/wide.jpg", &jpeg(&halves(402, 200)));
    rescan(&svc);
    settle(&svc);
    assert!(svc.row("ann/Trip/wide.jpg").unwrap().th.is_some(), "the new preview brought its hash");
    assert_eq!(svc.row("ann/Trip/tall.jpg").unwrap().th, None, "the untouched picture was left alone");
    let t = Instant::now();
    loop {
        let g = get(&app, "/api/photos?all=1&sort=taken&desc=1", Some("ann"), &[]).await;
        let r = rows(&g);
        if r.len() == 2 && row_named(&r, "wide.jpg")["th"].is_string() {
            assert!(row_named(&r, "tall.jpg").get("th").is_none());
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "the list never picked up the new hash: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let _ = std::fs::remove_dir_all(root);
}

/// An index from before (schema 16, no `th` column) opens: its rows are kept, have no hash and
/// list without `th`; nothing fills them at open. A hash put later reaches every copy with the
/// same thumbnail key; a copy read later takes its twin's hash; a change of the thumbnail key
/// (edits) or of the file drops it.
#[test]
fn an_old_index_without_hashes_loads() {
    let dir = tmp("th-old-index");
    let path = dir.join("index.sqlite");
    let side = index::Side::default();
    {
        let ix = index::Index::open(&path).unwrap();
        for p in ["ann/a.jpg", "ann/copy.jpg"] {
            ix.found(p, 10, 1, "image/jpeg", true).unwrap();
        }
        assert!(ix.done("ann/a.jpg", 10, 1, "h1", &Meta::default(), "r1", &side).unwrap());
        ix.conn().execute_batch("ALTER TABLE photos DROP COLUMN th; PRAGMA user_version = 16;").unwrap();
    }
    let ix = index::Index::open(&path).unwrap();
    let v: i32 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, index::SCHEMA);
    let a = ix.get("ann/a.jpg").unwrap().unwrap();
    assert_eq!((a.state, a.th.as_deref()), (index::State::Ready, None), "kept, no hash yet");
    assert!(routes::photo_json(&a, "id1", false).get("th").is_none(), "listed without th: today's grey tile");
    assert!(ix.thumbhash_missing("h1").unwrap());
    // Opening again (a restart) is no error and still works nothing out.
    drop(ix);
    let ix = index::Index::open(&path).unwrap();
    assert_eq!(ix.get("ann/a.jpg").unwrap().unwrap().th, None);
    // Its preview is made again: the hash is kept and sent.
    assert_eq!(ix.put_thumbhash("h1", &[1, 2, 3, 4, 5]).unwrap(), 1);
    let a = ix.get("ann/a.jpg").unwrap().unwrap();
    assert_eq!(routes::photo_json(&a, "id1", false)["th"], B64.encode([1, 2, 3, 4, 5]));
    assert!(!ix.thumbhash_missing("h1").unwrap());
    // A copy (same content) read later takes its twin's hash.
    assert!(ix.done("ann/copy.jpg", 10, 1, "h1", &Meta::default(), "r1", &side).unwrap());
    assert_eq!(ix.get("ann/copy.jpg").unwrap().unwrap().th.as_deref(), Some(&[1u8, 2, 3, 4, 5][..]));
    // Edits change the thumbnail key: the old hash goes with the old look.
    let edited = index::Side { edits: Some("e1".into()), ..Default::default() };
    let key = ix.edits_saved("ann/a.jpg", &edited).unwrap().unwrap();
    assert_ne!(key, "h1");
    assert_eq!(ix.get("ann/a.jpg").unwrap().unwrap().th, None, "an edited look has no hash until made");
    // The file changes: no hash until it is read again.
    ix.found("ann/copy.jpg", 11, 2, "image/jpeg", true).unwrap();
    assert_eq!(ix.get("ann/copy.jpg").unwrap().unwrap().th, None);
    drop(ix);
    // The column already there and the version stepped down by hand: the step runs again.
    index::Index::open(&path).unwrap().conn().execute_batch("PRAGMA user_version = 16;").unwrap();
    let ix = index::Index::open(&path).unwrap();
    let v: i32 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, index::SCHEMA);
    let _ = std::fs::remove_dir_all(dir);
}

/// The hash is worked out from the thumbnail with no lock held: `of_thumbnail` takes bytes only,
/// and the shape it records is the thumbnail's.
#[test]
fn a_thumbnail_hashes_to_its_shape() {
    for (w, h) in [(256u32, 128u32), (128, 256), (256, 256), (7, 3)] {
        let th = tilehash::of_thumbnail(&jpeg(&halves(w, h))).unwrap();
        let r = thumbhash::thumb_hash_to_approximate_aspect_ratio(&th).unwrap();
        let want = w as f32 / h as f32;
        assert!((r / want - 1.0).abs() < 0.25, "{w}x{h}: {r} vs {want}");
    }
    assert!(tilehash::of_thumbnail(b"not a picture").is_none());
}
