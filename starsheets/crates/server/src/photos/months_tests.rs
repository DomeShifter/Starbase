//! Card 312 P3 slice 1: the timeline asks `api/photos?all=1&months=1&tz=` (rows per month) first,
//! then `&month=YYYY-MM` as each month scrolls into view. Through the router: the months' numbers
//! equal the full list's rows, every month together is the full list (no picture twice or
//! missing at a month edge, in any zone), never another person's pictures, and an add or a
//! delete moves the right month.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

fn ids(g: &Got) -> Vec<String> {
    g.json["photos"].as_array().map_or(vec![], |a| a.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect())
}

/// Seconds since 1970 (UTC) of the pictures' file times.
const LAST_SEC_OF_MARCH: i64 = 1_711_929_570; // 2024-03-31 23:59:30 UTC
const FIRST_SEC_OF_APRIL: i64 = 1_711_929_630; // 2024-04-01 00:00:30 UTC
const MID_DEC: i64 = 1_702_641_600; // 2023-12-15 12:00 UTC
const MID_MARCH: i64 = 1_710_072_000; // 2024-03-10 12:00 UTC

fn put(s: &Store, p: &str, b: &[u8], mtime: i64) {
    std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
    std::fs::write(s.full(p), b).unwrap();
    let t = std::time::UNIX_EPOCH + Duration::from_secs(mtime as u64);
    std::fs::File::options().write(true).open(s.full(p)).unwrap().set_modified(t).unwrap();
}

/// Ann's Trip: late.jpg (last minute of March, UTC), early.jpg (first minute of April, UTC),
/// p2.jpg + p2.cr2 (stacked, mid March), dec.jpg (December). Bob's own: b1.jpg (mid March).
async fn app_with_pictures(what: &str) -> (Shared, PathBuf) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    // The first account owns the server (and sees every account): ann and bob are plain accounts.
    auth::add(&s, "ada", "Ada", "adapassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    put(&s, "ann/Trip/late.jpg", &jpeg(&halves(41, 20)), LAST_SEC_OF_MARCH);
    put(&s, "ann/Trip/early.jpg", &jpeg(&halves(42, 20)), FIRST_SEC_OF_APRIL);
    put(&s, "ann/Trip/p2.jpg", &jpeg(&halves(43, 20)), MID_MARCH);
    put(&s, "ann/Trip/p2.cr2", b"raw", MID_MARCH);
    put(&s, "ann/Trip/dec.jpg", &jpeg(&halves(44, 20)), MID_DEC);
    put(&s, "bob/B/b1.jpg", &jpeg(&halves(45, 20)), MID_MARCH);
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
    for (f, who) in [("ann/Trip", "ann"), ("bob/B", "bob")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(who), &[], "").await.status, 200);
    }
    (app, root)
}

/// Waits until `who`'s full list has `n` rows and nothing is still being read.
async fn settled(app: &Shared, who: &str, n: usize) -> Got {
    let t = Instant::now();
    loop {
        let g = get(app, "/api/photos?all=1&sort=taken&desc=1", Some(who), &[]).await;
        let rows = g.json["photos"].as_array().cloned().unwrap_or_default();
        if ids(&g).len() == n && g.json["waiting"] == 0 && rows.iter().all(|p| p["state"] != "pending") {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The months reply as (month, rows), in the order sent.
async fn months(app: &Shared, who: &str, tz: i64) -> (Vec<(String, u64)>, Value) {
    let g = get(app, &format!("/api/photos?all=1&months=1&tz={tz}"), Some(who), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert!(g.json["months"].is_array(), "no months in the reply: {}", g.json);
    let m = g.json["months"].as_array().cloned().unwrap_or_default();
    (m.iter().map(|m| (m["m"].as_str().unwrap().to_string(), m["n"].as_u64().unwrap())).collect(), g.json.clone())
}

/// Every month asked for one by one, put together in the order the months came.
async fn every_month(app: &Shared, who: &str, tz: i64) -> Vec<Value> {
    let mut rows = Vec::new();
    for (m, n) in months(app, who, tz).await.0 {
        let g = get(app, &format!("/api/photos?all=1&month={m}&tz={tz}&sort=taken&desc=1"), Some(who), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        assert_eq!(g.json["month"], m.as_str(), "{}", g.json);
        let got = g.json["photos"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len() as u64, n, "month {m} sends as many rows as its count: {}", g.json);
        rows.extend(got);
    }
    rows
}

#[tokio::test]
async fn month_counts_match_the_full_list_and_months_together_are_the_full_list() {
    let (app, root) = app_with_pictures("months-match").await;
    let full = settled(&app, "ann", 4).await;
    let want: Vec<String> = ids(&full);
    // UTC: the last minute of March is March; one hour east it is already April.
    let cases: [(i64, Vec<(&str, u64)>); 3] = [
        (0, vec![("2024-04", 1), ("2024-03", 2), ("2023-12", 1)]),
        (3600, vec![("2024-04", 2), ("2024-03", 1), ("2023-12", 1)]),
        (-3600, vec![("2024-03", 3), ("2023-12", 1)]),
    ];
    for (tz, expect) in cases {
        let (m, v) = months(&app, "ann", tz).await;
        let expect: Vec<(String, u64)> = expect.into_iter().map(|(a, b)| (a.to_string(), b)).collect();
        assert_eq!(m, expect, "tz {tz}: {v}");
        assert_eq!(v["total"], 4, "tz {tz}: the stacked RAW is not a row: {v}");
        assert_eq!(v["gen"], full.json["gen"], "tz {tz}: same stamp as the list");
        let rows = every_month(&app, "ann", tz).await;
        let mut got: Vec<String> = rows.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect();
        let n = got.len();
        got.sort();
        got.dedup();
        assert_eq!(n, got.len(), "tz {tz}: a picture came in two months");
        let mut w = want.clone();
        w.sort();
        assert_eq!(got, w, "tz {tz}: the months together are the full list");
        // The RAW still rides on its JPEG.
        let p2 = rows.iter().find(|p| p["name"] == "p2.jpg").expect("p2.jpg listed");
        assert_eq!(p2["stack"].as_array().map(Vec::len), Some(1), "tz {tz}: {p2}");
    }
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn months_never_show_another_persons_pictures() {
    let (app, root) = app_with_pictures("months-users").await;
    settled(&app, "ann", 4).await;
    let bob = settled(&app, "bob", 1).await;
    let bobs = ids(&bob);
    let (m, _) = months(&app, "ann", 0).await;
    assert_eq!(m.iter().map(|x| x.1).sum::<u64>(), 4, "ann's months count only hers: {m:?}");
    let rows = every_month(&app, "ann", 0).await;
    assert!(rows.iter().all(|p| !bobs.contains(&p["id"].as_str().unwrap().to_string())), "bob's picture in ann's months");
    let (m, _) = months(&app, "bob", 0).await;
    assert_eq!(m, vec![("2024-03".to_string(), 1)], "bob sees only his own");
    // Not signed in: nothing.
    let g = get(&app, "/api/photos?all=1&month=2024-03&tz=0", None, &[]).await;
    assert!(g.status != 200 || ids(&g).is_empty(), "signed out saw pictures: {}", g.json);
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn an_add_and_a_delete_move_the_right_month() {
    let (app, root) = app_with_pictures("months-live").await;
    settled(&app, "ann", 4).await;
    let (_, before) = months(&app, "ann", 0).await;
    put(&app.store, "ann/Trip/dec2.jpg", &jpeg(&halves(46, 20)), MID_DEC + 5 * 86_400);
    app.store.synced_index().unwrap();
    settled(&app, "ann", 5).await;
    let (m, after) = months(&app, "ann", 0).await;
    assert_ne!(before["gen"], after["gen"], "the stamp moves on an add");
    assert_eq!(m, vec![("2024-04".to_string(), 1), ("2024-03".to_string(), 2), ("2023-12".to_string(), 2)], "the add lands in December");
    let g = get(&app, "/api/photos?all=1&month=2023-12&tz=0", Some("ann"), &[]).await;
    assert!(g.json["photos"].as_array().unwrap().iter().any(|p| p["name"] == "dec2.jpg"), "{}", g.json);
    std::fs::remove_file(app.store.full("ann/Trip/early.jpg")).unwrap();
    app.store.synced_index().unwrap();
    settled(&app, "ann", 4).await;
    let (m, _) = months(&app, "ann", 0).await;
    assert_eq!(m, vec![("2024-03".to_string(), 2), ("2023-12".to_string(), 2)], "the delete empties April");
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}
