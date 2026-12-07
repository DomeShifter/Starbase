//! Exact copies keep rule, Keep all and Clear many through the router (card 302 part B).

use super::dups_keep::{ExactRank, exact_order, exact_reason, is_inbox};
use super::dups_tests::app_of;
use super::http::{get, send};
use super::*;
use crate::auth;
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::HashMap;

fn rank(details: (bool, bool, bool), mtime_ns: i64, folder: &str) -> ExactRank {
    ExactRank { taken: details.0, place: details.1, camera: details.2, mtime_ns, folder: folder.into(), name: "a.jpg".into() }
}

#[test]
fn keep_rule_details_then_oldest_then_not_an_inbox() {
    let none = (false, false, false);
    // Most details wins over an older file and over folder order.
    let placed = rank((false, true, false), 9, "Z");
    let old = rank(none, 1, "A");
    assert_eq!(exact_order(&placed, &old), Ordering::Less);
    assert_eq!(exact_reason(&placed, Some(&old)), "Has place");
    assert_eq!(exact_reason(&rank((true, false, false), 9, "Z"), Some(&old)), "Has date");
    // Same details: the oldest file.
    let (older, newer) = (rank(none, 1, "Z"), rank(none, 2, "A"));
    assert_eq!(exact_order(&older, &newer), Ordering::Less);
    assert_eq!(exact_reason(&older, Some(&newer)), "Oldest file");
    // Same details and time: not an upload inbox.
    let (inbox, home) = (rank(none, 1, "ann/A Inbox"), rank(none, 1, "ann/Z"));
    assert_eq!(exact_order(&home, &inbox), Ordering::Less);
    assert_eq!(exact_reason(&home, Some(&inbox)), "Not in an upload inbox");
    assert!(is_inbox("ann/Phone Inbox") && is_inbox("Inbox") && !is_inbox("ann/Inboxes") && !is_inbox("ann/Trip"));
}

const PLACE: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="51,30.0N" exif:GPSLongitude="0,7.0W"/></rdf:RDF></x:xmpmeta>"#;

fn group<'a>(v: &'a Value, name: &str) -> &'a Value {
    v["groups"].as_array().unwrap().iter().find(|g| g["photos"][0]["name"] == name).unwrap_or_else(|| panic!("no {name} group: {v}"))
}

async fn list_until(app: &crate::Shared, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
    let t = Instant::now();
    loop {
        let g = get(app, "/api/photos/duplicates", Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        if ok(&g.json) {
            return g.json;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "{what}: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Body for Clear many from the list as loaded (the client's own shape).
fn many_of(g: &Value) -> Value {
    let p = g["photos"].as_array().unwrap();
    let files: serde_json::Map<String, Value> =
        p.iter().map(|x| (x["id"].as_str().unwrap().to_string(), json!([x["size"], x["modified"]]))).collect();
    json!({"keep": p[0]["id"], "others": p[1..].iter().map(|x| x["id"].clone()).collect::<Vec<_>>(), "files": files})
}

#[tokio::test]
async fn best_copy_keep_all_and_clear_many() {
    let root = tmp("dups-keep302");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    };
    // a.jpg: the oldest copy is in an inbox with no details; the newest, in the LAST folder A-Z,
    // has a place in its sidecar: that one is best.
    let (pa, pb) = (jpeg(&halves(60, 40)), jpeg(&halves(40, 60)));
    put("ann/A Inbox/a.jpg", &pa);
    put("ann/B/a.jpg", &pa);
    put("ann/Z/a.jpg", &pa);
    put("ann/Z/a.jpg.xmp", PLACE.as_bytes());
    std::fs::create_dir_all(s.full("ann/H")).unwrap();
    std::fs::hard_link(s.full("ann/Z/a.jpg"), s.full("ann/H/a.jpg")).unwrap();
    put("ann/B/b.jpg", &pb);
    put("ann/Phone Inbox/b.jpg", &pb);
    let _ = s.synced_index().unwrap();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    let v = list_until(&app, "never grouped", |v| {
        v["total"] == 2
            && v["groups"].as_array().unwrap().iter().any(|g| g["photos"][0]["name"] == "a.jpg" && g["photos"][0]["reason"] == "Has place")
    })
    .await;
    let a = group(&v, "a.jpg");
    assert_eq!(a["photos"][0]["where"], "ann/Z", "{a}");
    assert_eq!(a["photos"][0]["best"], true, "{a}");
    assert_eq!(a["photos"][1]["reason"], "Same file", "{a}");
    let b = group(&v, "b.jpg");
    assert_eq!(b["photos"][0]["where"], "ann/B", "oldest and not an inbox: {b}");

    // Keep all hides group b (with Undo = unkeepall), listed under "hidden"; totals leave it out.
    let ids: Vec<Value> = b["photos"].as_array().unwrap().iter().map(|p| p["id"].clone()).collect();
    let body = json!({"key": b["key"], "ids": ids}).to_string();
    assert_eq!(send(&app, "POST", "/api/photos/duplicates/keepall", None, &[], &body).await.status, 401);
    assert_eq!(send(&app, "POST", "/api/photos/duplicates/keepall", Some("ann"), &[], &body).await.status, 200);
    let v = get(&app, "/api/photos/duplicates", Some("ann"), &[]).await.json;
    assert_eq!(v["total"], 1, "{v}");
    assert_eq!(v["hidden"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["hidden"][0]["key"], b["key"], "{v}");
    assert_eq!((v["hidden_total"].clone(), v["hidden_offset"].clone()), (json!(1), json!(0)), "{v}");
    assert_eq!(send(&app, "POST", "/api/photos/duplicates/unkeepall", Some("ann"), &[], &body).await.status, 200);
    let v = get(&app, "/api/photos/duplicates", Some("ann"), &[]).await.json;
    assert_eq!((v["total"].clone(), v["hidden"].as_array().unwrap().len()), (json!(2), 0), "Undo shows it again: {v}");
    // Kept again, then a NEW copy appears: the group comes back with three copies.
    assert_eq!(send(&app, "POST", "/api/photos/duplicates/keepall", Some("ann"), &[], &body).await.status, 200);
    assert_eq!(get(&app, "/api/photos/duplicates", Some("ann"), &[]).await.json["total"], 1);
    std::fs::create_dir_all(root.join("ann/C")).unwrap();
    std::fs::write(root.join("ann/C/b.jpg"), &pb).unwrap();
    let _ = app.store.synced_index().unwrap();
    assert!(service(&app.store).unwrap().read_now("ann/C/b.jpg"));
    let v = list_until(&app, "new copy never brought the group back", |v| v["total"] == 2).await;
    assert_eq!(group(&v, "b.jpg")["photos"].as_array().unwrap().len(), 3, "{v}");
    assert!(v["hidden"].as_array().unwrap().is_empty(), "{v}");

    // Clear many (data review 7 Dec). The server proves every copy it bins itself:
    // - a group whose "others" names a DIFFERENT picture (a mixed-up client) bins nothing;
    // - a hard link of the kept file (same dev+inode) is never binned;
    // - starred copies and copies in an album are left, and the reply says so.
    let a = group(&v, "a.jpg");
    let b = group(&v, "b.jpg");
    let id_at = |g: &Value, w: &str| -> String {
        g["photos"].as_array().unwrap().iter().find(|p| p["where"] == w).unwrap_or_else(|| panic!("no {w}: {g}"))["id"].as_str().unwrap().to_string()
    };
    assert_eq!(a["photos"].as_array().unwrap().len(), 4, "the hard link is listed as a copy: {a}");
    let star = send(&app, "POST", &format!("/api/files/{}/star", id_at(a, "ann/B")), Some("ann"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    let al = send(&app, "POST", "/api/photos/albums", Some("ann"), &[], r#"{"name":"S"}"#).await;
    let add = json!({"files": [id_at(b, "ann/C")]}).to_string();
    let al = send(&app, "POST", &format!("/api/photos/albums/{}/add", al.json["id"].as_str().unwrap()), Some("ann"), &[], &add).await;
    assert_eq!(al.status, 200, "{}", al.json);
    let mixed = json!({"keep": b["photos"][0]["id"], "others": [id_at(a, "ann/A Inbox")], "files": {}});
    let body = json!({"groups": [mixed, many_of(a), many_of(b)]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("ann"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["done"].as_array().unwrap().len(), 2, "{}", r.json);
    assert!(r.json["refused"][0]["error"].as_str().unwrap().contains("not the same file"), "{}", r.json);
    assert!(root.join("ann/Z/a.jpg").exists() && root.join("ann/H/a.jpg").exists(), "kept copy and its hard link stay");
    assert!(root.join("ann/B/a.jpg").exists(), "the starred copy stays");
    assert!(!root.join("ann/A Inbox/a.jpg").exists(), "the plain copy is binned");
    assert!(root.join("ann/C/b.jpg").exists() && !root.join("ann/Phone Inbox/b.jpg").exists(), "album copy stays, other binned");
    let ra = &r.json["done"][0]["reply"];
    assert_eq!(ra["binned"].as_array().unwrap().len(), 1, "{ra}");
    let say = ra["left_say"].as_str().unwrap();
    assert!(say.starts_with("2 copies left: ") && say.contains("starred") && say.contains("second name"), "{ra}");
    assert_eq!(r.json["done"][1]["reply"]["left_say"], "1 copy left: in an album", "{}", r.json);
    let v = get(&app, "/api/photos/duplicates", Some("ann"), &[]).await.json;
    assert_eq!(v["total"], 2, "groups with copies left stay in the list: {v}");
    // Keep best on one group where every other copy is starred or in an album: nothing binned.
    let only = json!({"keep": id_at(b, "ann/B"), "others": [id_at(b, "ann/C")], "choose": {}}).to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &only).await;
    assert_eq!(k.status, 409, "{}", k.json);
    assert_eq!(k.json["left_say"], "1 copy left: in an album", "{}", k.json);
    assert!(root.join("ann/C/b.jpg").exists());

    // Undo after the kept copy's sidecar changed: every binned copy still comes back.
    std::fs::write(root.join("ann/Z/a.jpg.xmp"), PLACE.replace("51,30.0N", "52,30.0N")).unwrap();
    let undo_of = |d: &Value| json!({"keep": d["keep"], "etag": d["reply"]["etag"], "binned": d["reply"]["binned"]});
    let undo = json!({"groups": [undo_of(&r.json["done"][0]), undo_of(&r.json["done"][1])]}).to_string();
    let u = send(&app, "POST", "/api/photos/duplicates/undomany", Some("ann"), &[], &undo).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(u.json["refused"].as_array().unwrap().is_empty(), "{}", u.json);
    assert!(u.json["done"][0]["reply"]["say"].as_str().unwrap().contains("details added to it were left"), "{}", u.json);
    assert!(root.join("ann/A Inbox/a.jpg").exists() && root.join("ann/Phone Inbox/b.jpg").exists(), "Undo restores every file");
    // Too many groups at once is refused whole.
    let lots = json!({"groups": vec![json!({"keep": "x"}); 101]}).to_string();
    assert_eq!(send(&app, "POST", "/api/photos/duplicates/keepmany", Some("ann"), &[], &lots).await.status, 400);
}

/// Today's Exact tab ("Keep this one" on any tile) keeps working with the new answers: the list
/// carries extra fields the app ignores, and keeping the SECOND (non-best) copy through the old
/// keep route still bins the others and leaves the chosen one.
#[tokio::test]
async fn keep_this_one_on_a_non_best_copy_still_works() {
    let root = tmp("dups-keep302-old");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let pa = jpeg(&halves(60, 40));
    for p in ["ann/B/a.jpg", "ann/Z/a.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &pa).unwrap();
    }
    let _ = s.synced_index().unwrap();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    let v = list_until(&app, "never grouped", |v| v["total"] == 1).await;
    let g = group(&v, "a.jpg");
    assert!(g["key"].is_string() && g["photos"][0]["id"].is_string() && g["photos"][0]["can_bin"].is_boolean(), "{g}");
    let p = g["photos"].as_array().unwrap();
    let (keep, other) = (p[1]["id"].clone(), p[0]["id"].clone());
    let body = json!({"keep": keep, "others": [other], "choose": {}}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["binned"].as_array().unwrap().len(), 1, "{}", r.json);
    let kept_where = p[1]["where"].as_str().unwrap().to_string();
    assert!(root.join(format!("{kept_where}/a.jpg")).exists());
    assert!(!root.join(format!("{}/a.jpg", p[0]["where"].as_str().unwrap())).exists());
}

/// Data review 7 Dec: Keep and Clear many bin only my own copies (my space or a server folder
/// given to me), never another person's, even when I may edit it: a folder shared with me as Can
/// edit, or, for the server owner, any other account's files. Their copy stays and is reported.
#[tokio::test]
async fn keep_bins_only_my_own_copies() {
    use crate::sharing::{Item, Role, Share};
    let root = tmp("dups-keep302-mine");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let (pa, pc) = (jpeg(&halves(60, 40)), jpeg(&halves(40, 60)));
    let files = [("ann/Home/a.jpg", &pa), ("bob/Pics/a.jpg", &pa), ("ann/Own/c.jpg", &pc), ("boss/Mine/c.jpg", &pc)];
    for (p, b) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let home = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Home").unwrap().0;
    let edit = Share { people: vec![("bob".into(), Role::Edit)], link: Role::None, ..Default::default() };
    crate::sharing::set(&s, Item::Folder(&home), &edit).unwrap();
    let app = app_of(root.clone(), s);
    for u in ["boss", "ann", "bob"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={u}"), Some(u), &[], "").await.status, 200);
    }
    let t = Instant::now();
    let svc = service(&app.store).unwrap();
    while !files.iter().all(|(p, _)| svc.read_now(p) || svc.with_db(|ix| ix.get(p).ok().flatten()).is_some_and(|r| r.hash.is_some())) {
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (bobs, anns) = (&ids["bob/Pics/a.jpg"], &ids["ann/Home/a.jpg"]);
    // (a) Bob, with Can edit on Ann's Home, runs Clear many: Ann's copy stays.
    let body = json!({"groups": [{"keep": bobs, "others": [anns], "files": {}}]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("bob"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["done"].as_array().unwrap().is_empty(), "{}", r.json);
    assert!(r.json["refused"][0]["error"].as_str().unwrap().contains("belongs to ann"), "{}", r.json);
    assert!(root.join("ann/Home/a.jpg").exists(), "Ann's copy is not binned by Bob's Clear many");
    // (c) Single Keep: the same, nothing written or binned.
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("bob"), &[], &json!({"keep": bobs, "others": [anns]}).to_string()).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(r.json["left_say"].as_str().unwrap().contains("belongs to ann"), "{}", r.json);
    assert!(root.join("ann/Home/a.jpg").exists() && !root.join("bob/Pics/a.jpg.xmp").exists(), "single Keep leaves Ann's copy");
    // (b) The server owner's Clear many leaves another account's copy.
    let (boss_c, ann_c) = (&ids["boss/Mine/c.jpg"], &ids["ann/Own/c.jpg"]);
    let body = json!({"groups": [{"keep": boss_c, "others": [ann_c], "files": {}}]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("boss"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["refused"][0]["error"].as_str().unwrap().contains("belongs to ann"), "{}", r.json);
    assert!(root.join("ann/Own/c.jpg").exists(), "the owner's Clear many leaves Ann's copy");
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("boss"), &[], &json!({"keep": boss_c, "others": [ann_c]}).to_string()).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(root.join("ann/Own/c.jpg").exists(), "the owner's single Keep leaves Ann's copy");
    // The owner's Duplicates list doesn't offer to bin Ann's copy (his own one, yes).
    let t = Instant::now();
    let g = loop {
        let v = get(&app, "/api/photos/duplicates", Some("boss"), &[]).await.json;
        if let Some(g) = v["groups"].as_array().into_iter().flatten().find(|g| g["photos"][0]["name"] == "c.jpg") {
            break g.clone();
        }
        assert!(t.elapsed() < Duration::from_secs(60), "owner never grouped c.jpg: {v}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    for p in g["photos"].as_array().unwrap() {
        assert_eq!(p["can_bin"], p["id"] == json!(boss_c), "{g}");
    }
}

#[tokio::test]
async fn keep_adds_no_details_to_someone_elses_copy() {
    // Data review 7 Dec: the owner may keep Ann's copy (kept copies are not binned), but Keep must
    // not write details (the other copy's place) into Ann's sidecar, and says so.
    let root = tmp("dups-keep302-theirs");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let pd = jpeg(&halves(60, 40));
    let files = [("ann/Kept/d.jpg", &pd), ("boss/Mine/d.jpg", &pd)];
    for (p, b) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    std::fs::write(s.full("boss/Mine/d.jpg.xmp"), PLACE).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    for u in ["boss", "ann"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={u}"), Some(u), &[], "").await.status, 200);
    }
    let t = Instant::now();
    let svc = service(&app.store).unwrap();
    while !files.iter().all(|(p, _)| svc.read_now(p) || svc.with_db(|ix| ix.get(p).ok().flatten()).is_some_and(|r| r.hash.is_some())) {
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (kept, mine) = (&ids["ann/Kept/d.jpg"], &ids["boss/Mine/d.jpg"]);
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("boss"), &[], &json!({"keep": kept, "others": [mine]}).to_string()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["say"].as_str().unwrap().contains("belongs to ann"), "{}", r.json);
    assert!(r.json["added"].as_array().unwrap().is_empty(), "{}", r.json);
    assert!(!root.join("ann/Kept/d.jpg.xmp").exists(), "nothing written next to Ann's copy");
    assert!(!root.join("boss/Mine/d.jpg").exists(), "Boss's own copy was binned");
    assert!(root.join("ann/Kept/d.jpg").exists());
}
