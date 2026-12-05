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
    put("ann/Trip/Copy/a2.jpg.xmp", xmp(r#"exif:GPSLatitude="51,30.0N" exif:GPSLongitude="0,7.0W" tiff:Make="Canon" tiff:Model="EOS R5""#).as_bytes());
    put("ann/Trip/b.jpg", &with_exif(&jpeg(&halves(40, 60)), &exif_block(1, "2021:01:01 00:00:00", None)));
    put("ann/Trip/b.jpg.xmp", xmp(r#"exif:DateTimeOriginal="2030-05-06T07:08:09+02:00" exif:GPSLatitude="48.8566" exif:GPSLongitude="2.3522""#).as_bytes());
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
    assert_eq!(find(&g, "a2.jpg")["taken"], "2024-07-14T18:30:05", "the file's date where the sidecar has none");
    assert!((find(&g, "a2.jpg")["gps"]["lon"].as_f64().unwrap() + 7.0 / 60.0).abs() < 1e-9, "{}", g.json);

    // Info: the sidecar's date (with its zone), place and camera.
    let i = get(&app, &format!("/api/photos/info/{}", ids["ann/Trip/b.jpg"]), Some("ann"), &[]).await;
    assert_eq!((i.json["exif"]["taken"].as_str(), i.json["exif"]["zone"].as_str()), (Some("2030-05-06T07:08:09+02:00"), Some("+02:00")), "{}", i.json);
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
    let g = until(&app, "the broken sidecar didn't fall back", |g| find(g, "b.jpg")["taken"] == "2021-01-01T00:00:00").await;
    assert!(find(&g, "b.jpg")["gps"].is_null(), "{}", g.json);
    let i = get(&app, &format!("/api/photos/info/{}", ids["ann/Trip/b.jpg"]), Some("ann"), &[]).await;
    assert_eq!(i.json["exif"]["taken"].as_str(), Some("2021-01-01T00:00:00"), "{}", i.json);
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
}
