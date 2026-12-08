//! Card 292: a folder shared with me (view) lists its pictures in Photos, an "-edited.jpg" too,
//! and nothing outside the shared folder.

use super::http::{get, send};
use super::*;
use crate::{Shared, auth};
use serde_json::json;

#[tokio::test]
async fn a_viewer_lists_the_pictures_of_a_folder_shared_with_them() {
    viewer_lists(false).await;
}

/// The owner has Photos on for the folder already.
#[tokio::test]
async fn a_viewer_lists_the_pictures_when_the_owner_has_photos_on() {
    viewer_lists(true).await;
}

async fn viewer_lists(owner_on: bool) {
    use crate::sharing::{self, Item};
    let root = tmp("shared-view");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, b) in [
        ("ann/Dupes/PXL_1-edited.jpg", jpeg(&halves(60, 40))),
        ("ann/Dupes/plain.jpg", jpeg(&halves(40, 60))),
        ("ann/Private/secret.jpg", jpeg(&halves(50, 50))),
    ] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let _ = s.synced_index().unwrap();
    let id = s.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Dupes").unwrap().0.clone();
    sharing::update(&s, Item::Folder(&id), "ann/Dupes", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    if owner_on {
        assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Dupes", Some("ann"), &[], "").await.status, 200);
    }
    let names = |j: &serde_json::Value| -> Vec<String> {
        let mut v: Vec<String> = j["photos"].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(str::to_string)).collect();
        v.sort();
        v
    };
    let want = ["PXL_1-edited.jpg", "plain.jpg"];
    let t = Instant::now();
    let mut last = json!(null);
    while t.elapsed() < Duration::from_secs(20) {
        let g = get(&app, "/api/photos?folder=ann/Dupes", Some("bob"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        last = g.json;
        if names(&last) == want {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(names(&last), want, "viewer sees the shared folder's pictures: {last}");
    // Asked again (a cached empty answer would stick).
    let g = get(&app, "/api/photos?folder=ann/Dupes", Some("bob"), &[]).await;
    assert_eq!(names(&g.json), want, "{}", g.json);
    // Nothing outside it.
    for f in ["ann/Private", "ann"] {
        let g = get(&app, &format!("/api/photos?folder={f}"), Some("bob"), &[]).await;
        assert!(!g.json.to_string().contains("secret.jpg"), "{f}: {}", g.json);
    }
    let g = get(&app, "/api/photos?all=1", Some("bob"), &[]).await;
    assert!(!g.json.to_string().contains("secret.jpg"), "all: {}", g.json);
    // Ann's own view is unchanged.
    let _ = send(&app, "POST", "/api/photos/enable?folder=ann/Dupes", Some("ann"), &[], "").await;
    let g = get(&app, "/api/photos?folder=ann/Dupes", Some("ann"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
}

/// Card 292 (James 8 Dec): the SERVER OWNER, given a folder as "Can view" by another account,
/// opened it in Photos and saw "0 pictures". The same for a normal account, as a control.
#[tokio::test]
async fn the_server_owner_sees_a_folder_shared_with_them_as_view() {
    receiver_sees("boss", false).await;
}

#[tokio::test]
async fn a_normal_account_sees_a_folder_shared_with_them_as_view() {
    receiver_sees("bob", false).await;
}

/// Card 292, the real cause: the SHARER keeps Photos to "Only these folders" (Settings >
/// Folders) without the shared folder. Their picks shape only their own Library; the receiver
/// still sees the folder's pictures (the scanner used to skip a folder outside every library).
#[tokio::test]
async fn a_receiver_sees_a_shared_folder_outside_the_sharers_photo_picks() {
    receiver_sees("bob", true).await;
}

#[tokio::test]
async fn the_server_owner_sees_a_shared_folder_outside_the_sharers_photo_picks() {
    receiver_sees("boss", true).await;
}

async fn receiver_sees(who: &str, sharer_picks: bool) {
    use crate::sharing::{self, Item};
    let root = tmp(&format!("shared-292-{who}"));
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let p = "ann/Duplicates test/PXL_2-edited.jpg";
    std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
    std::fs::write(s.full(p), jpeg(&halves(60, 40))).unwrap();
    std::fs::create_dir_all(s.full("ann/Holiday")).unwrap();
    std::fs::write(s.full("ann/Holiday/beach.jpg"), jpeg(&halves(40, 60))).unwrap();
    let _ = s.synced_index().unwrap();
    let id = s.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Duplicates test").unwrap().0.clone();
    sharing::update(&s, Item::Folder(&id), "ann/Duplicates test", &json!({"people": {who: "view"}}), sharing::Role::Owner).unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    if sharer_picks {
        // Through the Settings routes, as the app does: Photos looks only in ann/Holiday.
        let r = send(&app, "POST", "/api/library-paths/photos-mode", Some("ann"), &[], &json!({"mode": "only"}).to_string()).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let r = send(&app, "POST", "/api/library-paths/photos-only", Some("ann"), &[], &json!({"path": "ann/Holiday"}).to_string()).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let ann = auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
        assert!(!crate::mounts::photo_allows(crate::mounts::photo_scope(&app.store, &ann).as_deref(), p), "ann's picks leave the shared folder out");
    }
    // The app opens a shared folder by its id (the side menu's "Shared with me" row).
    let url = format!("/api/photos?folder_id={id}");
    let t = Instant::now();
    let mut last = json!(null);
    while t.elapsed() < Duration::from_secs(20) {
        let g = get(&app, &url, Some(who), &[]).await;
        assert_eq!(g.status, 200, "{who}: {}", g.json);
        last = g.json;
        if last.to_string().contains("PXL_2-edited.jpg") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(last.to_string().contains("PXL_2-edited.jpg"), "{who} sees the shared folder's picture: {last}");
    // The side menu's count and the whole library know it too.
    let t = Instant::now();
    let mut c = json!(null);
    while t.elapsed() < Duration::from_secs(10) {
        c = get(&app, "/api/photos?counts=1", Some(who), &[]).await.json;
        if c["folders"].as_object().is_some_and(|m| m.values().any(|v| v.as_u64() == Some(1))) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(c["folders"].as_object().is_some_and(|m| m.values().any(|v| v.as_u64() == Some(1))), "{who}: side-menu count: {c}");
    // Not in the whole library (James, card 316 decision 4): only in the folder and its row.
    let g = get(&app, "/api/photos?all=1", Some(who), &[]).await;
    assert!(!g.json.to_string().contains("PXL_2-edited.jpg"), "{who}: not in All photos: {}", g.json);
    if sharer_picks {
        // Ann's own Library still follows her picks: the shared folder is not in it.
        let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
        assert!(!g.json.to_string().contains("PXL_2-edited.jpg"), "ann's library follows her picks: {}", g.json);
    }
}

/// Card 252: Photos for a folder reached only by its link (`lib.shown`, each photo's `folder` and
/// `where`) never names the owner's folders above it; the owner still sees the real path.
#[tokio::test]
async fn photos_of_a_linked_folder_never_show_the_owners_path() {
    use crate::sharing::{self, Item};
    let root = tmp("shared-path-252");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let p = "ann/Private/Trip/beach.jpg";
    std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
    std::fs::write(s.full(p), jpeg(&halves(60, 40))).unwrap();
    let q = "ann/Private/Linked/hidden.jpg";
    std::fs::create_dir_all(s.full(q).parent().unwrap()).unwrap();
    std::fs::write(s.full(q), jpeg(&halves(50, 30))).unwrap();
    let _ = s.synced_index().unwrap();
    let ids = s.synced_folders().unwrap();
    let id_of = |p: &str| ids.iter().find(|(_, f)| *f == p).unwrap().0.clone();
    let (id, link_id) = (id_of("ann/Private/Trip"), id_of("ann/Private/Linked"));
    // Photos lists folders shared by name (a link-only folder stays in Drive only, card 218/246).
    sharing::update(&s, Item::Folder(&id), "ann/Private/Trip", &json!({"people": {"bob": "view"}, "link": "view"}), sharing::Role::Owner).unwrap();
    sharing::update(&s, Item::Folder(&link_id), "ann/Private/Linked", &json!({"link": "view"}), sharing::Role::Owner).unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    // A recipient only ever knows the folder by its stand-in (`~<id>/Trip`, as "Shared with me"
    // lists it), never ann's real path.
    let _ = send(&app, "POST", "/api/photos/enable?folder=ann/Private/Trip", Some("ann"), &[], "").await;
    let stand_in = format!("~{id}/Trip");
    let t = Instant::now();
    let mut last = json!(null);
    while t.elapsed() < Duration::from_secs(20) {
        let g = get(&app, &format!("/api/photos?folder={stand_in}"), Some("bob"), &[]).await;
        last = g.json;
        if last.to_string().contains("beach.jpg") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let text = last.to_string();
    assert!(text.contains("beach.jpg"), "bob sees the linked folder's picture: {last}");
    assert!(!text.contains("Private") && !text.contains("ann/"), "bob is shown ann's folders: {text}");
    // A link-only folder is not enabled for Photos: bob gets no pictures, and the answer names nothing but the stand-in.
    let g = get(&app, &format!("/api/photos?folder=~{link_id}/Linked"), Some("bob"), &[]).await;
    assert!(g.json["photos"].as_array().is_none_or(|a| a.is_empty()), "link-only folder is not in Photos: {} {}", g.status, g.json);
    let t2 = g.json.to_string();
    assert!(!t2.contains("Private") && !t2.contains("ann/") && !t2.contains("hidden.jpg"), "refusal leaks: {t2}");
    let g = get(&app, "/api/photos?folder=ann/Private/Trip", Some("ann"), &[]).await;
    assert!(g.json.to_string().contains("ann/Private/Trip"), "ann's own answer is unchanged: {}", g.json);
}

/// Card 292 (James's live bug): Bob's Photos is already on, then Ann shares a folder with him.
/// Its picture is in his side-menu counts and his library within seconds, without him opening
/// it (it used to wait for the next rescan, ~60 s); un-sharing takes it away at once.
#[tokio::test]
async fn a_folder_shared_after_my_photos_is_on_shows_at_once_and_unsharing_hides_it() {
    let root = tmp("shared-292-late");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    std::fs::create_dir_all(s.full("bob/Mine")).unwrap();
    std::fs::write(s.full("bob/Mine/own.jpg"), jpeg(&halves(40, 60))).unwrap();
    let p = "ann/Late share/late.jpg";
    std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
    std::fs::write(s.full(p), jpeg(&halves(60, 40))).unwrap();
    let _ = s.synced_index().unwrap();
    let _ = s.synced_folders().unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    // Bob turns Photos on for his own folder and his picture is listed.
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=bob", Some("bob"), &[], "").await.status, 200);
    let shows = |j: &serde_json::Value, name: &str| j.to_string().contains(name);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) && !shows(&get(&app, "/api/photos?all=1", Some("bob"), &[]).await.json, "own.jpg") {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(shows(&get(&app, "/api/photos?all=1", Some("bob"), &[]).await.json, "own.jpg"), "bob's own picture is listed first");
    // Now Ann shares her folder with him, through the route the app uses.
    let share = |who: serde_json::Value| {
        let app = app.clone();
        async move {
            let r = send(&app, "POST", "/api/folders/sharing?path=ann%2FLate%20share", Some("ann"), &[], &json!({"people": who}).to_string()).await;
            assert!(r.status < 300, "share: {} {}", r.status, r.json);
        }
    };
    share(json!({"bob": "view"})).await;
    // Seconds, not the ~60 s rescan: the folder's own side-menu row counts it ...
    let t = Instant::now();
    let mut c = json!(null);
    while t.elapsed() < Duration::from_secs(8) {
        c = get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json;
        if late_row(&c) == Some(1) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(late_row(&c), Some(1), "bob's shared-folder row counts the shared picture: {c}");
    // ... but All photos, its total, People, Places and Moments don't (card 316 decision 4).
    assert_eq!(c["total"].as_u64(), Some(1), "bob's All photos total is his own picture only: {c}");
    let all = get(&app, "/api/photos?all=1", Some("bob"), &[]).await.json;
    assert!(!shows(&all, "late.jpg") && shows(&all, "own.jpg"), "bob's All photos leaves the shared picture out: {all}");
    // The app's side menu counts its rows from this all=1 reply: the shared folder's row still
    // gets its count from it (kit picks12 showed "From Ada · Can view" with no number).
    assert_eq!(late_row(&json!({"folders": all["shared_folders"]})), Some(1), "all=1 carries the shared row's count: {all}");
    not_in_people_places_moments(&app, "bob", "ann/Late share/late.jpg").await;
    // Un-sharing takes the row away at once (no waiting).
    share(json!({"bob": "remove"})).await;
    let c = get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json;
    assert_eq!(late_row(&c), None, "un-shared: bob's row count goes at once: {c}");
    assert_eq!(c["total"].as_u64(), Some(1), "un-shared: bob's total unchanged: {c}");
}

/// The side-menu count of the "Late share" folder, if listed.
fn late_row(c: &serde_json::Value) -> Option<u64> {
    c["folders"].as_object()?.iter().find(|(k, _)| k.contains("Late share")).and_then(|(_, v)| v.as_u64())
}

/// `who`'s People (the pictures its faces come from), Places and Moments leave `path` out.
async fn not_in_people_places_moments(app: &Shared, who: &str, path: &str) {
    let me = auth::users(&app.store).into_iter().find(|u| u.username == who);
    let svc = service(&app.store).unwrap();
    let vis = crate::photos::people::visible(app, &svc, &me);
    assert!(!vis.values().flatten().any(|s| s.1 == path), "{who}: {path} is not in People");
    let acc = crate::sharing::Access::new(&app.store, true, me.as_ref());
    let id = acc.file_paths.iter().find(|(_, p)| p.as_str() == path).map(|(i, _)| i.clone()).expect("the shared picture has an id");
    for url in ["/api/photos/places", "/api/photos/events"] {
        let g = get(app, url, Some(who), &[]).await;
        assert!(!g.json.to_string().contains(&id), "{who}: {path} is not in {url}: {}", g.json);
    }
}

/// Card 292 review: sharing a folder changes nothing the OWNER sees, and un-sharing takes back
/// what only the share switched on. With picks ("Only these folders", the folder outside them)
/// and with Photos' default settings (where a switched-on folder would join her library).
#[tokio::test]
async fn sharing_changes_nothing_the_owner_sees_with_picks() {
    owner_unchanged(true).await;
}

#[tokio::test]
async fn sharing_changes_nothing_the_owner_sees_with_default_settings() {
    owner_unchanged(false).await;
}

async fn owner_unchanged(picks: bool) {
    let root = tmp(&format!("shared-292-owner-{picks}"));
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    // copy.jpg is the same picture as beach.jpg: once read, it would make a Duplicates group.
    for (p, w) in [("bob/Mine/own.jpg", 40), ("ann/Holiday/beach.jpg", 50), ("ann/Late share/late.jpg", 60), ("ann/Late share/copy.jpg", 50)] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(w, 100 - w))).unwrap();
    }
    let _ = s.synced_index().unwrap();
    let _ = s.synced_folders().unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    let ok = |r: super::http::Got| assert!(r.status < 300, "{} {}", r.status, r.json);
    // What the owner side sees besides Ann's library: her Duplicates and Look-alikes, and the
    // shared folder's own view as the server owner (who owns every folder; opening it changes
    // nothing for him, while Ann opening it under "all of My files" would switch it on).
    let extras = |app: Shared| async move {
        let d = get(&app, "/api/photos/duplicates", Some("ann"), &[]).await.json;
        let l = get(&app, "/api/photos/lookalikes", Some("ann"), &[]).await.json;
        let v = get(&app, "/api/photos?folder=ann%2FLate%20share", Some("boss"), &[]).await.json;
        let shows = |j: &serde_json::Value| j.to_string().contains("copy.jpg") || j.to_string().contains("late.jpg");
        json!({"dups": [d["total"], d["groups"], shows(&d)], "lookalikes": [l["total"], l["groups"], shows(&l)], "folder": [v["enabled"], shows(&v)]})
    };
    if picks {
        ok(send(&app, "POST", "/api/library-paths/photos-mode", Some("ann"), &[], &json!({"mode": "only"}).to_string()).await);
        ok(send(&app, "POST", "/api/library-paths/photos-only", Some("ann"), &[], &json!({"path": "ann/Holiday"}).to_string()).await);
    }
    ok(send(&app, "POST", "/api/photos/enable?folder=ann%2FHoliday", Some("ann"), &[], "").await);
    ok(send(&app, "POST", "/api/photos/enable?folder=bob", Some("bob"), &[], "").await);
    let ann = || auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let scope = crate::mounts::photo_scope(&app.store, &ann());
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) && !get(&app, "/api/photos?all=1", Some("ann"), &[]).await.json.to_string().contains("beach.jpg") {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let before = get(&app, "/api/photos?counts=1", Some("ann"), &[]).await.json;
    assert_eq!(before["total"].as_u64(), Some(1), "ann's library before: {before}");
    let svc = service(&app.store).unwrap();
    let on_before = svc.enabled.lock().unwrap().clone();
    let extras_before = extras(app.clone()).await;
    let share = |who: serde_json::Value| {
        let app = app.clone();
        async move {
            let r = send(&app, "POST", "/api/folders/sharing?path=ann%2FLate%20share", Some("ann"), &[], &json!({"people": who}).to_string()).await;
            assert!(r.status < 300, "share: {} {}", r.status, r.json);
        }
    };
    share(json!({"bob": "view"})).await;
    // Bob's row shows it, so the folder was read ...
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) && late_row(&get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json) != Some(2) {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(late_row(&get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json), Some(2), "bob's row counts both");
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) && svc.rows("ann/Late share", true).iter().filter(|r| r.hash.is_some()).count() < 2 {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(svc.rows("ann/Late share", true).iter().filter(|r| r.hash.is_some()).count(), 2, "both shared pictures were read");
    // Review A/B (d0a74cc0): her Duplicates, Look-alikes and her view of the folder are unchanged.
    assert_eq!(extras(app.clone()).await, extras_before, "ann's Duplicates, Look-alikes and folder view are unchanged");
    // ... and Ann sees exactly what she saw before: library, total, People, Places, Moments, picks.
    let all = get(&app, "/api/photos?all=1", Some("ann"), &[]).await.json;
    assert!(!all.to_string().contains("late.jpg"), "ann's All photos is unchanged: {all}");
    let c = get(&app, "/api/photos?counts=1", Some("ann"), &[]).await.json;
    assert_eq!(c["total"], before["total"], "ann's total is unchanged: {c}");
    not_in_people_places_moments(&app, "ann", "ann/Late share/late.jpg").await;
    assert_eq!(crate::mounts::photo_scope(&app.store, &ann()), scope, "ann's picks are unchanged");
    // Un-shared: the share's switch goes, its pictures are forgotten, Ann's own switches stay.
    share(json!({"bob": "remove"})).await;
    let t = Instant::now();
    // The switch goes first (so nothing new is read there), then its pictures: wait for both.
    while t.elapsed() < Duration::from_secs(10) && (svc.covers("ann/Late share") || !svc.rows("ann/Late share", true).is_empty()) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!svc.covers("ann/Late share"), "the share's switch is gone");
    assert_eq!(*svc.enabled.lock().unwrap(), on_before, "switches are as before the share");
    assert!(svc.rows("ann/Late share", true).is_empty(), "its pictures are forgotten");
    let all = get(&app, "/api/photos?all=1", Some("ann"), &[]).await.json;
    assert!(!all.to_string().contains("late.jpg") && all.to_string().contains("beach.jpg"), "ann's library after: {all}");
}

/// Card 292 review C: an owner's own choice takes over a switch made only for a share, so the
/// folder joins her library like any folder she picks. Through "all of My files" (opening it)
/// and through "Only these folders" (picking it, then the scanner's pass).
#[tokio::test]
async fn opening_a_shared_folder_with_all_of_my_files_puts_it_in_my_library() {
    owner_pick_takes_over(false).await;
}

#[tokio::test]
async fn picking_a_shared_folder_puts_it_in_my_library() {
    owner_pick_takes_over(true).await;
}

/// Card 292 re-review at 737fa1d2: uploading into the shared folder under "all of My files"
/// (card 181) makes it hers too, so the new picture shows in her All photos at once.
#[tokio::test]
async fn uploading_into_a_shared_folder_with_all_of_my_files_puts_it_in_my_library() {
    owner_pick_takes_over_by(Some("upload")).await;
}

async fn owner_pick_takes_over(picks: bool) {
    owner_pick_takes_over_by(picks.then_some("pick")).await;
}

async fn owner_pick_takes_over_by(how: Option<&str>) {
    let picks = how == Some("pick");
    let root = tmp(&format!("shared-292-pick-{how:?}"));
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, w) in [("bob/Mine/own.jpg", 40), ("ann/Holiday/beach.jpg", 50), ("ann/Late share/late.jpg", 60)] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(w, 100 - w))).unwrap();
    }
    let _ = s.synced_index().unwrap();
    let _ = s.synced_folders().unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    let ok = |r: super::http::Got| assert!(r.status < 300, "{} {}", r.status, r.json);
    if picks {
        ok(send(&app, "POST", "/api/library-paths/photos-mode", Some("ann"), &[], &json!({"mode": "only"}).to_string()).await);
        ok(send(&app, "POST", "/api/library-paths/photos-only", Some("ann"), &[], &json!({"path": "ann/Holiday"}).to_string()).await);
    }
    ok(send(&app, "POST", "/api/photos/enable?folder=ann%2FHoliday", Some("ann"), &[], "").await);
    ok(send(&app, "POST", "/api/photos/enable?folder=bob", Some("bob"), &[], "").await);
    ok(send(&app, "POST", "/api/folders/sharing?path=ann%2FLate%20share", Some("ann"), &[], &json!({"people": {"bob": "view"}}).to_string()).await);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) && late_row(&get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json) != Some(1) {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(late_row(&get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json), Some(1), "bob's row counts it");
    let all = get(&app, "/api/photos?all=1", Some("ann"), &[]).await.json;
    assert!(!all.to_string().contains("late.jpg"), "not hers yet: {all}");
    // Now Ann makes it her own.
    let svc = service(&app.store).unwrap();
    if picks {
        ok(send(&app, "POST", "/api/library-paths/photos-only", Some("ann"), &[], &json!({"path": "ann/Late share"}).to_string()).await);
        let s2 = svc.clone();
        tokio::task::spawn_blocking(move || s2.full_scan()).await.unwrap();
    } else if how == Some("upload") {
        let up = send(&app, "POST", "/api/files?folder=ann%2FLate%20share&name=new.jpg&as_is=1", Some("ann"), &[], "x").await;
        assert!(up.status < 300, "upload: {} {}", up.status, up.json);
    } else {
        let v = get(&app, "/api/photos?folder=ann%2FLate%20share", Some("ann"), &[]).await.json;
        assert_eq!(v["enabled"], json!(true), "opening it under all of My files shows it: {v}");
    }
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) && !get(&app, "/api/photos?all=1", Some("ann"), &[]).await.json.to_string().contains("late.jpg") {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let all = get(&app, "/api/photos?all=1", Some("ann"), &[]).await.json;
    assert!(all.to_string().contains("late.jpg"), "her own choice puts it in her All photos: {all}");
    // And it stays hers when the share ends.
    ok(send(&app, "POST", "/api/folders/sharing?path=ann%2FLate%20share", Some("ann"), &[], &json!({"people": {"bob": "remove"}}).to_string()).await);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(svc.covers("ann/Late share"), "her switch stays after the share ends");
}
