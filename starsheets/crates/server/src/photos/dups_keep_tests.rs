//! Exact copies keep rule, Keep all and Clear many through the router (card 302 part B).

use super::dups_keep::{ExactRank, exact_order, exact_reason, is_inbox};
use super::dups_tests::app_of;
use super::given_folder::{copies_in, give};
use super::http::{get, send};
use super::*;
use crate::auth;
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::HashMap;

fn rank(details: (bool, bool, bool), mtime_ns: i64, folder: &str) -> ExactRank {
    ExactRank { mine: true, taken: details.0, place: details.1, camera: details.2, mtime_ns, folder: folder.into(), name: "a.jpg".into() }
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
    // Data review 5: my own copy beats another person's, even one with more details.
    let theirs = ExactRank { mine: false, ..placed.clone() };
    let bare_mine = rank((false, false, false), 9, "Pics");
    assert_eq!(exact_order(&bare_mine, &theirs), Ordering::Less);
    assert_eq!(exact_reason(&bare_mine, Some(&theirs)), "Your own copy");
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
    // The list says so before anything is binned (card 302 B2): unticked, with the reason.
    let seen = get(&app, "/api/photos/duplicates", Some("ann"), &[]).await.json;
    let copy = |g: &Value, w: &str| {
        group(&seen, g["photos"][0]["name"].as_str().unwrap())["photos"].as_array().unwrap().iter().find(|p| p["where"] == w).cloned().unwrap()
    };
    let (s, al_c) = (copy(a, "ann/B"), copy(b, "ann/C"));
    assert_eq!((s["why_not"].as_str(), s["ticked"].as_bool()), (Some("Starred, so it is kept"), Some(false)), "{s}");
    assert_eq!((al_c["why_not"].as_str(), al_c["ticked"].as_bool()), (Some("In an album, so it is kept"), Some(false)), "{al_c}");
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
    let undo_of =
        |d: &Value| json!({"keep": d["keep"], "etag": d["reply"]["etag"], "keep_id": d["reply"]["keep_id"], "binned": d["reply"]["binned"]});
    let z_before = std::fs::read(root.join("ann/Z/a.jpg.xmp")).unwrap();
    let undo = json!({"groups": [undo_of(&r.json["done"][0]), undo_of(&r.json["done"][1])]}).to_string();
    let u = send(&app, "POST", "/api/photos/duplicates/undomany", Some("ann"), &[], &undo).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(u.json["refused"].as_array().unwrap().is_empty(), "{}", u.json);
    // Neither Keep added details (no keep_id), so Undo takes none out and says nothing about them.
    assert_eq!(u.json["done"][0]["reply"]["say"], "", "{}", u.json);
    assert_eq!(std::fs::read(root.join("ann/Z/a.jpg.xmp")).unwrap(), z_before, "the kept copy's sidecar is untouched");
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
    // The owner's Duplicates list doesn't offer to bin Ann's copy in a server folder he can view
    // (his own one, yes). Her own folders are not in his list at all (card 548).
    let dir = "ann/starbase-mounts/Disk";
    let _ = copies_in(&app, dir, &["ann/Own/c.jpg"]).await;
    give(&app, dir, "boss", "view").await;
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
async fn keep_refuses_to_bin_mine_for_someone_elses_copy() {
    // Data review 5 (blocker): the owner may not keep Ann's copy and bin his own (she can delete or
    // retire hers later). Nothing is written next to Ann's copy and his copy stays.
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
    for exact in [false, true] {
        let body = json!({"keep": kept, "others": [mine], "exact": exact}).to_string();
        let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("boss"), &[], &body).await;
        assert_eq!(r.status, 409, "{}", r.json);
        assert!(r.json["error"].as_str().unwrap().contains("belongs to ann"), "{}", r.json);
        assert!(r.json["left_say"].is_string(), "{}", r.json);
        assert!(!root.join("ann/Kept/d.jpg.xmp").exists(), "nothing written next to Ann's copy");
        assert!(root.join("boss/Mine/d.jpg").exists(), "Boss's own copy stays");
    }
    // Clear many with Ann's copy as the kept one: refused the same way.
    let body = json!({"groups": [{"keep": kept, "others": [mine], "files": {}}]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("boss"), &[], &body).await;
    assert!(r.json["refused"][0]["error"].as_str().unwrap().contains("belongs to ann"), "{}", r.json);
    assert!(root.join("boss/Mine/d.jpg").exists() && root.join("ann/Kept/d.jpg").exists());
}

/// Waits until Photos has read every file in `files` (hash known) and has nothing left to read
/// or scan.
pub(super) async fn indexed(app: &crate::Shared, files: &[&str]) {
    let t = Instant::now();
    let svc = service(&app.store).unwrap();
    // Idle too, as `lookalike_v3_tests::app_with` (card 312 P2): a read still under way (a second
    // queueing by the first full scan) could change a row after its hash showed, between the
    // test's Look-alikes answer and its Keep, and the Keep got a 409 "This group changed"
    // (lookalike_keep_leaves_rated_copies, CI 12 Dec; 1 run in 30 on main before card 312 P2 too).
    while !files.iter().all(|p| svc.read_now(p) || svc.with_db(|ix| ix.get(p).ok().flatten()).is_some_and(|r| r.hash.is_some())) {
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    super::testkit::settle_async(&svc).await;
}

/// Card 319 round 2: a Look-alikes Keep bins a copy only when Photos has read it and it has the
/// same content as the kept picture or a direct, final, current-version "saved" pair to it. Reads
/// every file (enabling Photos for each owner's space) and seeds that pair where the content differs.
pub(super) async fn saved_pairs(app: &crate::Shared, kept: &str, others: &[&str]) {
    let mut users: Vec<&str> = std::iter::once(kept).chain(others.iter().copied()).filter_map(|p| p.split('/').next()).collect();
    users.sort_unstable();
    users.dedup();
    for u in &users {
        let r = send(app, "POST", &format!("/api/photos/enable?folder={u}"), Some(u), &[], "").await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    let svc = service(&app.store).unwrap();
    let thumb = |p: &str| svc.with_db(|ix| ix.get(p).ok().flatten()).and_then(|r| r.thumb_key().map(str::to_string));
    let t = Instant::now();
    while !std::iter::once(kept).chain(others.iter().copied()).all(|p| thumb(p).is_some()) {
        for u in &users {
            let _ = get(app, &format!("/api/photos/lookalikes?folder={u}"), Some(u), &[]).await;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    super::lookalike_cache_tests::worker_done(app).await;
    let tk = thumb(kept).unwrap();
    for o in others {
        let to = thumb(o).unwrap();
        if to == tk {
            continue;
        }
        let (a, b) = if tk <= to { (tk.clone(), to) } else { (to, tk.clone()) };
        svc.with_db(|ix| {
            ix.conn()
                .execute(
                    "INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, ?3, 1, 'saved', 0)",
                    rusqlite::params![a, b, super::lookalike::CHECK_VERSION],
                )
                .unwrap();
        });
    }
}

/// Data review 3 (7 Dec): Undo takes out only the details its own Keep wrote. The owner keeps Ann's
/// copy (nothing written there) and undoes: Ann's sidecar, holding her own earlier Keep's record,
/// stays byte-identical, even when he sends her Keep's id.
#[tokio::test]
async fn undo_never_touches_someone_elses_kept_copy() {
    let root = tmp("dups-keep302-undo-theirs");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let pd = jpeg(&halves(60, 40));
    let files = ["ann/Kept/d.jpg", "ann/Other/d.jpg", "boss/Mine/d.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &pd).unwrap();
    }
    std::fs::write(s.full("ann/Other/d.jpg.xmp"), PLACE).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    let (kept, other, mine) = (&ids["ann/Kept/d.jpg"], &ids["ann/Other/d.jpg"], &ids["boss/Mine/d.jpg"]);
    saved_pairs(&app, "ann/Kept/d.jpg", &["ann/Other/d.jpg", "boss/Mine/d.jpg"]).await;
    // Ann's own Keep adds the place to her kept copy (her record).
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &json!({"keep": kept, "others": [other]}).to_string()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let ann_id = r.json["keep_id"].clone();
    let ann_etag = r.json["etag"].clone();
    assert!(ann_id.is_string(), "{}", r.json);
    let side = root.join("ann/Kept/d.jpg.xmp");
    let before = std::fs::read(&side).unwrap();
    // The owner now keeps his own copy (data review 5): keeping Ann's and binning his is refused.
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("boss"), &[], &json!({"keep": kept, "others": [mine]}).to_string()).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(root.join("boss/Mine/d.jpg").exists());
    // An Undo naming Ann's kept copy, plain and carrying Ann's own Keep id: her sidecar is untouched.
    for id in [Value::Null, ann_id] {
        let body = json!({"keep": kept, "etag": ann_etag, "keep_id": id, "binned": []}).to_string();
        let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("boss"), &[], &body).await;
        assert_eq!((u.status, &u.json["restored"]), (200, &json!([])), "{}", u.json);
        assert_eq!(std::fs::read(&side).unwrap(), before, "Ann's sidecar is byte-identical");
    }
    assert!(root.join("boss/Mine/d.jpg").exists(), "his copy stays");
}

/// Clear many across groups, then Undo many: only this batch's records come out. Group e's kept
/// copy holds an earlier Keep's details and this batch adds nothing to it (they stay); group f gets
/// a place from this batch (it comes out, and the sidecar that held only that goes).
#[tokio::test]
async fn undo_many_takes_out_only_this_batchs_details() {
    let root = tmp("dups-keep302-undo-many");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let (pe, pf) = (jpeg(&halves(60, 40)), jpeg(&halves(40, 60)));
    let files = [("ann/E1/e.jpg", &pe), ("ann/E2/e.jpg", &pe), ("ann/E3/e.jpg", &pe), ("ann/F1/f.jpg", &pf), ("ann/F2/f.jpg", &pf)];
    for (p, b) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    std::fs::write(s.full("ann/E3/e.jpg.xmp"), PLACE).unwrap();
    std::fs::write(s.full("ann/F2/f.jpg.xmp"), PLACE).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &files.map(|f| f.0)).await;
    // An earlier Keep (R1) gives E1 the place from E3.
    let r1 = json!({"keep": ids["ann/E1/e.jpg"], "others": [ids["ann/E3/e.jpg"]]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &r1).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let e_before = std::fs::read(root.join("ann/E1/e.jpg.xmp")).unwrap();
    let groups = json!({"groups": [
        {"keep": ids["ann/E1/e.jpg"], "others": [ids["ann/E2/e.jpg"]], "files": {}},
        {"keep": ids["ann/F1/f.jpg"], "others": [ids["ann/F2/f.jpg"]], "files": {}},
    ]})
    .to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("ann"), &[], &groups).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let done = r.json["done"].as_array().unwrap();
    assert_eq!(done.len(), 2, "{}", r.json);
    assert_eq!(done[0]["reply"]["keep_id"], Value::Null, "nothing added to E1: {}", r.json);
    assert!(done[1]["reply"]["keep_id"].is_string(), "F1 got the place: {}", r.json);
    assert!(root.join("ann/F1/f.jpg.xmp").exists() && !root.join("ann/E2/e.jpg").exists() && !root.join("ann/F2/f.jpg").exists());
    let undo_of =
        |d: &Value| json!({"keep": d["keep"], "etag": d["reply"]["etag"], "keep_id": d["reply"]["keep_id"], "binned": d["reply"]["binned"]});
    let undo = json!({"groups": done.iter().map(undo_of).collect::<Vec<_>>()}).to_string();
    let u = send(&app, "POST", "/api/photos/duplicates/undomany", Some("ann"), &[], &undo).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(u.json["refused"].as_array().unwrap().is_empty(), "{}", u.json);
    assert_eq!(std::fs::read(root.join("ann/E1/e.jpg.xmp")).unwrap(), e_before, "the earlier Keep's details stay");
    assert!(!root.join("ann/F1/f.jpg.xmp").exists(), "this batch's place came out; the sidecar held only that");
    assert!(root.join("ann/E2/e.jpg").exists() && root.join("ann/F2/f.jpg").exists() && root.join("ann/F2/f.jpg.xmp").exists());
}

/// A single Keep on an Exact group (`exact: true`) bins only copies the server proves identical.
#[tokio::test]
async fn exact_single_keep_is_proven() {
    let root = tmp("dups-keep302-exact1");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let (pa, pb) = (jpeg(&halves(60, 40)), jpeg(&halves(40, 60)));
    let files = [("ann/A/g.jpg", &pa), ("ann/B/g.jpg", &pa), ("ann/C/g.jpg", &pb)];
    for (p, b) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &files.map(|f| f.0)).await;
    let body = json!({"keep": ids["ann/A/g.jpg"], "others": [ids["ann/B/g.jpg"], ids["ann/C/g.jpg"]], "exact": true}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(!root.join("ann/B/g.jpg").exists(), "the identical copy is binned");
    assert!(root.join("ann/C/g.jpg").exists(), "a different file is left");
    assert!(r.json["left_say"].as_str().unwrap().contains("not the same file"), "{}", r.json);
}

/// Data review 4 B1: Undo's `binned` list comes from the client. Bob (Can edit on Ann's Home) and
/// the server owner each send an Undo naming an item in Ann's Bin: it stays in her Bin. Ann's own
/// Undo still brings it back.
#[tokio::test]
async fn undo_never_takes_from_someone_elses_bin() {
    use crate::sharing::{Item, Role, Share};
    let root = tmp("dups-keep302-unbin-theirs");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let px = jpeg(&halves(60, 40));
    let files = ["ann/Keep/x.jpg", "ann/Home/x.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &px).unwrap();
    }
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let home = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Home").unwrap().0;
    let edit = Share { people: vec![("bob".into(), Role::Edit)], link: Role::None, ..Default::default() };
    crate::sharing::set(&s, Item::Folder(&home), &edit).unwrap();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &files).await;
    let (kept, other) = (&ids["ann/Keep/x.jpg"], &ids["ann/Home/x.jpg"]);
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &json!({"keep": kept, "others": [other]}).to_string()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(!root.join("ann/Home/x.jpg").exists(), "Ann binned her copy");
    let undo = json!({"keep": kept, "binned": r.json["binned"]}).to_string();
    for who in ["bob", "boss"] {
        let u = send(&app, "POST", "/api/photos/duplicates/undo", Some(who), &[], &undo).await;
        assert_eq!(u.status, 200, "{who}: {}", u.json);
        assert_eq!(u.json["unbinned"], json!([]), "{who}: {}", u.json);
        assert!(u.json["not_unbinned"][0]["error"].as_str().unwrap().contains("belongs to ann"), "{who}: {}", u.json);
        assert!(!root.join("ann/Home/x.jpg").exists(), "{who}'s Undo left it in Ann's Bin");
    }
    let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("ann"), &[], &undo).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(root.join("ann/Home/x.jpg").exists(), "Ann's own Undo brings it back: {}", u.json);
}

/// Data review 4 B2: a server folder in Bob's space that is also given to Ann is Bob's (his Bin,
/// his stars). Bob stars a copy there; Ann's Clear many leaves it and says whose it is.
#[tokio::test]
async fn clear_many_leaves_a_shared_server_folder_in_another_space() {
    use crate::mounts;
    let root = tmp("dups-keep302-given");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    let ann = auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let bob = auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    // One server folder in Bob's space, given to Bob and to Ann.
    let (key, bkey) = (mounts::account_key(&s, &ann).unwrap(), mounts::account_key(&s, &bob).unwrap());
    let given = json!({ (key.as_str()): { "bobfiles": "bob/starbase-mounts/X" }, (bkey.as_str()): { "x": "bob/starbase-mounts/X" } });
    std::fs::create_dir_all(s.meta()).unwrap();
    std::fs::write(s.meta().join("mounts.json"), given.to_string()).unwrap();
    let ps = jpeg(&halves(60, 40));
    let files = ["ann/Home/s.jpg", "bob/starbase-mounts/X/s.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &ps).unwrap();
    }
    mounts::fake_mount(&s, "bob/starbase-mounts/X");
    let _ = s.synced_index().unwrap();
    let app = app_of(root.clone(), s);
    let svc = service(&app.store).unwrap();
    svc.enable("ann/Home", "ann").unwrap();
    svc.enable("bob/starbase-mounts/X", "bob").unwrap();
    indexed(&app, &files).await;
    // `walk` never enters server folders: Photos hands their ids out (give_extra_ids), under the store lock.
    let ids: HashMap<String, String> = {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        app.store.give_extra_ids(&[files[1].to_string()]).unwrap();
        app.store.load_index().into_iter().map(|(id, p)| (p, id)).collect()
    };
    let (mine, bobs) = (&ids["ann/Home/s.jpg"], &ids["bob/starbase-mounts/X/s.jpg"]);
    // Ann can reach Bob's copy (the folder is given to her) ...
    assert_eq!(get(&app, &format!("/api/photos/edits/{bobs}"), Some("ann"), &[]).await.status, 200);
    let star = send(&app, "POST", &format!("/api/files/{bobs}/star"), Some("bob"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    // ... but her Clear many leaves it.
    let body = json!({"groups": [{"keep": mine, "others": [bobs], "files": {}}]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("ann"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["refused"][0]["error"].as_str().unwrap().contains("belongs to bob"), "{}", r.json);
    assert!(root.join("bob/starbase-mounts/X/s.jpg").exists(), "Bob's starred copy stays");
}

/// Data review 4 L1: Keep never bins the kept file under a second name (a hard link: same
/// dev+inode), with or without `exact`.
#[tokio::test]
async fn keep_never_bins_the_kept_file_under_a_second_name() {
    let root = tmp("dups-keep302-link");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    std::fs::create_dir_all(s.full("ann/A")).unwrap();
    std::fs::create_dir_all(s.full("ann/B")).unwrap();
    std::fs::write(s.full("ann/A/h.jpg"), jpeg(&halves(60, 40))).unwrap();
    std::fs::hard_link(s.full("ann/A/h.jpg"), s.full("ann/B/h.jpg")).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &["ann/A/h.jpg", "ann/B/h.jpg"]).await;
    let (a, b) = (&ids["ann/A/h.jpg"], &ids["ann/B/h.jpg"]);
    for body in [json!({"keep": a, "others": [b]}), json!({"keep": a, "others": [b], "exact": true})] {
        let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body.to_string()).await;
        assert_eq!(r.status, 409, "{body}: {}", r.json);
        assert!(r.json["error"].as_str().unwrap().contains("second name"), "{body}: {}", r.json);
        assert!(root.join("ann/B/h.jpg").exists(), "{body}: the second name stays");
    }
}

const RATED: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="3"/></rdf:RDF></x:xmpmeta>"#;

/// Data review 4 L2: an Exact Keep (here without the client's `exact` flag: the server sees the
/// group is byte-identical) leaves a copy edited in Starbase and a rated copy, like Look-alikes.
#[tokio::test]
async fn exact_keep_leaves_edited_and_rated_copies() {
    let root = tmp("dups-keep302-edited");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let pe = jpeg(&halves(60, 40));
    let files = ["ann/A/e.jpg", "ann/B/e.jpg", "ann/C/e.jpg", "ann/D/e.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &pe).unwrap();
    }
    std::fs::write(s.full("ann/B/e.jpg.xmp"), RATED).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &files).await;
    let ed = send(
        &app,
        "PUT",
        &format!("/api/photos/edits/{}", ids["ann/C/e.jpg"]),
        Some("ann"),
        &[(axum::http::header::IF_MATCH, "none")],
        r#"{"exposure": 1.0}"#,
    )
    .await;
    assert_eq!(ed.status, 200, "{}", ed.json);
    let body = json!({"keep": ids["ann/A/e.jpg"], "others": [ids["ann/B/e.jpg"], ids["ann/C/e.jpg"], ids["ann/D/e.jpg"]]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(!root.join("ann/D/e.jpg").exists(), "the plain copy is binned");
    assert!(root.join("ann/B/e.jpg").exists() && root.join("ann/C/e.jpg").exists(), "rated and edited copies stay: {}", r.json);
    let say = r.json["left_say"].as_str().unwrap();
    assert!(say.contains("has a rating") && say.contains("edited in Starbase"), "{}", r.json);
}

const CAMERA: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:tiff="http://ns.adobe.com/tiff/1.0/" tiff:Make="Canon" tiff:Model="EOS R5"/></rdf:RDF></x:xmpmeta>"#;

/// Data review 4 (route level): an old keep_id replayed after a newer Keep on the same kept copy
/// takes nothing out; the newest one's Undo does, and replaying it again changes nothing.
#[tokio::test]
async fn old_keep_id_after_a_newer_keep_changes_nothing() {
    let root = tmp("dups-keep302-replay");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let pr = jpeg(&halves(60, 40));
    let files = ["ann/A/r.jpg", "ann/B/r.jpg", "ann/C/r.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &pr).unwrap();
    }
    std::fs::write(s.full("ann/B/r.jpg.xmp"), PLACE).unwrap();
    std::fs::write(s.full("ann/C/r.jpg.xmp"), CAMERA).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &files).await;
    let kept = &ids["ann/A/r.jpg"];
    let keep = |other: &str| json!({"keep": kept, "others": [ids[other]]}).to_string();
    let k1 = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &keep("ann/B/r.jpg")).await;
    assert_eq!(k1.status, 200, "{}", k1.json);
    let k2 = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &keep("ann/C/r.jpg")).await;
    assert_eq!(k2.status, 200, "{}", k2.json);
    assert!(k1.json["keep_id"].is_string() && k2.json["keep_id"].is_string() && k1.json["keep_id"] != k2.json["keep_id"], "{} {}", k1.json, k2.json);
    let side = root.join("ann/A/r.jpg.xmp");
    let both = std::fs::read(&side).unwrap();
    let undo = |k: &Value| json!({"keep": kept, "keep_id": k["keep_id"], "binned": k["binned"]}).to_string();
    // The older Keep's Undo: its copy comes back, the kept copy's details stay byte-identical.
    let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("ann"), &[], &undo(&k1.json)).await;
    assert_eq!((u.status, &u.json["restored"]), (200, &json!([])), "{}", u.json);
    assert!(root.join("ann/B/r.jpg").exists());
    assert_eq!(std::fs::read(&side).unwrap(), both, "old id took nothing out");
    // The newer Keep's Undo takes its camera out; replaying it changes nothing more.
    let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("ann"), &[], &undo(&k2.json)).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(!u.json["restored"].as_array().unwrap().is_empty(), "{}", u.json);
    let after = std::fs::read(&side).unwrap();
    assert!(!String::from_utf8_lossy(&after).contains("Canon"), "camera taken out");
    let u = send(&app, "POST", "/api/photos/duplicates/undo", Some("ann"), &[], &undo(&k2.json)).await;
    assert_eq!((u.status, &u.json["restored"]), (200, &json!([])), "{}", u.json);
    assert_eq!(std::fs::read(&side).unwrap(), after, "replay changed nothing");
}

/// Waits for `who`'s Duplicates list to have a group named `name`.
async fn group_as(app: &crate::Shared, who: &str, name: &str) -> Value {
    let t = Instant::now();
    loop {
        let v = get(app, "/api/photos/duplicates", Some(who), &[]).await.json;
        if let Some(g) = v["groups"].as_array().into_iter().flatten().find(|g| g["photos"][0]["name"] == name) {
            return g.clone();
        }
        assert!(t.elapsed() < Duration::from_secs(60), "{who} never grouped {name}: {v}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Data review 5 (blocker): the keep rule ranks the caller's own copy first, so neither the server
/// owner nor a Can-edit recipient bins their own copy in favour of another person's, even one with
/// more details. Clear many (the client's own body from the list) and Exact Keep both leave it.
#[tokio::test]
async fn my_own_copy_is_best_for_the_owner_and_a_can_edit_recipient() {
    use crate::sharing::{Item, Role, Share};
    let root = tmp("dups-keep302-mine-first");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let (pe, pf) = (jpeg(&halves(60, 40)), jpeg(&halves(40, 60)));
    let files = [("ann/Old/e.jpg", &pe), ("boss/Mine/e.jpg", &pe), ("ann/Home/f.jpg", &pf), ("bob/Pics/f.jpg", &pf)];
    for (p, b) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    // Ann's copies have a place: by details alone they would be kept.
    std::fs::write(s.full("ann/Old/e.jpg.xmp"), PLACE).unwrap();
    std::fs::write(s.full("ann/Home/f.jpg.xmp"), PLACE).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let home = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Home").unwrap().0;
    let edit = Share { people: vec![("bob".into(), Role::Edit)], link: Role::None, ..Default::default() };
    crate::sharing::set(&s, Item::Folder(&home), &edit).unwrap();
    let app = app_of(root.clone(), s);
    for u in ["boss", "ann", "bob"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={u}"), Some(u), &[], "").await.status, 200);
    }
    indexed(&app, &files.map(|f| f.0)).await;
    // The owner has Ann's e.jpg through a server folder he can view (card 548).
    let dir = "ann/starbase-mounts/Old";
    let mut ids = ids;
    ids.extend(copies_in(&app, dir, &["ann/Old/e.jpg"]).await);
    give(&app, dir, "boss", "view").await;
    for (who, name, own, other) in
        [("boss", "e.jpg", "boss/Mine/e.jpg", "ann/starbase-mounts/Old/e.jpg"), ("bob", "f.jpg", "bob/Pics/f.jpg", "ann/Home/f.jpg")]
    {
        if who == "bob" {
            // Card 345 S4 (James 19 Dec): Ann's folder is shared with Bob by name (Can edit), so
            // her copy is only in his Shared with me, never in his Duplicates (positive control:
            // boss's same read above listed his group).
            let v = get(&app, "/api/photos/duplicates", Some(who), &[]).await;
            assert_eq!(v.status, 200, "{}", v.json);
            assert!(!v.json.to_string().contains(&ids[other]), "Ann's copy in Bob's Duplicates: {}", v.json);
        } else {
            let g = group_as(&app, who, name).await;
            assert_eq!(g["photos"][0]["id"], json!(ids[own]), "{who}'s own copy is best: {g}");
            assert_eq!(g["photos"][0]["reason"], "Your own copy", "{g}");
            let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some(who), &[], &json!({"groups": [many_of(&g)]}).to_string()).await;
            assert_eq!(r.status, 200, "{}", r.json);
            assert!(root.join(own).exists() && root.join(other).exists(), "{who}'s Clear many bins nothing of either: {}", r.json);
        }
        // Exact Keep of the other person's copy, binning mine: refused, both stay.
        let body = json!({"keep": ids[other], "others": [ids[own]], "exact": true}).to_string();
        let r = send(&app, "POST", "/api/photos/duplicates/keep", Some(who), &[], &body).await;
        assert_eq!(r.status, 409, "{}", r.json);
        assert!(root.join(own).exists(), "{who}'s own copy stays: {}", r.json);
    }
}

/// Data review 5 (a): on the non-Exact Keep route (Look-alikes) the server itself leaves edited and
/// rated copies; it no longer trusts the app's ticks for that.
#[tokio::test]
async fn lookalike_keep_leaves_rated_copies() {
    let root = tmp("dups-keep302-like-rated");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let files = [("ann/A/g.jpg", jpeg(&halves(80, 60))), ("ann/B/g.jpg", jpeg(&halves(60, 40))), ("ann/C/g.jpg", jpeg(&halves(40, 30)))];
    for (p, b) in &files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    std::fs::write(s.full("ann/B/g.jpg.xmp"), RATED).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &files.each_ref().map(|f| f.0)).await;
    // Nothing on disk changes from here: the watcher must not re-read a row between the answer
    // and the Keep (r887c/r887d pattern).
    super::hold_index_lag(&app.store.root);
    // Card 319 round 2: Keep bins only a copy with a direct, final, current-version "saved" pair
    // to the kept one, so seed A-C as one.
    let svc = service(&app.store).unwrap();
    let rows = svc.rows("ann", true);
    let thumb = |p: &str| rows.iter().find(|r| r.path == p).and_then(|r| r.thumb_key()).map(str::to_string).unwrap_or_else(|| panic!("{p} not read"));
    // Card 319 2b-a2: B is paired too, so the page lists it in A's group and Keep (with the page's
    // stamp) gets to judge it; its rating alone keeps it.
    for o in ["ann/C/g.jpg", "ann/B/g.jpg"] {
        let (ta, tc) = (thumb("ann/A/g.jpg"), thumb(o));
        let (ta, tc) = if ta <= tc { (ta, tc) } else { (tc, ta) };
        svc.with_db(|ix| {
            ix.conn()
                .execute(
                    "INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, ?3, 1, 'saved', 0)",
                    rusqlite::params![ta, tc, super::lookalike::CHECK_VERSION],
                )
                .unwrap();
        });
    }
    // Card 319 2b-a2: Keep sends the page's stamp, as the app does.
    let st = super::lookalike_route_tests::stamp_for(&app, "ann", &ids["ann/A/g.jpg"]).await;
    let body =
        super::lookalike_route_tests::v3(json!({"keep": ids["ann/A/g.jpg"], "others": [ids["ann/B/g.jpg"], ids["ann/C/g.jpg"]], "lookalike": st}))
            .to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    // v3 (card 319 S5a, rule 8): a rated copy is binned like any other and its rating MOVES to the
    // kept copy (Undo puts it back), so no rating is lost.
    assert!(!root.join("ann/B/g.jpg").exists() && !root.join("ann/C/g.jpg").exists(), "both copies are binned: {}", r.json);
    assert_eq!(r.json["say"], "Moved to the kept copy: rating.", "{}", r.json);
    let kept = std::fs::read_to_string(root.join("ann/A/g.jpg.xmp")).unwrap_or_default();
    assert!(kept.contains(r#"Rating="3""#), "the rating 3 is now on the kept copy: {kept}");
}

/// A rated sidecar padded past the 256 KB read cap: it can't be read, so its copy must count as
/// edited and stay (data review 6, B1).
fn oversize_rated() -> String {
    let pad = " ".repeat(300 * 1024);
    RATED.replace("</x:xmpmeta>", &format!("{pad}</x:xmpmeta>"))
}

/// Data review 6 B1: Exact Keep (single route) leaves a copy whose sidecar can't be read, and
/// Clear many does the same; the plain copy is still binned.
#[tokio::test]
async fn rv665_exact_keep_leaves_a_copy_with_an_unreadable_sidecar() {
    let root = tmp("dups-keep302-unreadable");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let pe = jpeg(&halves(60, 40));
    let pf = jpeg(&halves(70, 50));
    let files = ["ann/A/e.jpg", "ann/B/e.jpg", "ann/D/e.jpg", "ann/A/f.jpg", "ann/B/f.jpg", "ann/D/f.jpg"];
    for (i, p) in files.iter().enumerate() {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), if i < 3 { &pe } else { &pf }).unwrap();
    }
    std::fs::write(s.full("ann/B/e.jpg.xmp"), oversize_rated()).unwrap();
    std::fs::write(s.full("ann/B/f.jpg.xmp"), oversize_rated()).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &files).await;
    let body = json!({"keep": ids["ann/A/e.jpg"], "others": [ids["ann/B/e.jpg"], ids["ann/D/e.jpg"]]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(root.join("ann/B/e.jpg").exists(), "unreadable sidecar: the copy stays: {}", r.json);
    assert!(root.join("ann/B/e.jpg.xmp").exists(), "its sidecar stays too");
    // Review 7, N1: it says why plainly, never "edited in Starbase".
    assert!(r.json["left_say"].as_str().unwrap_or("").contains(super::dups_keep::UNCHECKED), "{}", r.json);
    assert!(!root.join("ann/D/e.jpg").exists(), "the plain copy is binned");
    // Clear many
    let many = json!({"groups": [{"keep": ids["ann/A/f.jpg"], "others": [ids["ann/B/f.jpg"], ids["ann/D/f.jpg"]], "files": {}}]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("ann"), &[], &many).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(root.join("ann/B/f.jpg").exists(), "Clear many: unreadable sidecar, the copy stays: {}", r.json);
    assert!(!root.join("ann/D/f.jpg").exists(), "Clear many: the plain copy is binned");
}

/// Card 331 B5: a sidecar nested past the guard is unreadable, so a copy with it counts as rated
/// (kept), the same as for any other unreadable sidecar; no crash.
#[test]
fn deeply_nested_sidecar_counts_as_unreadable_not_a_crash() {
    let mut s = String::from("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\">");
    for _ in 0..200 {
        s.push_str("<a>");
    }
    s.push_str("<xmp:Rating>0</xmp:Rating>");
    for _ in 0..200 {
        s.push_str("</a>");
    }
    s.push_str("</x:xmpmeta>");
    assert!(super::dups_keep::rated(s.as_bytes()), "deep nesting must be refused (unreadable = kept)");
    let ok = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"><xmp:Rating>0</xmp:Rating></x:xmpmeta>";
    assert!(!super::dups_keep::rated(ok.as_bytes()));
}
