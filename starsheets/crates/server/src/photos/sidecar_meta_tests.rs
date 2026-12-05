//! Card 260 slice 1: the date taken and place in a picture's XMP sidecar come first, everywhere
//! the server uses them (index, Info, timeline, Places, Duplicates); a changed sidecar is read
//! again; a broken one leaves the file's own.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

fn xmp(attrs: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:tiff="http://ns.adobe.com/tiff/1.0/" {attrs}/></rdf:RDF></x:xmpmeta>"#
    )
}

async fn listing(app: &Shared) -> Got {
    get(app, "/api/photos?folder=ann/Trip&sub=1", Some("ann"), &[]).await
}

fn find<'a>(g: &'a Got, name: &str) -> &'a Value {
    g.json["photos"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap_or_else(|| panic!("{name} not listed: {}", g.json))
}

/// Waits until `ok` holds for the folder's listing.
async fn until(app: &Shared, what: &str, ok: impl Fn(&Got) -> bool) -> Got {
    let t = Instant::now();
    loop {
        let g = listing(app).await;
        if g.json["photos"].as_array().is_some_and(|p| p.len() == 3 && p.iter().all(|p| p["state"] == "ready")) && ok(&g) {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "{what}: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn the_sidecar_date_and_place_come_first() {
    let root = tmp("sidecar-meta");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    };
    // a.jpg: taken 2024, no place. Its exact copy Copy/a2.jpg has a sidecar adding a place and
    // camera. b.jpg: taken 2021 (sorts first), its sidecar says 2030 and Paris (sorts last).
    let a = with_exif(&jpeg(&halves(60, 40)), &exif_block(1, "2024:07:14 18:30:05", None));
    put("ann/Trip/a.jpg", &a);
    put("ann/Trip/Copy/a2.jpg", &a);
    put(
        "ann/Trip/Copy/a2.jpg.xmp",
        xmp(r#"exif:GPSLatitude="51,30.0N" exif:GPSLongitude="0,7.0W" tiff:Make="Canon" tiff:Model="EOS R5""#).as_bytes(),
    );
    put("ann/Trip/b.jpg", &with_exif(&jpeg(&halves(40, 60)), &exif_block(1, "2021:01:01 00:00:00", None)));
    put(
        "ann/Trip/b.jpg.xmp",
        xmp(r#"exif:DateTimeOriginal="2030-05-06T07:08:09+02:00" exif:GPSLatitude="48.8566" exif:GPSLongitude="2.3522""#).as_bytes(),
    );
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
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

    // The timeline: b by its sidecar date (after a), with the sidecar's zone kept.
    let g = until(&app, "never read", |_| true).await;
    let names: Vec<&str> = g.json["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names.last(), Some(&"b.jpg"), "sorted by the sidecar's date: {}", g.json);
    assert_eq!(find(&g, "b.jpg")["taken"], "2030-05-06T07:08:09+02:00");
    assert!((find(&g, "b.jpg")["gps"]["lat"].as_f64().unwrap() - 48.8566).abs() < 1e-9, "{}", g.json);
    // The copy's sidecar never leaks into the original (same content, read once).
    assert!(find(&g, "a.jpg")["gps"].is_null(), "{}", g.json);
    assert_eq!(find(&g, "a2.jpg")["taken"], "2024-07-14T18:30:05+01:00", "the file's date where the sidecar has none");
    assert!((find(&g, "a2.jpg")["gps"]["lon"].as_f64().unwrap() + 7.0 / 60.0).abs() < 1e-9, "{}", g.json);

    // Info: the sidecar's date (with its zone), place and camera.
    let i = get(&app, &format!("/api/photos/info/{}", ids["ann/Trip/b.jpg"]), Some("ann"), &[]).await;
    assert_eq!(
        (i.json["exif"]["taken"].as_str(), i.json["exif"]["zone"].as_str()),
        (Some("2030-05-06T07:08:09+02:00"), Some("+02:00")),
        "{}",
        i.json
    );
    assert_eq!(i.json["exif"]["lat"].as_f64(), Some(48.8566));
    let i = get(&app, &format!("/api/photos/info/{}", ids["ann/Trip/Copy/a2.jpg"]), Some("ann"), &[]).await;
    assert_eq!((i.json["exif"]["make"].as_str(), i.json["exif"]["model"].as_str()), (Some("Canon"), Some("EOS R5")), "{}", i.json);

    // Places: both sidecar places (Paris from b, London from the copy).
    let p = get(&app, "/api/photos/places", Some("ann"), &[]).await;
    assert_eq!(p.json["places"].as_array().map(Vec::len), Some(2), "{}", p.json);

    // Duplicates: a and its copy are one group, each with its own details.
    let d = get(&app, "/api/photos/duplicates?folder=ann/Trip", Some("ann"), &[]).await;
    let groups = d.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", d.json);
    let photos = groups[0]["photos"].as_array().unwrap();
    let copy = photos.iter().find(|p| p["name"] == "a2.jpg").unwrap();
    let orig = photos.iter().find(|p| p["name"] == "a.jpg").unwrap();
    assert!(copy["gps"].is_object() && orig["gps"].is_null(), "{}", d.json);

    // A changed sidecar is read again; a broken one leaves the file's own date and no place.
    let svc = service(&app.store).unwrap();
    std::fs::write(app.store.full("ann/Trip/b.jpg.xmp"), xmp(r#"exif:DateTimeOriginal="2019-03-04T05:06:07""#)).unwrap();
    svc.scan(&[("ann/Trip".into(), true)]);
    let g = until(&app, "the changed sidecar wasn't read again", |g| find(g, "b.jpg")["taken"] == "2019-03-04T05:06:07").await;
    assert!(find(&g, "b.jpg")["gps"].is_null(), "the place left the sidecar: {}", g.json);
    assert_eq!(g.json["photos"][0]["name"], "b.jpg", "now sorted first: {}", g.json);
    std::fs::write(app.store.full("ann/Trip/b.jpg.xmp"), b"<x:xmpmeta broken").unwrap();
    svc.scan(&[("ann/Trip".into(), true)]);
    let g = until(&app, "the broken sidecar didn't fall back", |g| find(g, "b.jpg")["taken"] == "2021-01-01T00:00:00+01:00").await;
    assert!(find(&g, "b.jpg")["gps"].is_null(), "{}", g.json);
    let i = get(&app, &format!("/api/photos/info/{}", ids["ann/Trip/b.jpg"]), Some("ann"), &[]).await;
    assert_eq!(i.json["exif"]["taken"].as_str(), Some("2021-01-01T00:00:00+01:00"), "{}", i.json);
}

/// An index from before card 260 (no `own` column, sidecar stamps kept) steps up and reads the
/// sidecars again.
#[test]
fn the_index_steps_up_and_forgets_sidecar_stamps() {
    let db = tmp("sidecar-meta-ix").join("ix.db");
    let ix = index::Index::open(&db).unwrap();
    assert!(ix.found("ann/a.jpg", 10, 1, "image/jpeg", true).unwrap());
    let own = decode::Meta { taken: Some("2020-01-01T00:00:00".into()), ..Default::default() };
    let over = sidecar_meta::Over { lat: Some(1.0), lon: Some(2.0), ..Default::default() };
    let side = index::Side { stat: Some("s1".into()), over: over.clone(), ..Default::default() };
    assert!(ix.done("ann/a.jpg", 10, 1, "h1", &own, "r1", &side).unwrap());
    let r = ix.get("ann/a.jpg").unwrap().unwrap();
    assert_eq!((r.meta.lat, r.meta.taken.as_deref()), (Some(1.0), Some("2020-01-01T00:00:00")));
    assert_eq!(ix.meta_of_hash("h1").unwrap().unwrap().lat, None, "the file's own, for another copy");
    // The sidecar emptied through the edits API: back to the file's own.
    ix.sidecar_meta("ann/a.jpg", &sidecar_meta::Over::default()).unwrap();
    assert_eq!(ix.get("ann/a.jpg").unwrap().unwrap().meta.lat, None);
    ix.conn().execute_batch("ALTER TABLE photos DROP COLUMN own; PRAGMA user_version = 13;").unwrap();
    drop(ix);
    let ix = index::Index::open(&db).unwrap();
    let r = ix.get("ann/a.jpg").unwrap().unwrap();
    assert_eq!((r.side, r.meta.taken.as_deref()), (None, Some("2020-01-01T00:00:00")), "stamp forgotten, details kept");
    // Stepped down by hand with the new column still there: the step runs again, nothing lost.
    ix.conn().execute_batch("PRAGMA user_version = 13;").unwrap();
    drop(ix);
    let ix = index::Index::open(&db).unwrap();
    let v: i32 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, index::SCHEMA);
    assert_eq!(ix.get("ann/a.jpg").unwrap().unwrap().meta.taken.as_deref(), Some("2020-01-01T00:00:00"));
}

/// What the step up to schema 14 costs after deploy: every picture with a sidecar is read again
/// once, through the normal queue (low-priority workers), without hashing or decoding the image
/// (its hash and thumbnails stand). Not part of the normal run; numbers for the PR:
/// PERF260=20000 cargo test --release -p starsheets-server perf260 -- --ignored --nocapture --test-threads=1
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn perf260() {
    let n: usize = std::env::var("PERF260").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let root = tmp(&format!("perf260-{n}"));
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let pic = jpeg(&halves(60, 40));
    std::fs::create_dir_all(s.full("ann/Trip/x").parent().unwrap()).unwrap();
    for i in 0..n {
        std::fs::write(s.full(&format!("ann/Trip/p{i:06}.jpg")), &pic).unwrap();
        // Half have a sidecar (the other half must not be read again).
        if i % 2 == 0 {
            std::fs::write(s.full(&format!("ann/Trip/p{i:06}.jpg.xmp")), xmp(r#"exif:DateTimeOriginal="2030-05-06T07:08:09""#)).unwrap();
        }
    }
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
    let svc = service(&app.store).unwrap();
    let count = |sql: &str| -> i64 { svc.db().conn().query_row(sql, [], |r| r.get(0)).unwrap() };
    let t = Instant::now();
    while count("SELECT count(*) FROM photos WHERE state = 1") < n as i64 {
        assert!(t.elapsed() < Duration::from_secs(3600), "first read never finished");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    println!("PERF260 n={n} first_read_s={:.1}", t.elapsed().as_secs_f64());
    // What the step up does to an index from before card 260.
    svc.db().conn().execute_batch("UPDATE photos SET side = NULL WHERE side IS NOT NULL").unwrap();
    let indexed_at = count("SELECT max(indexed_at) FROM photos");
    let t = Instant::now();
    svc.scan(&[("ann/Trip".into(), true)]);
    let scan_s = t.elapsed().as_secs_f64();
    let mut page_ms = 0.0f64;
    let mut sidecar_rows;
    loop {
        // The Photos page stays usable meanwhile (every picture listed, none hidden).
        let p = Instant::now();
        let g = get(&app, "/api/photos?folder=ann/Trip&sub=1", Some("ann"), &[]).await;
        page_ms = page_ms.max(p.elapsed().as_secs_f64() * 1e3);
        assert_eq!(g.json["photos"].as_array().map(Vec::len), Some(n), "pictures hidden during the re-read");
        sidecar_rows = count("SELECT count(*) FROM photos WHERE side IS NOT NULL");
        if sidecar_rows as usize >= n.div_ceil(2) {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(3600), "re-read never finished: {sidecar_rows}");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let reread_s = t.elapsed().as_secs_f64();
    let touched = count(&format!("SELECT count(*) FROM photos WHERE indexed_at >= {indexed_at} AND side IS NULL"));
    println!(
        "PERF260 n={n} sidecars={sidecar_rows} scan_s={scan_s:.2} reread_s={reread_s:.1} per_sidecar_ms={:.2} worst_page_ms={page_ms:.0} no_sidecar_rows_redone<={touched}",
        reread_s * 1e3 / sidecar_rows.max(1) as f64
    );
    assert_eq!(count("SELECT count(*) FROM photos WHERE taken = '2030-05-06T07:08:09'"), sidecar_rows, "every sidecar's date applied");
}
