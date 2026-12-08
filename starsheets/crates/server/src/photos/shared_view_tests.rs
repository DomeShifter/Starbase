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
    let g = get(&app, "/api/photos?all=1", Some(who), &[]).await;
    assert!(g.json.to_string().contains("PXL_2-edited.jpg"), "{who}: library: {}", g.json);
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
    // Seconds, not the ~60 s rescan: counts (the side menu) and the library both list it.
    let t = Instant::now();
    let (mut c, mut all) = (json!(null), json!(null));
    while t.elapsed() < Duration::from_secs(8) {
        c = get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json;
        all = get(&app, "/api/photos?all=1", Some("bob"), &[]).await.json;
        if c["total"].as_u64() == Some(2) && shows(&all, "late.jpg") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(c["total"].as_u64(), Some(2), "bob's side-menu counts list the shared picture: {c}");
    assert!(shows(&all, "late.jpg"), "bob's library lists the shared picture: {all}");
    // Un-sharing takes it away from Bob at once (no waiting).
    share(json!({"bob": "remove"})).await;
    let c = get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json;
    assert_eq!(c["total"].as_u64(), Some(1), "un-shared: bob's counts drop it at once: {c}");
    let all = get(&app, "/api/photos?all=1", Some("bob"), &[]).await.json;
    assert!(!shows(&all, "late.jpg") && shows(&all, "own.jpg"), "un-shared: gone from bob's library at once: {all}");
}
