//! Card 312 P3 slice 1: the timeline asks `api/photos?all=1&months=1&tz=` (rows per month) first,
//! then `&month=YYYY-MM` as each month scrolls into view. Through the router: the months' numbers
//! equal the full list's rows, every month together is the full list (no picture twice or
//! missing at a month edge, in any zone), never another person's pictures, and an add or a
//! delete moves the right month.

use super::http::{Got, get, send};
use super::*;
use std::collections::HashSet;

use crate::{Shared, auth, sharing};

pub(super) fn ids(g: &Got) -> Vec<String> {
    g.json["photos"].as_array().map_or(vec![], |a| a.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect())
}

/// Seconds since 1970 (UTC) of the pictures' file times.
const LAST_SEC_OF_MARCH: i64 = 1_711_929_570; // 2024-03-31 23:59:30 UTC
const FIRST_SEC_OF_APRIL: i64 = 1_711_929_630; // 2024-04-01 00:00:30 UTC
const MID_DEC: i64 = 1_702_641_600; // 2023-12-15 12:00 UTC
const MID_MARCH: i64 = 1_710_072_000; // 2024-03-10 12:00 UTC

pub(super) fn put(s: &Store, p: &str, b: &[u8], mtime: i64) {
    std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
    std::fs::write(s.full(p), b).unwrap();
    let t = std::time::UNIX_EPOCH + Duration::from_secs(mtime as u64);
    std::fs::File::options().write(true).open(s.full(p)).unwrap().set_modified(t).unwrap();
}

/// Ann's Trip: late.jpg (last minute of March, UTC), early.jpg (first minute of April, UTC),
/// p2.jpg + p2.cr2 (stacked, mid March), dec.jpg (December). Bob's own: b1.jpg (mid March).
pub(super) async fn app_with_pictures(what: &str) -> (Shared, PathBuf) {
    app_with_pictures_with(what, false).await
}

/// Same, but the test needs the real file watcher (it writes files and waits for the library to notice).
pub(super) async fn app_with_pictures_watched(what: &str) -> (Shared, PathBuf) {
    app_with_pictures_with(what, true).await
}

async fn app_with_pictures_with(what: &str, watch: bool) -> (Shared, PathBuf) {
    let root = tmp(what);
    if watch {
        super::watcher_for(&root);
    }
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
pub(super) async fn settled(app: &Shared, who: &str, n: usize) -> Got {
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
pub(super) async fn months(app: &Shared, who: &str, tz: i64) -> (Vec<(String, u64)>, Value) {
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
    settled(&app, "ann", 4).await;
    // The generation still moves after the rows are read (index/lookalike passes): wait for the
    // shared settle helper, then take the list whose stamp the months must show (card 335).
    super::testkit::settle_async(&service(&app.store).unwrap()).await;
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
    let (app, root) = app_with_pictures_watched("months-live").await;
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

/// Card 312 P3.2: waits until nothing is being read for `who` and returns the full list.
async fn quiet(app: &Shared, who: &str, q: &str) -> Got {
    let t = Instant::now();
    loop {
        let g = get(app, &format!("/api/photos?all=1&{q}"), Some(who), &[]).await;
        let rows = g.json["photos"].as_array().cloned().unwrap_or_default();
        if g.status == 200 && g.json["waiting"] == 0 && rows.iter().all(|p| p["state"] != "pending") {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Through the router, for each person and zone: every month's answer is exactly the full list's
/// rows of that month (the old scan's answer), in order, stacks included; counts match. Returns
/// how many month answers were compared. Work after an edit (a bin job, reading) can move the
/// stamp between requests: a round whose replies don't all carry the full list's stamp is asked again.
async fn months_equal_the_scan(app: &Shared, why: &str) -> usize {
    let mut compared = 0;
    // People innermost: each person asks right after another with the same zone and order (and
    // usually the same stamp), so an answer kept for one person and handed to the next would show.
    for (sort, desc) in [("taken", 1), ("name", 0)] {
        for tz in [0, 3600, -3600] {
            for who in ["ann", "bob", "ada"] {
                let t = Instant::now();
                loop {
                    let full = quiet(app, who, &format!("sort={sort}&desc={desc}")).await;
                    let stamp = full.json["gen"].clone();
                    let rows = full.json["photos"].as_array().cloned().unwrap_or_default();
                    let (m, v) = months(app, who, tz).await;
                    let month = |p: &Value| crate::photos::library::month_of(p["taken"].as_str(), p["modified"].as_i64().unwrap_or(0), tz);
                    let mut answers = Vec::new();
                    for k in m.iter().map(|x| x.0.clone()).chain([String::new(), "1999-01".to_string()]) {
                        let g = get(app, &format!("/api/photos?all=1&month={k}&tz={tz}&sort={sort}&desc={desc}"), Some(who), &[]).await;
                        assert_eq!(g.status, 200, "{}", g.json);
                        answers.push((k, g.json));
                    }
                    if v["gen"] != stamp || answers.iter().any(|(_, g)| g["gen"] != stamp) {
                        assert!(t.elapsed() < Duration::from_secs(60), "{why} {who}: the stamp never settled");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                    let mut want: Vec<(String, u64)> = Vec::new();
                    for p in &rows {
                        let k = month(p);
                        match want.iter_mut().find(|(w, _)| *w == k) {
                            Some(w) => w.1 += 1,
                            None => want.push((k, 1)),
                        }
                    }
                    want.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| b.0.cmp(&a.0)));
                    assert_eq!(m, want, "{why} {who} tz {tz}: month counts are the full list's");
                    for (k, g) in answers {
                        let scan: Vec<Value> = rows.iter().filter(|p| month(p) == k).cloned().collect();
                        assert_eq!(g["photos"], Value::Array(scan), "{why} {who} tz {tz} {sort}/{desc}: month {k:?} is the scan's answer");
                        compared += 1;
                    }
                    break;
                }
            }
        }
    }
    compared
}

/// Card 312 P3.2 property through the real server: a random run of adds, bins, restores, moves,
/// date edits and Locked moves (ann's pictures, her Trip shared with bob, ada owns the server);
/// after each, every person's every month equals the scan.
#[tokio::test]
async fn kept_months_equal_the_scan_for_every_person_through_random_edits() {
    let (app, root) = app_with_pictures("months-prop").await;
    let s = &app.store;
    put(s, "ann/Other/o1.jpg", &jpeg(&halves(50, 20)), MID_DEC);
    s.synced_index().unwrap();
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Other", Some("ann"), &[], "").await.status, 200);
    let trip = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Trip").unwrap().0;
    sharing::set(
        s,
        sharing::Item::Folder(&trip),
        &sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() },
    )
    .unwrap();
    settled(&app, "ann", 5).await;
    let mut seed: u64 = 0x5EED_0312;
    let mut rnd = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n.max(1)
    };
    let times = [LAST_SEC_OF_MARCH, FIRST_SEC_OF_APRIL, MID_DEC, MID_MARCH];
    let mut locked: Vec<String> = Vec::new();
    let mut compared = months_equal_the_scan(&app, "start").await;
    let mut kinds = HashSet::new();
    for step in 0..14u64 {
        let anns = quiet(&app, "ann", "sort=name&desc=0").await;
        let rows: Vec<Value> = anns.json["photos"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p["folder"].as_str().is_some_and(|f| f.starts_with("ann/")))
            .collect();
        let pick = |i: u64| rows.get(i as usize % rows.len().max(1)).cloned();
        // Every kind once in the first eight steps, then at random.
        let kind = if step < 8 { step } else { rnd(8) };
        let t = times[rnd(4) as usize];
        let what = match (kind, pick(rnd(100))) {
            (0, _) | (_, None) => {
                // Ann's or Bob's own (private) folder, so both have private pictures in the same months.
                let f = *["ann/Trip", "ann/Other", "bob/B"].get(rnd(3) as usize).unwrap_or(&"bob/B");
                put(s, &format!("{f}/n{step}.jpg"), &jpeg(&halves(60 + step as u32, 20)), t);
                if rnd(2) == 0 {
                    put(s, &format!("{f}/n{step}.cr2"), b"raw", t);
                }
                s.synced_index().unwrap();
                "add"
            }
            (1, Some(p)) => {
                assert_eq!(send(&app, "DELETE", &format!("/api/files/{}", p["id"].as_str().unwrap()), Some("ann"), &[], "").await.status, 200);
                "bin"
            }
            (2, Some(p)) => {
                let bin = get(&app, "/api/bin", Some("ann"), &[]).await;
                match bin.json.as_array().and_then(|b| b.first()).and_then(|b| b["name"].as_str()).map(str::to_string) {
                    Some(name) => {
                        let g = send(&app, "POST", &format!("/api/bin/restore?space=ann&name={name}"), Some("ann"), &[], "").await;
                        assert_eq!(g.status, 200, "restore {name}: {}", g.json);
                        "restore"
                    }
                    None => {
                        assert_eq!(
                            send(&app, "DELETE", &format!("/api/files/{}", p["id"].as_str().unwrap()), Some("ann"), &[], "").await.status,
                            200
                        );
                        "bin"
                    }
                }
            }
            (3, Some(p)) => {
                let to = if p["folder"] == "ann/Trip" { "ann%2FOther" } else { "ann%2FTrip" };
                let g = send(&app, "POST", &format!("/api/files/{}/move?folder={to}", p["id"].as_str().unwrap()), Some("ann"), &[], "").await;
                assert_eq!(g.status, 200, "move: {}", g.json);
                "move"
            }
            (4, Some(p)) => {
                let path = format!("{}/{}", p["folder"].as_str().unwrap(), p["name"].as_str().unwrap());
                let mt = std::time::UNIX_EPOCH + Duration::from_secs(t as u64);
                std::fs::File::options().write(true).open(s.full(&path)).unwrap().set_modified(mt).unwrap();
                s.synced_index().unwrap();
                "date edit"
            }
            (5, Some(p)) => {
                let id = p["id"].as_str().unwrap().to_string();
                let g = send(&app, "POST", "/api/photos/locked/add", Some("ann"), &[], &json!({"files": [id]}).to_string()).await;
                assert_eq!(g.status, 200, "lock: {}", g.json);
                locked.push(id);
                "lock"
            }
            (6, _) if !locked.is_empty() => {
                let id = locked.remove(0);
                assert_eq!(
                    send(&app, "POST", "/api/photos/locked/unlock", Some("ann"), &[], &json!({"password": "annpassword"}).to_string()).await.status,
                    200
                );
                let g = send(&app, "POST", "/api/photos/locked/remove", Some("ann"), &[], &json!({"files": [id]}).to_string()).await;
                assert_eq!(g.status, 200, "unlock: {}", g.json);
                "unlock"
            }
            (_, Some(p)) => {
                // Moved out of the library (into ann's own space) and so out of All photos.
                let g = send(&app, "POST", &format!("/api/files/{}/move?folder=ann", p["id"].as_str().unwrap()), Some("ann"), &[], "").await;
                assert_eq!(g.status, 200, "move out: {}", g.json);
                "move out"
            }
        };
        kinds.insert(what);
        compared += months_equal_the_scan(&app, &format!("step {step} ({what})")).await;
    }
    println!("MONTH-INDEX-HTTP compared {compared} month answers; edits: {kinds:?}");
    assert!(kinds.len() >= 7, "most edit kinds ran: {kinds:?}");
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

/// Card 312 P3.2 round 2: the month buckets belong to one person. Ann and Bob each have private
/// pictures in March 2024 and their lists carry the same stamp; whoever asks first, each gets
/// only their own month (Bob's All photos never holds Ann's pictures, shared or not).
async fn each_person_gets_only_their_own_month(first: &str, second: &str, what: &str) {
    let (app, root) = app_with_pictures(what).await;
    let trip = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Trip").unwrap().0;
    sharing::set(
        &app.store,
        sharing::Item::Folder(&trip),
        &sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() },
    )
    .unwrap();
    let ann = settled(&app, "ann", 4).await;
    let bob = settled(&app, "bob", 1).await;
    let names = |g: &Got| -> Vec<String> {
        let mut v: Vec<String> = g.json["photos"].as_array().map_or(vec![], |a| a.iter().map(|p| p["name"].as_str().unwrap().to_string()).collect());
        v.sort();
        v
    };
    let want = |who: &str| -> Vec<String> { if who == "ann" { vec!["late.jpg".into(), "p2.jpg".into()] } else { vec!["b1.jpg".into()] } };
    let (ann_ids, bob_ids) = (ids(&ann), ids(&bob));
    let full = |who: &str| if who == "ann" { ann_ids.clone() } else { bob_ids.clone() };
    for round in 0..5 {
        // The two month asks go back to back (nothing between them), then the checks.
        let mut answers = Vec::new();
        for who in [first, second] {
            answers.push((who, get(&app, "/api/photos?all=1&month=2024-03&tz=0&sort=taken&desc=1", Some(who), &[]).await));
        }
        let mut stamps = Vec::new();
        for (who, g) in answers {
            assert_eq!(g.status, 200, "{}", g.json);
            assert_eq!(names(&g), want(who), "round {round}, {first} asked first: {who}'s March is only theirs: {}", g.json);
            let theirs: Vec<String> = full(who);
            assert!(ids(&g).iter().all(|id| theirs.contains(id)), "{who}: a picture not in their own full list");
            let (m, _) = months(&app, who, 0).await;
            assert_eq!(m.iter().find(|x| x.0 == "2024-03").map(|x| x.1), Some(want(who).len() as u64), "{who}: March's count is theirs: {m:?}");
            stamps.push(g.json["gen"].clone());
        }
        // Same stamp for both: only the person tells the two answers apart.
        assert_eq!(stamps[0], stamps[1], "both lists carry the same stamp (else this test proves nothing)");
    }
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn month_buckets_are_per_person_when_bob_asks_first() {
    each_person_gets_only_their_own_month("bob", "ann", "months-own-bob").await;
}

#[tokio::test]
async fn month_buckets_are_per_person_when_ann_asks_first() {
    each_person_gets_only_their_own_month("ann", "bob", "months-own-ann").await;
}
