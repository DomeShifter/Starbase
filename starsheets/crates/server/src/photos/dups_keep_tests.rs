//! Exact copies keep rule, Keep all and Clear many through the router (card 302 part B).

use super::dups_keep::{ExactRank, exact_order, exact_reason, is_inbox};
use super::dups_tests::app_of;
use super::http::{get, send};
use super::*;
use crate::auth;
use serde_json::{Value, json};
use std::cmp::Ordering;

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

    // Clear many: group b's list is stale (a copy changed since loading): refused, left alone;
    // group a is kept (best copy stays), the others go to the Bin; one Undo brings them back.
    let mut stale = many_of(group(&v, "b.jpg"));
    let bid = stale["others"][0].as_str().unwrap().to_string();
    stale["files"][&bid][1] = json!(1);
    let body = json!({"groups": [many_of(group(&v, "a.jpg")), stale]}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("ann"), &[], &body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["done"].as_array().unwrap().len(), 1, "{}", r.json);
    assert!(r.json["refused"][0]["error"].as_str().unwrap().contains("changed since the list was loaded"), "{}", r.json);
    assert!(root.join("ann/Z/a.jpg").exists(), "the best copy is never binned");
    assert!(!root.join("ann/B/a.jpg").exists() && !root.join("ann/A Inbox/a.jpg").exists(), "others binned");
    assert!(root.join("ann/B/b.jpg").exists() && root.join("ann/Phone Inbox/b.jpg").exists() && root.join("ann/C/b.jpg").exists());
    let reply = &r.json["done"][0]["reply"];
    assert_eq!(reply["binned"].as_array().unwrap().len(), 2, "{reply}");
    let undo = json!({"groups": [{"keep": r.json["done"][0]["keep"], "etag": reply["etag"], "binned": reply["binned"]}]}).to_string();
    let u = send(&app, "POST", "/api/photos/duplicates/undomany", Some("ann"), &[], &undo).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(u.json["refused"].as_array().unwrap().is_empty(), "{}", u.json);
    assert!(root.join("ann/B/a.jpg").exists() && root.join("ann/A Inbox/a.jpg").exists(), "Undo restores every file");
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
