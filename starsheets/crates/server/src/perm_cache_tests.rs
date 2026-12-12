//! Card 334 slice 1: a person's own settings (opening a file, a star) no longer throw away every
//! person's kept permission view, and the account list is read from memory while users.json is
//! unchanged. Any change to accounts, shares or permission-carrying settings still counts on the
//! very next request. Through the real router (rule 13h), three accounts.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;

use super::{Access, access_gen, builds_at};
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

fn user(app: &crate::Shared, name: &str) -> crate::auth::User {
    crate::auth::users(&app.store).into_iter().find(|u| u.username == name).unwrap()
}

/// Fail-first: on main opening a file (Recent) and a star each saved the person's file through
/// `save_json`, which moved `access_gen`, so every person's kept view was built again on their
/// next click. Now neither moves the count and the next requests are answered from the kept views
/// (the build counter does not move: every lookup was a cache hit).
#[tokio::test]
async fn opening_a_file_keeps_everyones_kept_view() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let mut last = String::new();
    for i in 0..300 {
        last = upload(&app, &ip, &boss, &format!("Pic {i}.txt")).await;
    }
    let file = upload(&app, &ip, &ann, "Mine.txt").await;
    let sharing = format!("/api/files/{file}/sharing");
    ok(&post(&app, &ip, &sharing, &ann, json!({"people": {"bob": "view"}})).await, "share to bob");
    let root = app.store.root.clone();
    // Warm every person's view (and the once-a-second settings stamp).
    for who in [&boss, &ann, &bob] {
        ok(&send(&app, &ip, "GET", &sharing, who, &[], vec![]).await, "warm");
    }
    std::thread::sleep(std::time::Duration::from_millis(1100));
    for who in [&boss, &ann, &bob] {
        ok(&send(&app, &ip, "GET", &sharing, who, &[], vec![]).await, "warm 2");
    }
    let gen0 = access_gen(&root);
    let built0 = builds_at(&root);
    // Bob stars the file; then ten rounds of: someone opens a file (Recent is saved), and each
    // of the three people clicks once.
    ok(&post(&app, &ip, &format!("/api/files/{file}/star"), &bob, json!({"on": true})).await, "bob stars");
    let t0 = std::time::Instant::now();
    for round in 0..10 {
        let (who, id) = if round % 2 == 0 { (&bob, &file) } else { (&boss, &last) };
        ok(&send(&app, &ip, "GET", &format!("/api/files/{id}"), who, &[], vec![]).await, "opens");
        for who in [&boss, &ann, &bob] {
            ok(&send(&app, &ip, "GET", &sharing, who, &[], vec![]).await, "next click");
        }
    }
    let per_round = t0.elapsed() / 10;
    assert!(crate::spaces::opened(&app.store, &user(&app, "bob")).contains_key(&file), "the open was saved (the test exercises a settings write)");
    assert!(crate::spaces::starred(&app.store, &user(&app, "bob")).contains(&format!("f:{file}")), "the star was saved");
    let gen1 = access_gen(&root);
    let rebuilt = builds_at(&root) - built0;
    eprintln!(
        "card334 measure: 300 files, 3 people, one open + 3 clicks per round: {per_round:?} per round; access_gen moved {} times, views built again {rebuilt}",
        gen1 - gen0
    );
    assert_eq!(gen1, gen0, "opening a file or a star moved the permission count");
    assert_eq!(rebuilt, 0, "the next clicks built {rebuilt} views again instead of using the kept ones");
    let _ = std::fs::remove_dir_all(&root);
}

/// Fail-first: on main every request read and parsed users.json several times (the person's
/// lookup, the owner check...). Now it is parsed once while the file is unchanged.
#[tokio::test]
async fn requests_read_the_account_list_once() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let _bob = account(&app, &ip, &boss, "bob").await;
    let file = upload(&app, &ip, &ann, "Mine.txt").await;
    let url = format!("/api/files/{file}/sharing");
    let users = app.store.meta().join("users.json");
    ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "warm");
    let before = crate::store::parses_of(&users);
    let t0 = std::time::Instant::now();
    for _ in 0..20 {
        ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "click");
    }
    let per = t0.elapsed() / 20;
    let parsed = crate::store::parses_of(&users) - before;
    eprintln!("card334 measure: 20 requests parsed users.json {parsed} times, {per:?} per request");
    assert!(parsed <= 1, "20 requests parsed users.json {parsed} times (want at most one)");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Guard (passes before and after): with the views and the account list kept, every change to
/// who may do what still counts on the very next request: a share taken off, an account
/// removed through the API, an account removed by hand in users.json, and a setting that carries
/// permissions (the mount key) still moves the permission count.
#[tokio::test]
async fn permission_changes_count_on_the_very_next_request() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let carl = account(&app, &ip, &boss, "carl").await;
    let file = upload(&app, &ip, &boss, "Shared.txt").await;
    let sharing = format!("/api/files/{file}/sharing");
    ok(&post(&app, &ip, &sharing, &boss, json!({"people": {"ann": "view", "bob": "view", "carl": "view"}})).await, "share");
    for who in [&ann, &bob, &carl] {
        ok(&send(&app, &ip, "GET", &sharing, who, &[], vec![]).await, "opens");
        // A settings write in between (Recent): it must not make anything stale either way.
        ok(&send(&app, &ip, "GET", &format!("/api/files/{file}"), who, &[], vec![]).await, "opens the file");
        ok(&send(&app, &ip, "GET", &sharing, who, &[], vec![]).await, "again (kept view)");
    }
    // 1. A share taken off.
    ok(&post(&app, &ip, &sharing, &boss, json!({"people": {"ann": "remove"}})).await, "remove ann");
    let g = send(&app, &ip, "GET", &sharing, &ann, &[], vec![]).await;
    assert!(g.status >= 400, "ann's share was removed but her next request still opens it: {} {}", g.status, g.json);
    // 2. An account removed through the API: its session is refused at once.
    ok(&send(&app, &ip, "DELETE", "/api/users?username=bob", &boss, &[], vec![]).await, "remove bob");
    let g = send(&app, &ip, "GET", &sharing, &bob, &[], vec![]).await;
    assert!(g.status >= 400, "bob's account was removed but his next request still opens it: {} {}", g.status, g.json);
    // 3. An account removed by hand (users.json edited, nothing in Starbase saved).
    let users = app.store.meta().join("users.json");
    let mut all: serde_json::Value = serde_json::from_slice(&std::fs::read(&users).unwrap()).unwrap();
    all["users"].as_array_mut().unwrap().retain(|u| u["username"] != "carl");
    std::fs::write(&users, serde_json::to_vec(&all).unwrap()).unwrap();
    let g = send(&app, &ip, "GET", &sharing, &carl, &[], vec![]).await;
    assert!(g.status >= 400, "carl was removed from users.json by hand but his next request still opens it: {} {}", g.status, g.json);
    assert!(crate::auth::users(&app.store).iter().all(|u| u.username != "carl"), "the account list still names carl");
    // 4. A setting that decides what someone may see still moves the count.
    let ann_user = user(&app, "ann");
    let _ = Access::cached(&app.store, true, Some(&ann_user), false);
    let gen0 = access_gen(&app.store.root);
    crate::mounts::account_key(&app.store, &ann_user).unwrap();
    assert!(access_gen(&app.store.root) > gen0, "the mount key was saved without moving the permission count");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Review 926 (lower point): a damaged person's file is set aside, which drops any mount or
/// library keys it held. A view-only change saved straight after must still move `access_gen`,
/// or the kept views would not learn that those keys are gone. Fail-first: the save went through
/// `save_json_unrelated`, so the count stayed where it was.
#[tokio::test]
async fn damaged_person_file_set_aside_moves_the_count() {
    let (app, ip, boss) = owned().await;
    let _ann = account(&app, &ip, &boss, "ann").await;
    let people = app.store.meta().join("people");
    std::fs::create_dir_all(&people).unwrap();
    std::fs::write(people.join("ann.json"), b"{ not json at all").unwrap();
    let gen0 = access_gen(&app.store.root);
    crate::spaces::update_prefs(&app.store, "ann", |p| {
        p.insert("starred".into(), json!({"x": true}));
    })
    .unwrap();
    assert!(access_gen(&app.store.root) > gen0, "the damaged file was set aside without moving the permission count");
    let _ = std::fs::remove_dir_all(&app.store.root);
}
