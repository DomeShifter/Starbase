//! Card 334 R1 (slice: kept Locked list, kept libraries, kept permission views on the hot
//! routes). A request no longer reads locked.json, every account's Photos settings or a whole
//! new permission view each time; every change still counts on the very next request: a
//! picture moved into Locked is hidden, moved out shows, a library folder removed leaves Photos,
//! a share removed is refused, and nobody ever sees another person's Locked pictures.
//! Through the real router (rule 13h).

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth, sharing};

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

fn has(g: &Got, id: &str) -> bool {
    g.json.to_string().contains(id)
}

/// boss (owner), ann and bob. ann/Trip holds a.jpg and b.jpg, bob/Pics holds c.jpg; Photos is on
/// for both folders and every picture is listed. Returns the app, its folder and path -> id.
async fn fixture(name: &str) -> (Shared, std::path::PathBuf, HashMap<String, String>) {
    let root = tmp(name);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for p in ["ann/Trip/a.jpg", "ann/Trip/b.jpg", "bob/Pics/c.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(60, 40))).unwrap();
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
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Trip", Some("ann"), &[], "").await.status, 200);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=bob/Pics", Some("bob"), &[], "").await.status, 200);
    let t = Instant::now();
    for (who, folder, n) in [("ann", "ann/Trip", 2), ("bob", "bob/Pics", 1)] {
        loop {
            let g = get(&app, &format!("/api/photos?folder={folder}"), Some(who), &[]).await;
            if g.json["photos"].as_array().map_or(0, Vec::len) >= n {
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(60), "{folder} never listed");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    (app, root, ids)
}

/// The hot read routes this slice moved to kept data, for `who`, about picture `id`.
fn routes(id: &str) -> Vec<String> {
    vec!["/api/files".into(), "/api/photos?folder=ann/Trip".into(), format!("/api/files/{id}/picture?size=256")]
}

/// Fail-first: on main the Drive list, a Photos folder list and a Drive picture each built a
/// whole new permission view (and read locked.json, every account's Photos settings) per request.
/// Now a second round of the same requests, with nothing changed, builds and reads nothing.
#[tokio::test]
async fn a_repeated_request_builds_no_view_and_reads_no_settings_again() {
    let (app, root, ids) = fixture("lockcache-reuse").await;
    let b = ids["ann/Trip/b.jpg"].clone();
    // Something is locked, so locked.json exists and has to be read (Bob's own picture).
    assert_eq!(post(&app, "/api/photos/locked/add", "bob", json!({"files": [ids["bob/Pics/c.jpg"]]})).await.json["changed"], 1);
    // Warm: the first round may build.
    for r in routes(&b) {
        assert_eq!(get(&app, &r, Some("ann"), &[]).await.status, 200, "{r}");
    }
    let svc = service(&app.store).unwrap();
    let _ = svc.shows();
    let (builds, parses, reads) = (sharing::builds_at(&root), crate::photos::locked::parses(&app.store), crate::photos::library_reads(&root));
    for _ in 0..3 {
        for r in routes(&b) {
            assert_eq!(get(&app, &r, Some("ann"), &[]).await.status, 200, "{r}");
        }
        let _ = svc.shows();
        assert!(!crate::photos::locked::is_locked(&app.store, &b));
    }
    assert_eq!(sharing::builds_at(&root) - builds, 0, "a permission view was built again with nothing changed");
    assert_eq!(crate::photos::locked::parses(&app.store) - parses, 0, "locked.json was parsed again with nothing changed");
    assert_eq!(crate::photos::library_reads(&root) - reads, 0, "the Photos libraries were read again with nothing changed");
    let _ = std::fs::remove_dir_all(root);
}

/// A picture moved into Locked is gone from everyone's very next Drive list, Photos list and
/// picture (the views were all kept just before); moved out, it is back on the very next one.
#[tokio::test]
async fn locking_hides_on_the_very_next_request_and_unlocking_shows_it_again() {
    let (app, root, ids) = fixture("lockcache-lock").await;
    let a = ids["ann/Trip/a.jpg"].clone();
    app.store.synced_folders().unwrap();
    let shared = post(&app, "/api/folders/sharing?path=ann%2FTrip", "ann", json!({"people": {"bob": "view"}})).await;
    assert_eq!(shared.status, 200, "{}", shared.json);
    // Everyone's views are kept (asked twice).
    for who in ["ann", "bob", "boss"] {
        for _ in 0..2 {
            assert!(has(&get(&app, "/api/files", Some(who), &[]).await, &a), "{who}: Drive list before");
            assert!(has(&get(&app, "/api/photos?folder=ann/Trip", Some(who), &[]).await, &a), "{who}: Photos before");
            assert_eq!(get(&app, &format!("/api/files/{a}/picture?size=256"), Some(who), &[]).await.status, 200, "{who}: picture before");
        }
    }
    assert!(!crate::photos::locked::is_locked(&app.store, &a));
    assert_eq!(post(&app, "/api/photos/locked/add", "ann", json!({"files": [a]})).await.json["changed"], 1);
    assert!(crate::photos::locked::is_locked(&app.store, &a), "a public link sees it locked at once");
    for who in ["ann", "bob", "boss"] {
        assert!(!has(&get(&app, "/api/files", Some(who), &[]).await, &a), "{who}: Drive list right after locking");
        assert!(!has(&get(&app, "/api/photos?folder=ann/Trip", Some(who), &[]).await, &a), "{who}: Photos right after locking");
        assert_ne!(get(&app, &format!("/api/files/{a}/picture?size=256"), Some(who), &[]).await.status, 200, "{who}: picture right after locking");
    }
    // Moved out (Locked opened with the password): back on everyone's very next request.
    assert_eq!(post(&app, "/api/photos/locked/unlock", "ann", json!({"password": "annpassword"})).await.status, 200);
    assert_eq!(post(&app, "/api/photos/locked/remove", "ann", json!({"files": [a]})).await.json["changed"], 1);
    assert!(!crate::photos::locked::is_locked(&app.store, &a));
    for who in ["ann", "bob", "boss"] {
        assert!(has(&get(&app, "/api/files", Some(who), &[]).await, &a), "{who}: Drive list right after unlocking");
        assert!(has(&get(&app, "/api/photos?folder=ann/Trip", Some(who), &[]).await, &a), "{who}: Photos right after unlocking");
        assert_eq!(get(&app, &format!("/api/files/{a}/picture?size=256"), Some(who), &[]).await.status, 200, "{who}: picture after");
    }
    let _ = std::fs::remove_dir_all(root);
}

/// Bob's Locked pictures never reach Ann, even shared with her and with her own Locked open; and
/// Ann's kept view is never handed to Bob (or the other way round).
#[tokio::test]
async fn one_persons_locked_pictures_never_reach_another() {
    let (app, root, ids) = fixture("lockcache-ab").await;
    let (a, c) = (ids["ann/Trip/a.jpg"].clone(), ids["bob/Pics/c.jpg"].clone());
    app.store.synced_folders().unwrap();
    let shared = post(&app, "/api/folders/sharing?path=bob%2FPics", "bob", json!({"people": {"ann": "view"}})).await;
    assert_eq!(shared.status, 200, "{}", shared.json);
    for _ in 0..2 {
        assert!(has(&get(&app, "/api/files", Some("ann"), &[]).await, &c), "shared with Ann");
        assert!(!has(&get(&app, "/api/files", Some("bob"), &[]).await, &a), "Ann's own never in Bob's list");
    }
    assert_eq!(post(&app, "/api/photos/locked/add", "bob", json!({"files": [c]})).await.json["changed"], 1);
    assert_eq!(post(&app, "/api/photos/locked/add", "ann", json!({"files": [a]})).await.json["changed"], 1);
    assert_eq!(post(&app, "/api/photos/locked/unlock", "ann", json!({"password": "annpassword"})).await.status, 200);
    for _ in 0..2 {
        assert!(!has(&get(&app, "/api/files", Some("ann"), &[]).await, &c), "Bob's locked picture in Ann's Drive list");
        assert!(!has(&get(&app, "/api/photos?folder=bob/Pics", Some("ann"), &[]).await, &c), "in Ann's Photos");
        assert_ne!(get(&app, &format!("/api/files/{c}/picture?size=256"), Some("ann"), &[]).await.status, 200);
        let mine = get(&app, "/api/photos/locked", Some("ann"), &[]).await;
        assert!(has(&mine, &a) && !has(&mine, &c), "Ann's Locked holds hers only: {}", mine.json);
        let ids_now = get(&app, "/api/photos/locked/ids", Some("ann"), &[]).await;
        assert!(has(&ids_now, &a) && !has(&ids_now, &c), "{}", ids_now.json);
        assert_eq!(get(&app, "/api/photos/locked", Some("bob"), &[]).await.json["unlocked"], false, "Ann's open Locked is not Bob's");
        assert!(!has(&get(&app, "/api/files", Some("bob"), &[]).await, &a));
    }
    let _ = std::fs::remove_dir_all(root);
}

/// A folder taken out of Ann's Photos library (Settings > Folders) leaves Photos on the very next
/// request, and the kept libraries the workers use drop it at once too.
#[tokio::test]
async fn a_removed_library_folder_leaves_photos_at_once() {
    let (app, root, ids) = fixture("lockcache-lib").await;
    let a = ids["ann/Trip/a.jpg"].clone();
    assert_eq!(post(&app, "/api/library-paths/photos-mode", "ann", json!({"mode": "only"})).await.status, 200);
    let added = post(&app, "/api/library-paths/photos-only", "ann", json!({"path": "ann/Trip"})).await;
    assert_eq!(added.status, 200, "{}", added.json);
    let entry = added.json["entry"]["id"].as_str().unwrap().to_string();
    let svc = service(&app.store).unwrap();
    for _ in 0..2 {
        assert!(has(&get(&app, "/api/photos?all=1", Some("ann"), &[]).await, &a), "in the library before");
        assert!(svc.shows()("ann/Trip/a.jpg"), "kept libraries hold it before");
    }
    let removed = send(&app, "DELETE", &format!("/api/library-paths/photos-only/{entry}"), Some("ann"), &[], "{}").await;
    assert_eq!(removed.status, 200, "{}", removed.json);
    assert!(!svc.shows()("ann/Trip/a.jpg"), "the kept libraries still held a removed library folder");
    assert!(!has(&get(&app, "/api/photos?all=1", Some("ann"), &[]).await, &a), "All photos right after the removal");
    let _ = std::fs::remove_dir_all(root);
}

/// A share taken away counts on the very next request (the view was kept just before).
#[tokio::test]
async fn a_share_removed_is_refused_on_the_very_next_request() {
    let (app, root, ids) = fixture("lockcache-share").await;
    let b = ids["ann/Trip/b.jpg"].clone();
    let g = post(&app, &format!("/api/files/{b}/sharing"), "ann", json!({"people": {"bob": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    for _ in 0..2 {
        assert!(has(&get(&app, "/api/files", Some("bob"), &[]).await, &b), "shared with Bob");
        assert_eq!(get(&app, &format!("/api/files/{b}/picture?size=256"), Some("bob"), &[]).await.status, 200);
    }
    let g = post(&app, &format!("/api/files/{b}/sharing"), "ann", json!({"people": {"bob": "remove"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert!(!has(&get(&app, "/api/files", Some("bob"), &[]).await, &b), "Bob's Drive list right after the share went");
    assert_eq!(get(&app, &format!("/api/files/{b}/picture?size=256"), Some("bob"), &[]).await.status, 403);
    assert_eq!(sharing::file_role(&app.store, true, auth::users(&app.store).iter().find(|u| u.username == "bob"), &b), sharing::Role::None);
    let _ = std::fs::remove_dir_all(root);
}
