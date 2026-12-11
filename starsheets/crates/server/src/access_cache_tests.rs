//! Card 312 S2: requests reuse the kept permission view (`Access::cached`) instead of building a
//! new one each time, and the kept view is always exactly what a fresh build would give, after
//! every kind of change to who may see what. Through the real router (rule 13h).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;

use super::{Access, builds_at};
use crate::auth::User;
use crate::tests::{Got, cookie_of, owned, post, send};

fn enc(s: &str) -> String {
    s.replace('/', "%2F").replace(' ', "%20").replace('+', "%2B")
}

async fn account(app: &crate::Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

async fn upload(app: &crate::Shared, ip: &str, who: &str, name: &str) -> String {
    let g = send(app, ip, "POST", &format!("/api/files?name={}", enc(name)), who, &[], b"x".to_vec()).await;
    assert!(g.status < 300, "upload {name}: {}", g.json);
    g.json["id"].as_str().unwrap().to_string()
}

fn ok(g: &Got, what: &str) {
    assert!(g.status < 300, "{what}: {} {}", g.status, g.json);
}

/// Every account's kept view (both Locked choices) against a fresh build of the same.
fn all_same(app: &crate::Shared, step: &str) {
    let store = &app.store;
    let users: Vec<User> = crate::auth::users(store);
    assert!(users.len() >= 2, "{step}: accounts");
    for u in &users {
        // Warm first (as a request would), then the next request's view must equal a fresh build.
        let _ = Access::cached(store, true, Some(u), false);
        let kept = Access::cached(store, true, Some(u), false);
        let fresh = Access::new(store, true, Some(u));
        if let Err(e) = kept.same_view(&fresh) {
            panic!("{step}: {}'s kept view {e}", u.username);
        }
        let kept = Access::cached(store, true, Some(u), true);
        let fresh = Access::with_locked(store, true, Some(u));
        if let Err(e) = kept.same_view(&fresh) {
            panic!("{step}: {}'s kept view (Locked) {e}", u.username);
        }
    }
}

/// Fail-first: on main every request through the files/sharing gate built a new view (a walk of
/// every id). Now repeated requests build none while nothing about access changed; the build
/// counts and times are printed as the before/after measure.
#[tokio::test]
async fn gate_requests_reuse_the_kept_view() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let mut ids = Vec::new();
    for i in 0..300 {
        ids.push(upload(&app, &ip, &boss, &format!("Pic {i}.txt")).await);
    }
    let file = upload(&app, &ip, &ann, "Mine.txt").await;
    let root = app.store.root.clone();
    let url = format!("/api/files/{file}/sharing");
    ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "warm");
    let before = builds_at(&root);
    let t0 = std::time::Instant::now();
    for _ in 0..20 {
        ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "sharing");
    }
    let per_request = t0.elapsed() / 20;
    let built = builds_at(&root) - before;
    let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let t0 = std::time::Instant::now();
    let _ = Access::new(&app.store, true, Some(&me));
    let one_build = t0.elapsed();
    eprintln!("card312 measure: 20 gate requests built {built} views; one build {one_build:?}; one request {per_request:?}");
    assert_eq!(built, 0, "20 requests with no access change built {built} new views");
    let _ = std::fs::remove_dir_all(&root);
}

/// The kept view equals a fresh build after every kind of access change, and a person taken off
/// a file loses it on the very next request.
#[tokio::test]
async fn kept_view_equals_a_fresh_build_after_every_access_change() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let _eve = account(&app, &ip, &boss, "eve").await;
    let file = upload(&app, &ip, &boss, "Sums.txt").await;
    let theirs = upload(&app, &ip, &ann, "Hers.txt").await;
    all_same(&app, "start");

    // A file shared, then changed to view only.
    ok(&post(&app, &ip, &format!("/api/files/{file}/sharing"), &boss, json!({"people": {"bob": "edit"}})).await, "share");
    all_same(&app, "file shared");
    let open = format!("/api/files/{file}/sharing");
    ok(&send(&app, &ip, "GET", &open, &bob, &[], vec![]).await, "bob opens (kept view warm)");
    ok(&post(&app, &ip, &format!("/api/files/{file}/sharing"), &boss, json!({"people": {"bob": "view"}})).await, "view only");
    all_same(&app, "file view only");
    // A link for anyone signed in.
    ok(&post(&app, &ip, &format!("/api/files/{theirs}/sharing"), &ann, json!({"link": "view"})).await, "link");
    all_same(&app, "link on");

    // A folder made, a file put in it, then the folder shared by name. Made through the API (as
    // drives_moves_tests does): a bare disk directory has no folder id in a fresh build either.
    ok(&send(&app, &ip, "POST", "/api/folders?path=ann&name=Box", &ann, &[], vec![]).await, "make folder");
    all_same(&app, "folder made");
    ok(&send(&app, &ip, "POST", "/api/files?name=In.txt&as_is=1&folder=ann%2FBox", &ann, &[], b"in".to_vec()).await, "upload into folder");
    all_same(&app, "file put in folder");
    ok(&post(&app, &ip, "/api/folders/sharing?path=ann%2FBox", &ann, json!({"people": {"bob": "edit"}})).await, "folder share");
    all_same(&app, "folder shared");

    // A shared drive, its members changed, a file moved into it across owners.
    let made = post(&app, &ip, "/api/drives", &boss, json!({"name": "Team"})).await;
    ok(&made, "drive");
    let drive = made.json["id"].as_str().unwrap().to_string();
    all_same(&app, "drive made");
    let version = send(&app, &ip, "GET", &format!("/api/drives/{drive}"), &boss, &[], vec![]).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": [["boss", "manager"], ["ann", "editor"]], "version": version})).unwrap();
    ok(&send(&app, &ip, "PUT", &format!("/api/drives/{drive}/members"), &boss, &[], body).await, "members");
    all_same(&app, "drive member added");
    ok(&send(&app, &ip, "POST", &format!("/api/files/{file}/move?folder=%2B{drive}"), &boss, &[], vec![]).await, "move into drive");
    all_same(&app, "file moved across owners");
    let version = send(&app, &ip, "GET", &format!("/api/drives/{drive}"), &boss, &[], vec![]).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": [["boss", "manager"]], "version": version})).unwrap();
    ok(&send(&app, &ip, "PUT", &format!("/api/drives/{drive}/members"), &boss, &[], body).await, "member removed");
    all_same(&app, "drive member removed");

    // A linked folder given to ann, then mounted: no saved setting moves when a mount appears.
    let linked = "ann/starbase-mounts/Media";
    std::fs::create_dir_all(app.store.full(linked)).unwrap();
    let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let key = crate::mounts::account_key(&app.store, &me).unwrap();
    app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ key: { "mm": linked } })).unwrap();
    all_same(&app, "linked folder given, not mounted");
    crate::mounts::fake_mount(&app.store, linked);
    all_same(&app, "linked folder mounted");

    // A new upload (a journal line: the count stays, the kept views take the id in).
    let _ = upload(&app, &ip, &ann, "New.txt").await;
    all_same(&app, "new upload");

    // An account removed.
    ok(&send(&app, &ip, "DELETE", "/api/users", &boss, &[], serde_json::to_vec(&json!({"username": "eve"})).unwrap()).await, "remove eve");
    all_same(&app, "account removed");

    // bob taken off a file: his very next request is refused (his kept view was warm).
    let last = upload(&app, &ip, &boss, "Last.txt").await;
    ok(&post(&app, &ip, &format!("/api/files/{last}/sharing"), &boss, json!({"people": {"bob": "view"}})).await, "share last");
    let open = format!("/api/files/{last}/sharing");
    ok(&send(&app, &ip, "GET", &open, &bob, &[], vec![]).await, "bob still has it");
    ok(&send(&app, &ip, "GET", &open, &bob, &[], vec![]).await, "bob again (kept view)");
    ok(&post(&app, &ip, &format!("/api/files/{last}/sharing"), &boss, json!({"people": {"bob": "remove"}})).await, "remove bob");
    let g = send(&app, &ip, "GET", &open, &bob, &[], vec![]).await;
    assert!(g.status >= 400, "bob was removed but still opens the sharing: {} {}", g.status, g.json);
    all_same(&app, "share removed");
    let _ = std::fs::remove_dir_all(&app.store.root);
}
