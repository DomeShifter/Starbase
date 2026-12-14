//! Card 312 S2: requests reuse the kept permission view (`Access::cached`) instead of building a
//! new one each time, and the kept view is always exactly what a fresh build would give, after
//! every kind of change to who may see what. Through the real router (rule 13h).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;

use std::time::{Duration, Instant};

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
    ok(&send(&app, &ip, "DELETE", "/api/users?username=eve", &boss, &[], vec![]).await, "remove eve");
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

/// Card 312 S2 review 2 (fail-first): the cache key stat'ed every settings file (on the NAS
/// share in production) on EVERY request. Now 1000 requests make about one stat round a second.
#[tokio::test]
async fn key_stats_the_settings_files_at_most_once_a_second() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let file = upload(&app, &ip, &ann, "Mine.txt").await;
    let url = format!("/api/files/{file}/sharing");
    ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "warm");
    let root = app.store.root.clone();
    let before = crate::mounts::stat_rounds(&root);
    let t0 = Instant::now();
    for _ in 0..1000 {
        ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "request");
    }
    let took = t0.elapsed();
    let rounds = crate::mounts::stat_rounds(&root) - before;
    let t1 = Instant::now();
    for _ in 0..1000 {
        let _ = crate::mounts::table_stamp(&app.store);
    }
    let per_key = t1.elapsed() / 1000;
    eprintln!("card312 measure: 1000 requests in {took:?} made {rounds} stat rounds; key cost {per_key:?} per request");
    let allowed = 2 + took.as_secs();
    assert!(rounds <= allowed, "1000 requests in {took:?} made {rounds} stat rounds of the settings files (allowed {allowed}); key {per_key:?}");
    assert!(per_key < Duration::from_millis(1), "the cache key costs {per_key:?} per request");
    let _ = std::fs::remove_dir_all(&root);
}

/// Review 2: Starbase's own writes move `access_gen` at once, so a share taken off through the
/// API is refused on the very next request, with no wait for the once-a-second file stamp.
#[tokio::test]
async fn api_removal_is_denied_on_the_very_next_request() {
    let (app, ip, boss) = owned().await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let file = upload(&app, &ip, &boss, "Last.txt").await;
    let open = format!("/api/files/{file}/sharing");
    ok(&post(&app, &ip, &open, &boss, json!({"people": {"bob": "view"}})).await, "share");
    ok(&send(&app, &ip, "GET", &open, &bob, &[], vec![]).await, "bob opens");
    ok(&send(&app, &ip, "GET", &open, &bob, &[], vec![]).await, "bob again (kept view, stamp warm)");
    ok(&post(&app, &ip, &open, &boss, json!({"people": {"bob": "remove"}})).await, "remove bob");
    let g = send(&app, &ip, "GET", &open, &bob, &[], vec![]).await;
    assert!(g.status >= 400, "bob was removed but his next request still opens it: {} {}", g.status, g.json);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Review 2: a grant taken back BY HAND (mounts.json edited, nothing in Starbase saved) rides
/// the once-a-second file stamp: refused within 2 s.
#[tokio::test]
async fn hand_edit_is_denied_within_two_seconds() {
    let (app, ip, boss) = owned().await;
    let _ann = account(&app, &ip, &boss, "ann").await;
    let linked = "ann/starbase-mounts/Media";
    std::fs::create_dir_all(app.store.full(linked)).unwrap();
    let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let key = crate::mounts::account_key(&app.store, &me).unwrap();
    let grants = app.store.meta().join("mounts.json");
    app.store.save_json(&grants, &json!({ key: { "mm": linked } })).unwrap();
    crate::mounts::fake_mount(&app.store, linked);
    let warm = Access::cached(&app.store, true, Some(&me), false);
    assert!(warm.private_roots.iter().any(|r| r == linked), "the grant counts while given: {:?}", warm.private_roots);
    let _ = Access::cached(&app.store, true, Some(&me), false);
    std::fs::write(&grants, b"{}").unwrap();
    let t0 = Instant::now();
    loop {
        let kept = Access::cached(&app.store, true, Some(&me), false);
        if kept.private_roots.is_empty() {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(2), "a grant removed by hand still counts after {:?}: {:?}", t0.elapsed(), kept.private_roots);
        std::thread::sleep(Duration::from_millis(20));
    }
    eprintln!("card312 measure: hand edit noticed after {:?}", t0.elapsed());
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Review 2: a settings file that can't be stat'ed (a NAS error) fails closed: the kept view is
/// built again on every stamp refresh (about once a second), never kept granting.
#[tokio::test]
async fn stat_error_rebuilds_the_view_every_refresh() {
    let (app, ip, boss) = owned().await;
    let _ann = account(&app, &ip, &boss, "ann").await;
    let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let root = app.store.root.clone();
    let _ = Access::cached(&app.store, true, Some(&me), false);
    crate::mounts::fail_stats(&root, true);
    let before = builds_at(&root);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(2600) {
        let _ = Access::cached(&app.store, true, Some(&me), false);
        std::thread::sleep(Duration::from_millis(20));
    }
    crate::mounts::fail_stats(&root, false);
    let built = builds_at(&root) - before;
    assert!(built >= 2, "with the settings files unreadable for 2.6 s the kept view was built {built} times (want one per refresh)");
    let _ = std::fs::remove_dir_all(&root);
}

/// The settings files and the server folder as the once-a-second stamp sees them (diagnostic).
fn disk_stamps(app: &crate::Shared) -> Vec<(String, String)> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = app.store.meta();
    let mut out: Vec<(String, String)> = [
        "mounts.json",
        "mount-access.json",
        "sharing.json",
        "users.json",
        "locked.json",
        "retired.json",
        "missing.json",
        "index.json",
        "folders.json",
    ]
    .iter()
    .map(|n| {
        (n.to_string(), std::fs::metadata(meta.join(n)).map_or("-".into(), |m| format!("{} {} {} {}", m.len(), m.mtime(), m.mtime_nsec(), m.ino())))
    })
    .collect();
    out.push(("<root>".into(), std::fs::metadata(&app.store.root).map_or("-".into(), |m| format!("{} {} {}", m.mtime(), m.mtime_nsec(), m.ino()))));
    out
}

/// The flake behind `gate_requests_reuse_the_kept_view` made deterministic: a person's first
/// upload (no access change: no `access_gen` move, card 276) lands after a stamp refresh; the next
/// refresh, a second later, must not build the kept views again.
#[tokio::test]
async fn an_upload_does_not_rebuild_kept_views_a_second_later() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let theirs = upload(&app, &ip, &boss, "Pic.txt").await;
    let root = app.store.root.clone();
    // A fresh stamp round first, so the upload below lands after it.
    std::thread::sleep(Duration::from_millis(1100));
    ok(&send(&app, &ip, "GET", &format!("/api/files/{theirs}/sharing"), &boss, &[], vec![]).await, "refresh");
    let s0 = disk_stamps(&app);
    let file = upload(&app, &ip, &ann, "Mine.txt").await;
    let url = format!("/api/files/{file}/sharing");
    ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "warm");
    let s1 = disk_stamps(&app);
    let before = builds_at(&root);
    std::thread::sleep(Duration::from_millis(1100));
    for _ in 0..5 {
        ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "next second");
    }
    let built = builds_at(&root) - before;
    let moved: Vec<_> = s0.iter().zip(&s1).filter(|(a, b)| a != b).map(|(a, b)| format!("{}: {} -> {}", a.0, a.1, b.1)).collect();
    assert_eq!(built, 0, "an upload (no access change) built {built} new views; moved on disk: {moved:?}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The gate flake made deterministic: the same steps as `gate_requests_reuse_the_kept_view`, but
/// the settings-file stamp is stat'ed again right after the warm request (as the 1 s refresh, or
/// another test's server folder clearing the stamps, does at a random moment in the full suite).
#[tokio::test]
async fn a_stamp_refresh_after_uploads_rebuilds_no_view() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    for i in 0..300 {
        upload(&app, &ip, &boss, &format!("Pic {i}.txt")).await;
    }
    let file = upload(&app, &ip, &ann, "Mine.txt").await;
    let root = app.store.root.clone();
    let url = format!("/api/files/{file}/sharing");
    ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "warm");
    let moved = crate::mounts::moved_since_last_round(&app.store);
    let before = builds_at(&root);
    crate::mounts::expire_files_stamp(&app.store);
    for _ in 0..20 {
        ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "sharing");
    }
    let built = builds_at(&root) - before;
    assert_eq!(built, 0, "a stamp refresh with no access change built {built} new views; moved since the last round: {moved:?}");
    let _ = std::fs::remove_dir_all(&root);
}

/// Diagnostic: the gate test's steps, then requests for 5 s: any view built, and where every
/// `access_gen` move after the warm request came from.
#[tokio::test]
async fn diag_gate_builds_over_five_seconds() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    for i in 0..300 {
        upload(&app, &ip, &boss, &format!("Pic {i}.txt")).await;
    }
    let file = upload(&app, &ip, &ann, "Mine.txt").await;
    let root = app.store.root.clone();
    let url = format!("/api/files/{file}/sharing");
    ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "warm");
    let before = builds_at(&root);
    let bumps0 = super::BUMPS.lock().unwrap().get(&root).map_or(0, Vec::len);
    let gen0 = super::access_gen(&root);
    let t0 = Instant::now();
    let mut log = Vec::new();
    let mut last = before;
    while t0.elapsed() < Duration::from_secs(5) {
        ok(&send(&app, &ip, "GET", &url, &ann, &[], vec![]).await, "sharing");
        let b = builds_at(&root);
        if b != last {
            log.push(format!("build at {:?} gen {}", t0.elapsed(), super::access_gen(&root)));
            last = b;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let bumps: Vec<String> = super::BUMPS
        .lock()
        .unwrap()
        .get(&root)
        .map(|v| {
            v[bumps0..]
                .iter()
                .map(|b| {
                    b.lines().filter(|l| l.contains("starsheets_server::") && !l.contains("bump_access_gen")).take(6).collect::<Vec<_>>().join(" | ")
                })
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(builds_at(&root) - before, 0, "gen {gen0}->{}: builds {log:?}; bumps after warm: {bumps:#?}", super::access_gen(&root));
    let _ = std::fs::remove_dir_all(&root);
}
