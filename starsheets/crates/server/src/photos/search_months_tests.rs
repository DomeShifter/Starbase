//! Card 312 P3.4: Favourites and a typed search narrow the kept list on the server (`fav=1`, `q=`), by
//! months (`months=1` / `month=`), as the whole narrowed list, and as ids (`ids=1`, Select all). Old
//! against new: every answer equals the unfiltered `all=1` list narrowed by the app's own rule
//! (`starbase_design::photo_search`); a Locked, deleted or another person's picture never shows up.

use super::http::{Got, get, send};
use super::months_tests::{app_with_pictures, app_with_pictures_watched, ids, months, settled};
use super::*;
use crate::Shared;
use starbase_design::photo_search as ps;
use std::collections::BTreeSet;

fn enc(q: &str) -> String {
    q.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The app's rule over a row of the unfiltered list (the old way: filter on the client).
fn old_way(row: &Value, fav: bool, q: &str) -> bool {
    if fav && row["starred"] != true {
        return false;
    }
    if q.trim().is_empty() {
        return true;
    }
    let taken = row["taken"].as_str();
    let modified = row["modified"].as_i64().unwrap_or(0);
    if let Some(d) = ps::parse_date(q) {
        return ps::year_month(taken, modified).is_some_and(|ym| d.holds(ym));
    }
    let words = |k: &Value| -> Vec<String> { k.as_array().into_iter().flatten().filter_map(|w| w.as_str().map(str::to_string)).collect() };
    let own = format!(
        "{} {} {} {} {}",
        row["name"].as_str().unwrap_or(""),
        row["gps"]["place"].as_str().unwrap_or(""),
        row["camera"].as_str().unwrap_or(""),
        taken.unwrap_or(""),
        words(&row["labels"]).join(" ")
    )
    .to_lowercase();
    ps::rank(&own, &words(&row["ai"]), q).is_some()
}

fn want(full: &Got, fav: bool, q: &str) -> BTreeSet<String> {
    full.json["photos"].as_array().unwrap().iter().filter(|p| old_way(p, fav, q)).map(|p| p["id"].as_str().unwrap().to_string()).collect()
}

fn suffix(fav: bool, q: &str) -> String {
    format!("{}{}", if fav { "&fav=1" } else { "" }, if q.is_empty() { String::new() } else { format!("&q={}", enc(q)) })
}

/// Everything the three new answers say for one filter, as sets of ids (plus the month numbers).
async fn new_way(app: &Shared, who: &str, fav: bool, q: &str) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>, u64) {
    let f = suffix(fav, q);
    let listed = get(app, &format!("/api/photos?all=1&sort=taken&desc=1{f}"), Some(who), &[]).await;
    assert_eq!(listed.status, 200, "{}", listed.json);
    let by_list: BTreeSet<String> = ids(&listed).into_iter().collect();
    let g = get(app, &format!("/api/photos?all=1&months=1&tz=0{f}"), Some(who), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let mut by_month = BTreeSet::new();
    let mut total = 0;
    for m in g.json["months"].as_array().unwrap() {
        let (k, n) = (m["m"].as_str().unwrap(), m["n"].as_u64().unwrap());
        assert!(n > 0, "an empty month is left out: {}", g.json);
        let r = get(app, &format!("/api/photos?all=1&month={k}&tz=0&sort=taken&desc=1{f}"), Some(who), &[]).await;
        assert_eq!(ids(&r).len() as u64, n, "month {k} sends its count");
        total += n;
        by_month.extend(ids(&r));
    }
    assert_eq!(g.json["total"], total, "{}", g.json);
    let i = get(app, &format!("/api/photos?all=1&ids=1&tz=0{f}"), Some(who), &[]).await;
    assert_eq!(i.status, 200, "{}", i.json);
    let by_ids: BTreeSet<String> = i.json["ids"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    assert_eq!(i.json["total"], by_ids.len(), "{}", i.json);
    (by_list, by_month, by_ids, total)
}

/// The full list once nothing is being read (never waits for a number of rows: a wrong list fails at the caller's assert).
async fn read_all(app: &Shared, who: &str) -> Got {
    let t = Instant::now();
    loop {
        let g = get(app, "/api/photos?all=1&sort=taken&desc=1", Some(who), &[]).await;
        let rows = g.json["photos"].as_array().cloned().unwrap_or_default();
        if g.json["waiting"] == 0 && rows.iter().all(|p| p["state"] != "pending") && !rows.is_empty() {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn search_favourites_and_select_all_equal_the_old_way_and_never_leak() {
    let (app, root) = app_with_pictures_watched("search-months").await;
    settled(&app, "ann", 4).await;
    // A second picture in March and one in December, so a month holds hits and non-hits.
    super::months_tests::put(&app.store, "ann/Trip/other.jpg", &jpeg(&halves(47, 20)), 1_710_072_000 + 86_400);
    super::months_tests::put(&app.store, "ann/Trip/spare.jpg", &jpeg(&halves(48, 20)), 1_702_641_600 + 86_400);
    super::index_tmp_race_tests::synced(&app.store);
    let full = settled(&app, "ann", 6).await;
    let pic = |name: &str| full.json["photos"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap()["id"].as_str().unwrap().to_string();
    let (early, dec, late) = (pic("early.jpg"), pic("dec.jpg"), pic("late.jpg"));
    for id in [&early, &dec] {
        assert_eq!(send(&app, "POST", &format!("/api/files/{id}/star"), Some("ann"), &[], r#"{"on":true}"#).await.status, 200);
    }
    // Bob stars his own; Ann never sees it.
    let bobs = ids(&read_all(&app, "bob").await);
    assert_eq!(bobs.len(), 1, "bob has one picture: {bobs:?}");
    assert!(!ids(&full).iter().any(|i| bobs.contains(i)), "bob's picture is not in ann's list");
    assert_eq!(send(&app, "POST", &format!("/api/files/{}/star", bobs[0]), Some("bob"), &[], r#"{"on":true}"#).await.status, 200);
    // dec.jpg goes to Locked; late.jpg is deleted from disk.
    let g = send(&app, "POST", "/api/photos/locked/add", Some("ann"), &[], &json!({"files": [dec]}).to_string()).await;
    assert_eq!(g.status, 200, "lock: {}", g.json);
    std::fs::remove_file(app.store.full("ann/Trip/late.jpg")).unwrap();
    super::index_tmp_race_tests::synced(&app.store);
    let full = read_all(&app, "ann").await;
    let kept: BTreeSet<String> = ids(&full).into_iter().collect();
    assert!(!kept.contains(&dec) && !kept.contains(&late), "the old list already leaves Locked and deleted out");
    let mut compared = 0;
    for (fav, q) in [
        (false, ""),
        (true, ""),
        (false, "jpg"),
        (false, "EARLY"),
        (true, "p2"),
        (false, "2024"),
        (false, "march 2024"),
        (false, "2023"),
        (false, "p2 early"),
        (false, "zzz"),
        (false, "other"),
        (false, "spare"),
        (false, "march"),
        (true, "jpg"),
    ] {
        let (a, b, c, total) = new_way(&app, "ann", fav, q).await;
        let w = want(&full, fav, q);
        assert_eq!((&a, &b, &c), (&w, &w, &w), "fav={fav} q={q:?}");
        assert_eq!(total as usize, w.len(), "fav={fav} q={q:?}");
        compared += w.len();
    }
    assert!(compared >= 8, "{compared} rows compared");
    // Never: Locked, deleted, Bob's.
    for (fav, q) in [(false, "dec"), (false, "late"), (false, "b1"), (true, ""), (false, "")] {
        let (a, b, c, _) = new_way(&app, "ann", fav, q).await;
        for s in [a, b, c] {
            assert!(!s.contains(&dec) && !s.contains(&late) && !bobs.iter().any(|b| s.contains(b)), "fav={fav} q={q:?}: {s:?}");
        }
    }
    // Bob's own favourite is his only.
    let (a, _, c, _) = new_way(&app, "bob", true, "").await;
    assert_eq!((a.len(), c.len()), (1, 1));
    assert!(a.contains(&bobs[0]));
    // The stacked RAW rides on its JPEG and is not a row of its own; the month counts of a search sum to its rows.
    let (m, v) = (months(&app, "ann", 0).await, get(&app, &format!("/api/photos?all=1&months=1&tz=0&q={}", enc("p2")), Some("ann"), &[]).await);
    assert_eq!(m.0.iter().map(|x| x.1).sum::<u64>(), 4);
    assert_eq!(v.json["months"], json!([{"m": "2024-03", "n": 1}]), "{}", v.json);
    let cr2 = get(&app, &format!("/api/photos?all=1&ids=1&q={}", enc("cr2")), Some("ann"), &[]).await;
    assert_eq!(cr2.json["total"], 0, "a stacked RAW is no row: {}", cr2.json);
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

/// REVIEW PROBE (r1012 a): a viewer of Ann's Trip (bob, "Can view") and the server owner (ada) search, star and
/// Select all: Ann's Locked picture never shows in any filtered answer; bob never gets Ann's pictures at all.
#[tokio::test]
async fn r1012_viewer_and_owner_never_get_locked_or_private_by_search() {
    use crate::sharing;
    let (app, root) = app_with_pictures("r1012-viewer").await;
    let s = &app.store;
    let full = settled(&app, "ann", 4).await;
    let pic = |name: &str| full.json["photos"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap()["id"].as_str().unwrap().to_string();
    let (dec, early) = (pic("dec.jpg"), pic("early.jpg"));
    let anns: Vec<String> = ids(&full);
    let trip = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Trip").unwrap().0;
    sharing::set(
        s,
        sharing::Item::Folder(&trip),
        &sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() },
    )
    .unwrap();
    // Bob may view Trip: he stars two of Ann's pictures (one about to be Locked).
    for id in [&dec, &early] {
        let g = send(&app, "POST", &format!("/api/files/{id}/star"), Some("bob"), &[], r#"{"on":true}"#).await;
        assert_eq!(g.status, 200, "bob stars a picture he can view: {}", g.json);
    }
    for id in [&dec, &early] {
        assert_eq!(send(&app, "POST", &format!("/api/files/{id}/star"), Some("ada"), &[], r#"{"on":true}"#).await.status, 200);
    }
    let g = send(&app, "POST", "/api/photos/locked/add", Some("ann"), &[], &json!({"files": [dec]}).to_string()).await;
    assert_eq!(g.status, 200, "lock: {}", g.json);
    super::index_tmp_race_tests::synced(&s);
    let mut checked = 0;
    for who in ["bob", "ada"] {
        let _ = read_all(&app, "bob").await;
        let plain: BTreeSet<String> = ids(&get(&app, "/api/photos?all=1&sort=taken&desc=1", Some(who), &[]).await).into_iter().collect();
        for (fav, q) in
            [(false, ""), (true, ""), (false, "jpg"), (false, "dec"), (false, "december 2023"), (false, "2023"), (true, "jpg"), (false, "trip")]
        {
            let (a, b, c, _) = new_way(&app, who, fav, q).await;
            for set in [&a, &b, &c] {
                assert!(!set.contains(&dec), "{who} fav={fav} q={q:?}: the Locked picture shows: {set:?}");
                assert!(set.is_subset(&plain), "{who} fav={fav} q={q:?}: more than the plain list: {set:?} vs {plain:?}");
                if who == "bob" {
                    assert!(!set.iter().any(|i| anns.contains(i)), "bob fav={fav} q={q:?}: Ann's picture in bob's library: {set:?}");
                }
                checked += 1;
            }
        }
    }
    assert!(checked >= 48, "{checked}");
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

/// REVIEW PROBE (r1012 c): a search's months and each month's rows keep the plain timeline's order.
#[tokio::test]
async fn r1012_search_keeps_timeline_order() {
    let (app, root) = app_with_pictures_watched("r1012-order").await;
    settled(&app, "ann", 4).await;
    super::months_tests::put(&app.store, "ann/Trip/other.jpg", &jpeg(&halves(47, 20)), 1_710_072_000 + 86_400);
    super::months_tests::put(&app.store, "ann/Trip/spare.jpg", &jpeg(&halves(48, 20)), 1_702_641_600 + 86_400);
    super::index_tmp_race_tests::synced(&app.store);
    settled(&app, "ann", 6).await;
    let plain = get(&app, "/api/photos?all=1&months=1&tz=0", Some("ann"), &[]).await;
    let pm: Vec<String> = plain.json["months"].as_array().unwrap().iter().map(|m| m["m"].as_str().unwrap().to_string()).collect();
    let mut compared = 0;
    for q in ["jpg", "e", "r", "2024", "p2"] {
        let f = get(&app, &format!("/api/photos?all=1&months=1&tz=0&q={}", enc(q)), Some("ann"), &[]).await;
        let fm: Vec<String> = f.json["months"].as_array().unwrap().iter().map(|m| m["m"].as_str().unwrap().to_string()).collect();
        let want: Vec<String> = pm.iter().filter(|m| fm.contains(m)).cloned().collect();
        assert_eq!(fm, want, "q={q}: month order");
        for m in &fm {
            for desc in ["&desc=1", ""] {
                let a = ids(&get(&app, &format!("/api/photos?all=1&month={m}&tz=0&sort=taken{desc}"), Some("ann"), &[]).await);
                let b = ids(&get(&app, &format!("/api/photos?all=1&month={m}&tz=0&sort=taken{desc}&q={}", enc(q)), Some("ann"), &[]).await);
                let want: Vec<String> = a.iter().filter(|i| b.contains(i)).cloned().collect();
                assert_eq!(b, want, "q={q} month {m}{desc}: row order");
                compared += b.len();
            }
        }
    }
    assert!(compared >= 10, "{compared}");
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}
