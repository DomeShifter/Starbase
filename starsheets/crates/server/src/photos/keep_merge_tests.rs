//! Card 260 slice 2: Duplicates Keep adds the best details to the kept copy's sidecar (fill
//! gaps; when copies differ the oldest / most complete value; a choice wins; privacy), and Undo
//! takes back only what still holds our value.

use super::http::{Got, get, send};
use super::*;
use crate::photos::keep_merge::{self, Details, Dup, Field, plan};
use crate::photos::sidecar::{self, Info, Merged};
use crate::{Shared, auth, sharing};
use serde_json::Value;

fn copy(id: &str, folder: &str, d: Details) -> Dup {
    Dup { id: id.into(), folder: folder.into(), d }
}

fn none() -> HashMap<Field, String> {
    HashMap::new()
}

fn fields(p: &keep_merge::Plan) -> Vec<Field> {
    p.added.iter().map(|a| a.field).collect()
}

#[test]
fn missing_details_are_filled_from_the_other_copies() {
    let kept = copy("k", "ann/Trip", Details { title: "Beach".into(), ..Details::default() });
    let a = copy(
        "a",
        "ann/Old",
        Details {
            taken: Some("2019-06-01T10:00:00".into()),
            make: Some("Canon".into()),
            model: Some("EOS R5".into()),
            caption: "Sunset at the pier".into(),
            labels: vec!["sea".into(), "Sun".into()],
            ..Details::default()
        },
    );
    let b = copy("b", "ann/Phone", Details { lat: Some(51.5), lon: Some(-0.12), labels: vec!["sun".into(), "pier".into()], ..Details::default() });
    let p = plan(&kept, &[a, b], &none());
    assert_eq!(fields(&p), [Field::Date, Field::Place, Field::Camera, Field::Caption, Field::Labels]);
    assert_eq!(p.new.title, "Beach", "a value the kept copy has stays");
    assert_eq!(p.new.taken.as_deref(), Some("2019-06-01T10:00:00"));
    assert_eq!((p.new.lat, p.new.lon), (Some(51.5), Some(-0.12)));
    assert_eq!(p.new.labels, ["sea", "Sun", "pier"], "labels joined without case repeats");
    assert_eq!(p.added.iter().find(|a| a.field == Field::Place).unwrap().from, "ann/Phone");
    assert!(p.added.iter().all(|a| !a.replaced));
    assert_eq!(keep_merge::say(&p.added), "Added date taken, place, camera, caption and 3 labels");
}

#[test]
fn when_copies_differ_the_oldest_or_most_complete_value_is_picked() {
    let kept = copy(
        "k",
        "f",
        Details {
            taken: Some("2021-01-01T12:00:00+00:00".into()),
            lat: Some(48.8566),
            lon: Some(2.3522),
            make: Some("Canon".into()),
            title: "Hi".into(),
            ..Details::default()
        },
    );
    let a = copy(
        "a",
        "g",
        Details {
            taken: Some("2020-05-05T09:00:00".into()),
            lat: Some(48.8566123),
            lon: Some(2.3522456),
            alt: Some(35.0),
            make: Some("Canon".into()),
            model: Some("EOS R5".into()),
            title: "Hello there".into(),
            ..Details::default()
        },
    );
    let p = plan(&kept, &[a], &none());
    assert_eq!(fields(&p), [Field::Date, Field::Camera, Field::Title], "places 50 m apart or less are the same place");
    assert!(p.added.iter().all(|a| a.replaced));
    assert_eq!(p.new.taken.as_deref(), Some("2020-05-05T09:00:00"), "earliest real taken date");
    assert_eq!(p.new.model.as_deref(), Some("EOS R5"), "make + model over make only");
    assert_eq!(p.new.title, "Hello there", "longest title");
    // A place far away and more precise (altitude) replaces the kept copy's.
    let far = copy("c", "h", Details { lat: Some(51.5), lon: Some(-0.1), alt: Some(10.0), ..Details::default() });
    let p = plan(&kept, &[far], &none());
    assert_eq!((fields(&p), p.new.alt), (vec![Field::Place], Some(10.0)));
    // A less precise place far away doesn't.
    let rough = copy("d", "h", Details { lat: Some(51.0), lon: Some(-1.0), ..Details::default() });
    assert!(plan(&kept, &[rough], &none()).added.is_empty());
}

#[test]
fn the_same_moment_is_not_a_difference_but_its_zone_is_added() {
    let kept = copy("k", "f", Details { taken: Some("2021-01-01T12:00:00".into()), ..Details::default() });
    let a = copy("a", "g", Details { taken: Some("2021-01-01T12:00:00+01:00".into()), ..Details::default() });
    let p = plan(&kept, &[a], &none());
    assert_eq!(p.new.taken.as_deref(), Some("2021-01-01T12:00:00+01:00"));
    // Equal instants in other zones: nothing to do.
    let kept = copy("k", "f", Details { taken: Some("2021-01-01T12:00:00+00:00".into()), ..Details::default() });
    let b = copy("b", "g", Details { taken: Some("2021-01-01T13:00:00+01:00".into()), ..Details::default() });
    assert!(plan(&kept, &[b], &none()).added.is_empty());
    assert!(keep_merge::same_moment("2021-01-01T12:00:00+00:00", "2021-01-01T13:00:00+01:00"));
    assert!(!keep_merge::same_moment("2021-01-01T12:00:00+00:00", "2021-01-01T12:00:00+01:00"));
}

#[test]
fn ties_go_to_the_best_ranked_copy_and_a_choice_wins() {
    let kept = copy("k", "f", Details::default());
    let a = copy("a", "first", Details { caption: "abc".into(), make: Some("A".into()), model: Some("1".into()), ..Details::default() });
    let b = copy("b", "second", Details { caption: "xyz".into(), make: Some("B".into()), model: Some("2".into()), ..Details::default() });
    let p = plan(&kept, &[a.clone(), b.clone()], &none());
    assert_eq!((p.new.caption.as_str(), p.new.make.as_deref()), ("abc", Some("A")));
    let choose = HashMap::from([(Field::Caption, "b".to_string()), (Field::Camera, "b".to_string())]);
    let p = plan(&kept, &[a, b], &choose);
    assert_eq!((p.new.caption.as_str(), p.new.make.as_deref()), ("xyz", Some("B")));
    // Choosing the kept copy's own value keeps it.
    let kept = copy("k", "f", Details { taken: Some("2022-01-01T00:00:00".into()), ..Details::default() });
    let old = copy("o", "g", Details { taken: Some("2001-01-01T00:00:00".into()), ..Details::default() });
    assert!(plan(&kept, &[old], &HashMap::from([(Field::Date, "k".to_string())])).added.is_empty());
}

#[test]
fn a_missing_place_is_always_added_unchosen() {
    // James 2026-12-12: "Copy the location." No privacy exception for shared folders.
    let kept = copy("k", "ann/Shared", Details::default());
    let a = copy("a", "ann/Old", Details { lat: Some(51.5), lon: Some(-0.12), caption: "c".into(), ..Details::default() });
    let p = plan(&kept, std::slice::from_ref(&a), &none());
    assert_eq!(fields(&p), vec![Field::Place, Field::Caption]);
}

const OTHER: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="4" exif:DateTimeOriginal="2023-03-03T03:03:03"/></rdf:RDF></x:xmpmeta>"#;

#[test]
fn the_sidecar_is_merged_and_undo_puts_back_what_was_there() {
    let kept = copy("k", "f", Details { taken: Some("2023-03-03T03:03:03".into()), labels: vec!["mine".into()], ..Details::default() });
    let a = copy(
        "a",
        "ann/Old",
        Details {
            taken: Some("2020-02-02T02:02:02+01:00".into()),
            lat: Some(-33.8688),
            lon: Some(151.2093),
            alt: Some(-3.5),
            make: Some("Canon".into()),
            model: Some("EOS".into()),
            title: "T".into(),
            labels: vec!["x".into()],
            ..Details::default()
        },
    );
    let p = plan(&kept, &[a], &none());
    let out = keep_merge::keep_bytes(Some(OTHER.as_bytes()), &p, "k1").unwrap().unwrap();
    let text = String::from_utf8(out.clone()).unwrap();
    assert!(text.contains(r#"xmp:Rating="4""#), "others' fields kept: {text}");
    let over = sidecar_meta::read(&out);
    assert_eq!(over.taken.as_deref(), Some("2020-02-02T02:02:02+01:00"));
    assert!((over.lat.unwrap() + 33.8688).abs() < 1e-6 && (over.lon.unwrap() - 151.2093).abs() < 1e-6, "{over:?}");
    assert_eq!((over.alt, over.make.as_deref()), (Some(-3.5), Some("Canon")));
    let info = sidecar::read_info(&out);
    assert_eq!((info.title.as_str(), info.labels.clone()), ("T", vec!["mine".to_string(), "x".to_string()]));
    assert_eq!(keep_merge::records(Some(&out)).len(), 1);
    // Another Keep's id (or none) takes nothing out.
    assert!(keep_merge::undo_bytes(Some(&out), "k9").unwrap().is_none());
    assert!(keep_merge::undo_bytes(Some(&out), "").unwrap().is_none());
    assert_eq!(keep_merge::added_for_info(Some(&out))["place"]["from"], "ann/Old");
    // Undo: back to the other app's date, no place, camera, title or record; its rating stays.
    let (back, restored, left) = keep_merge::undo_bytes(Some(&out), "k1").unwrap().unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(restored.len(), 5);
    let back = back.unwrap();
    assert_eq!(sidecar_meta::read(&back), sidecar_meta::read(OTHER.as_bytes()));
    assert_eq!(sidecar::read_info(&back), Info { labels: vec![], ..Info::default() });
    assert!(keep_merge::records(Some(&back)).is_empty());
    assert!(String::from_utf8(back).unwrap().contains(r#"xmp:Rating="4""#));
    // Nothing more to undo.
    assert!(keep_merge::undo_bytes(Some(OTHER.as_bytes()), "k1").unwrap().is_none());
}

#[test]
fn undo_leaves_a_detail_someone_changed_since() {
    let kept = copy("k", "f", Details::default());
    let a = copy("a", "g", Details { title: "Ours".into(), make: Some("Nikon".into()), ..Details::default() });
    let p = plan(&kept, &[a], &none());
    let out = keep_merge::keep_bytes(None, &p, "k2").unwrap().unwrap();
    let mut info = sidecar::read_info(&out);
    info.title = "Theirs".into();
    let Merged::Write(changed) = sidecar::merge_info(Some(&out), &info).unwrap() else { panic!() };
    let (back, restored, left) = keep_merge::undo_bytes(Some(&changed), "k2").unwrap().unwrap();
    assert_eq!((restored, left), (vec![Field::Camera], vec![Field::Title]));
    let back = back.unwrap();
    assert_eq!(sidecar::read_info(&back).title, "Theirs");
    assert_eq!(sidecar_meta::read(&back).make, None);
}

async fn keep(app: &Shared, body: serde_json::Value) -> Got {
    send(app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body.to_string()).await
}

#[tokio::test]
async fn keep_and_undo_through_the_route() {
    let root = tmp("keep-merge");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    };
    // a.jpg (kept): no details. Old/a.jpg: taken 2019 in its EXIF, a caption. Phone/a.jpg: a
    // place and camera in its sidecar, a later date. Its rating is 0: a rated copy is never binned
    // (review 5; lookalike_keep_leaves_rated_copies covers that), so this one must be unrated.
    let pic = jpeg(&halves(60, 40));
    put("ann/Trip/a.jpg", &pic);
    put("ann/Old/a.jpg", &with_exif(&pic, &exif_block(1, "2019:07:14 18:30:05", None)));
    let info = sidecar::Info { caption: "At the pier".into(), labels: vec!["sea".into()], ..Info::default() };
    let Merged::Write(side) = sidecar::merge_info(None, &info).unwrap() else { panic!() };
    put("ann/Old/a.jpg.xmp", &side);
    put(
        "ann/Phone/a.jpg.xmp",
        OTHER
            .replace("xmp:Rating", r#"exif:GPSLatitude="51,30.0N" exif:GPSLongitude="0,7.0W" tiff:Make="Canon" tiff:Model="EOS R5" xmp:Rating"#)
            .replace("xmlns:xmp=", r#"xmlns:tiff="http://ns.adobe.com/tiff/1.0/" xmlns:xmp="#)
            .replace(r#"xmp:Rating="4""#, r#"xmp:Rating="0""#)
            .as_bytes(),
    );
    // Card 319 2b-a2: Phone's bytes differ from Trip's (a later EXIF date), so it is a look-alike
    // version of its own: a byte-identical copy folds behind one version, and Keep (with the page's
    // stamp) keeps a version the page listed.
    put("ann/Phone/a.jpg", &with_exif(&pic, &exif_block(1, "2021:03:02 09:00:00", None)));
    put("bob/Mine/a.jpg", &pic);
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
    let (k, old, phone) = (&ids["ann/Trip/a.jpg"], &ids["ann/Old/a.jpg"], &ids["ann/Phone/a.jpg"]);
    assert_eq!(send(&app, "POST", "/api/photos/duplicates/keep", None, &[], "{}").await.status, 401);
    // A copy the person can only view can't be binned: refused, nothing written or binned.
    let old_folder = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Old").unwrap().0;
    sharing::set(
        &app.store,
        sharing::Item::Folder(&old_folder),
        &sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() },
    )
    .unwrap();
    let mine = &ids["bob/Mine/a.jpg"];
    let g = send(&app, "POST", "/api/photos/duplicates/keep", Some("bob"), &[], &json!({"keep": mine, "others": [old]}).to_string()).await;
    // Card 319 S8: the old body is refused up front now (a view-only copy is judged by the v3 Keep).
    assert_eq!((g.status, g.json["reload"].clone()), (409, json!(true)), "{}", g.json);
    assert!(!root.join("bob/Mine/a.jpg.xmp").exists(), "a refused bin writes nothing");
    assert!(root.join("ann/Old/a.jpg").exists(), "and bins nothing");
    // Preview (slice 3): what Keep would add and each copy's details, written nowhere.
    let pv = send(&app, "POST", "/api/photos/duplicates/preview", Some("ann"), &[], &json!({"keep": k, "others": [old, phone]}).to_string()).await;
    assert_eq!(pv.status, 200, "{}", pv.json);
    assert_eq!(pv.json["say"], "Added date taken, place, camera, caption and 1 label", "{}", pv.json);
    assert_eq!((pv.json["writable"].as_bool(), pv.json["copies"].as_array().map(Vec::len)), (Some(true), Some(3)), "{}", pv.json);
    assert_eq!(pv.json["new"]["caption"], "At the pier");
    assert_eq!(pv.json["copies"][1]["d"]["taken"], "2019-07-14T18:30:05+01:00", "{}", pv.json);
    // Choosing a copy that has no caption falls back to the automatic pick (as Keep does).
    let pv2 = send(
        &app,
        "POST",
        "/api/photos/duplicates/preview",
        Some("ann"),
        &[],
        &json!({"keep": k, "others": [old, phone], "choose": {"caption": phone}}).to_string(),
    )
    .await;
    assert_eq!(pv2.json["new"]["caption"], "At the pier", "{}", pv2.json);
    assert!(!root.join("ann/Trip/a.jpg.xmp").exists(), "a preview writes nothing");
    // bob, keeping his own copy with ann's view-only copy: the copy is left out, nothing to add.
    let pb = send(&app, "POST", "/api/photos/duplicates/preview", Some("bob"), &[], &json!({"keep": mine, "others": [old]}).to_string()).await;
    assert_eq!((pb.status, pb.json["copies"].as_array().map(Vec::len), pb.json["say"].as_str()), (200, Some(1), Some("")), "{}", pb.json);
    // Card 319 S0: `all` describes EVERY named copy (ticked in `others`, unticked in `also`), so the
    // page's "same on every copy" line cannot ignore an unticked copy that differs.
    let body = json!({"keep": k, "others": [old], "also": [phone]}).to_string();
    let pa = send(&app, "POST", "/api/photos/duplicates/preview", Some("ann"), &[], &body).await;
    assert_eq!((pa.status, pa.json["all"].as_array().map(Vec::len), pa.json["unread"].as_u64()), (200, Some(3), Some(0)), "{}", pa.json);
    assert_eq!(pa.json["copies"].as_array().map(Vec::len), Some(2), "the plan still reads only the ticked copies: {}", pa.json);
    assert_eq!(pa.json["all"][0]["id"], k.as_str(), "{}", pa.json);
    assert_eq!(pa.json["all"][1]["d"]["taken"], "2019-07-14T18:30:05+01:00", "{}", pa.json);
    assert_eq!(pa.json["all"][2]["d"]["make"], "Canon", "the unticked copy's camera is reported: {}", pa.json);
    // The three copies' cameras differ (none / EOS R6 2 / EOS R5), so no "same on every copy" claim holds.
    let models: Vec<&Value> = (0..3).map(|i| &pa.json["all"][i]["d"]["model"]).collect();
    assert_eq!(models, [&Value::Null, &json!("EOS R6 2"), &json!("EOS R5")], "copies differ: {}", pa.json);
    // bob cannot read ann/Phone (no share): it is counted as unread and none of its details are sent.
    let body = json!({"keep": mine, "others": [old], "also": [phone]}).to_string();
    let pu = send(&app, "POST", "/api/photos/duplicates/preview", Some("bob"), &[], &body).await;
    assert_eq!((pu.status, pu.json["all"].as_array().map(Vec::len), pu.json["unread"].as_u64()), (200, Some(2), Some(1)), "{}", pu.json);
    let raw = pu.json.to_string();
    // ann/Old is shared with bob (View), so its "Canon EOS R6 2" may show; only Phone's own details may not.
    assert!(!raw.contains("EOS R5") && !raw.contains("London") && !raw.contains("ann/Phone") && !raw.contains(phone.as_str()), "leak: {raw}");
    super::dups_keep_tests::saved_pairs(&app, "ann/Trip/a.jpg", &["ann/Old/a.jpg", "ann/Phone/a.jpg"]).await;
    // Card 319 2b-a2: Look-alikes groups are stars around the best copy (lookalike_route::stars), so
    // every two of the three are paired, as the checker pairs three copies of one picture. With only
    // Trip's two pairs, the page left out whichever copy was not paired with the best, and the
    // stamped Keep that named it was refused as "This group changed".
    super::dups_keep_tests::saved_pairs(&app, "ann/Old/a.jpg", &["ann/Phone/a.jpg"]).await;
    // Card 319 2b-a2: Keep sends the page's stamp, as the app does.
    let st = super::lookalike_route_tests::stamp_for(&app, "ann", k).await;
    // The old body, stamped: refused with a reload, nothing written, nothing binned (card 319 S8).
    let g = keep(&app, json!({"keep": k, "others": [old, phone], "lookalike": st})).await;
    assert_eq!((g.status, g.json["error"].clone()), (409, json!(super::lookalike_keep::RELOAD)), "{}", g.json);
    assert!(!root.join("ann/Trip/a.jpg.xmp").exists());
    assert!(root.join("ann/Old/a.jpg").exists() && root.join("ann/Phone/a.jpg").exists());
    let g = keep(&app, super::lookalike_route_tests::v3(json!({"others": [old, phone], "chosen": [old, phone], "lookalike": st}))).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(g.json["say"], "Moved to the kept copy: date taken, place, camera, caption, 1 label.", "{}", g.json);
    let side = std::fs::read(root.join("ann/Trip/a.jpg.xmp")).unwrap();
    // v3 (card 319 S5a, rule 8) picks which copy's date moves; that rule has its own tests (lookalike_keep_moves_tests).
    assert!(sidecar_meta::read(&side).taken.is_some(), "a taken date moved onto the kept copy");
    assert_eq!(sidecar::read_info(&side).caption, "At the pier");
    // James 6 Dec: a copy with labels is binned like any other, its labels merged into the kept photo first.
    assert_eq!(sidecar::read_info(&side).labels, ["sea"], "the labelled copy's labels are on the kept photo");
    assert_eq!(std::fs::read(root.join("ann/Trip/a.jpg")).unwrap(), pic, "the picture itself is never written");
    // Keep binned exactly the other copies (sidecars go with them), never the kept one.
    let binned = g.json["binned"].as_array().unwrap();
    let mut gone: Vec<&str> = binned.iter().map(|b| b["original"].as_str().unwrap()).collect();
    gone.sort();
    assert_eq!(gone, vec!["ann/Old/a.jpg", "ann/Phone/a.jpg"], "{}", g.json);
    assert_eq!(g.json["not_binned"], json!([]));
    assert!(!root.join("ann/Old/a.jpg").exists() && !root.join("ann/Phone/a.jpg").exists());
    assert!(root.join("ann/Trip/a.jpg").exists());
    let info = get(&app, &format!("/api/photos/info/{k}"), Some("ann"), &[]).await;
    assert_eq!(info.json["details_added"]["place"]["from"], "ann/Phone", "{}", info.json);
    // Keeping again (as after a crash before the bin): nothing more to add, nothing to bin.
    // Undo with a stale etag (James 6 Dec, data review): every binned copy still comes back, the
    // kept copy's sidecar is not overwritten (the added details stay), and the answer says so.
    let undo = |etag: &Value, g: &Got| json!({"keep": k, "etag": etag, "keep_id": g.json["keep_id"], "binned": g.json["binned"]}).to_string();
    assert_eq!(g.json["keep_id"].as_str().map(str::len), Some(32), "a Keep that wrote details returns its id: {}", g.json);
    let side_before = std::fs::read(root.join("ann/Trip/a.jpg.xmp")).unwrap();
    let su = send(&app, "POST", "/api/photos/duplicates/undo", Some("ann"), &[], &undo(&json!("x"), &g)).await;
    assert_eq!(su.status, 200, "{}", su.json);
    assert_eq!((su.json["unbinned"].as_array().map(Vec::len), &su.json["not_unbinned"]), (Some(2), &json!([])), "{}", su.json);
    assert!(root.join("ann/Old/a.jpg").exists() && root.join("ann/Phone/a.jpg").exists(), "every copy is back");
    assert!(root.join("ann/Old/a.jpg.xmp").exists(), "with its own sidecar");
    assert_eq!(std::fs::read(root.join("ann/Trip/a.jpg.xmp")).unwrap(), side_before, "the kept copy's sidecar was not touched");
    assert_eq!((&su.json["restored"], &su.json["left"]), (&json!([]), &json!([])), "{}", su.json);
    let say = su.json["say"].as_str().unwrap_or("");
    assert!(say.contains("details added to it were left"), "the answer says what was skipped: {say}");
    // Keep B again (the copies are back): the details are there already, so B adds nothing and gets
    // no id. Its Undo brings the copies back and leaves Keep A's details (data review 3: Undo used
    // to pop the newest record, which was A's).
    let g1 = g;
    let st = super::lookalike_route_tests::stamp_for(&app, "ann", k).await;
    let g = keep(&app, super::lookalike_route_tests::v3(json!({"others": [old, phone], "chosen": [old, phone], "lookalike": st}))).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!((&g.json["say"], &g.json["keep_id"]), (&json!(""), &Value::Null), "nothing left to move: {}", g.json);
    assert!(!root.join("ann/Old/a.jpg").exists() && !root.join("ann/Phone/a.jpg").exists());
    let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("ann"), &[], &undo(&g.json["etag"], &g)).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!((&u.json["restored"], &u.json["say"]), (&json!([]), &json!("")), "{}", u.json);
    assert_eq!((u.json["unbinned"].as_array().map(Vec::len), &u.json["not_unbinned"]), (Some(2), &json!([])), "{}", u.json);
    assert!(root.join("ann/Old/a.jpg").exists() && root.join("ann/Phone/a.jpg").exists(), "the copies are back where they were");
    assert!(root.join("ann/Old/a.jpg.xmp").exists(), "with their own sidecars");
    let old_side = std::fs::read(root.join("ann/Old/a.jpg.xmp")).unwrap();
    assert_eq!(sidecar::read_info(&old_side).labels, ["sea"], "the restored labelled copy has its labels again");
    assert_eq!(std::fs::read(root.join("ann/Trip/a.jpg.xmp")).unwrap(), side_before, "Keep A's details stay");
    // A made-up id takes nothing out; Keep A's own id (its newest record) does.
    let etag = |b: &[u8]| json!(sidecar::etag(Some(b)));
    let fake = json!({"keep": k, "etag": etag(&side_before), "keep_id": "0".repeat(32), "binned": []}).to_string();
    let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("ann"), &[], &fake).await;
    assert_eq!((u.status, &u.json["restored"]), (200, &json!([])), "{}", u.json);
    assert_eq!(std::fs::read(root.join("ann/Trip/a.jpg.xmp")).unwrap(), side_before, "a wrong id writes nothing");
    let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("ann"), &[], &undo(&etag(&side_before), &g1)).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(!u.json["restored"].as_array().unwrap().is_empty(), "{}", u.json);
    assert!(!root.join("ann/Trip/a.jpg.xmp").exists(), "nothing of ours left: the sidecar goes");
}

/// The group count of una's whole library in Duplicates. Its own user: Look-alikes stamps are kept
/// per user name for the whole process (last 2 answers), so polling as "ann" here evicted
/// keep_and_undo_through_the_route's stamp when the two ran in parallel (card 319 2b-a2).
async fn groups(app: &Shared) -> usize {
    let g = get(app, "/api/photos/lookalikes?folder=una", Some("una"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    g.json["groups"].as_array().map_or(0, Vec::len)
}

#[tokio::test]
async fn after_undo_the_duplicates_list_shows_the_group_at_once() {
    let root = tmp("keep-undo-index");
    super::watcher_for(&root);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "una", "Una", "annpassword").unwrap();
    let pic = jpeg(&halves(60, 40));
    // Two files of one picture (the second has a date in its EXIF, so its bytes differ).
    for (p, b) in [("una/Trip/a.jpg", pic.clone()), ("una/Old/a.jpg", with_exif(&pic, &exif_block(1, "2019:07:14 18:30:05", None)))] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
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
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=una", Some("una"), &[], "").await.status, 200);
    // Once both are read, the pair is confirmed by hand (the check itself: lookalike_tests.rs).
    let t = std::time::Instant::now();
    let keys = loop {
        let _ = groups(&app).await;
        let rows = service(&app.store).unwrap().rows("una", true);
        let k: Vec<String> = rows.iter().filter_map(|r| r.thumb_key().map(str::to_string)).collect();
        if k.len() == 2 {
            break k;
        }
        assert!(t.elapsed() < std::time::Duration::from_secs(60), "never read");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    let (ka, kb) = if keys[0] <= keys[1] { (&keys[0], &keys[1]) } else { (&keys[1], &keys[0]) };
    service(&app.store).unwrap().with_db(|ix| {
        ix.conn()
            .execute(
                &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, 'saved', 0)", super::lookalike::CHECK_VERSION),
                rusqlite::params![ka, kb],
            )
            .unwrap();
    });
    while groups(&app).await != 1 {
        assert!(t.elapsed() < std::time::Duration::from_secs(60), "never indexed");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let (k, old) = (&ids["una/Trip/a.jpg"], &ids["una/Old/a.jpg"]);
    let st = super::lookalike_route_tests::stamp_for(&app, "una", k).await;
    let g = send(
        &app,
        "POST",
        "/api/photos/duplicates/keep",
        Some("una"),
        &[],
        &super::lookalike_route_tests::v3(json!({"others": [old], "chosen": [old], "lookalike": st})).to_string(),
    )
    .await;
    assert_eq!((g.status, g.json["binned"].as_array().map(Vec::len)), (200, Some(1)), "{}", g.json);
    // The binned copy has left the index (so the group is gone)...
    while groups(&app).await != 0 {
        assert!(t.elapsed() < std::time::Duration::from_secs(60), "binned copy never left the index");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // ...and its row is gone, as on a real server where Undo comes seconds later (its read
    // starts again from nothing)...
    while service(&app.store).unwrap().row("una/Old/a.jpg").is_some() {
        assert!(t.elapsed() < std::time::Duration::from_secs(60), "binned copy's row never left the index");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // ...then the readers and the watcher stop: the slowest index there is (a busy server's
    // readers can take longer than any wait). Undo must read the copy back itself.
    service(&app.store).unwrap().stop();
    let undo = json!({"keep": k, "etag": g.json["etag"], "binned": g.json["binned"]}).to_string();
    let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("una"), &[], &undo).await;
    assert_eq!(u.status, 200, "{}", u.json);
    // No waiting: the copy put back is in the index when Undo replies.
    assert_eq!(groups(&app).await, 1, "the group is listed straight after Undo");
}
