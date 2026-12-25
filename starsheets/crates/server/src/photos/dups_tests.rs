//! The Duplicates list through the router: two identical pictures and a different one.

use super::given_folder::{copies_in, give};
use super::http::{get, send};
use super::*;
use crate::{Shared, auth};
use serde_json::json;

#[tokio::test]
async fn identical_pictures_form_one_group() {
    let root = tmp("dups");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let same = jpeg(&halves(60, 40));
    for (p, b) in [("ann/Trip/a.jpg", same.clone()), ("ann/Trip/Copy/a2.jpg", same), ("ann/Trip/b.jpg", jpeg(&halves(40, 60)))] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(get(&app, "/api/photos/duplicates?folder=ann/Trip", None, &[]).await.status, 401);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Trip", Some("ann"), &[], "").await.status, 200);
    let t = Instant::now();
    loop {
        let g = get(&app, "/api/photos/duplicates?folder=ann/Trip", Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        let groups = g.json["groups"].as_array().unwrap();
        if !groups.is_empty() {
            assert_eq!(groups.len(), 1, "{}", g.json);
            assert_eq!(groups[0]["photos"].as_array().unwrap().len(), 2, "{}", g.json);
            assert_eq!(groups[0]["wasted"], groups[0]["photos"][0]["size"]);
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never grouped");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Someone with no access gets the whole-library answer of their own (card 218): nothing of Ann's.
    let g = get(&app, "/api/photos/duplicates?folder=ann/Trip", Some("bob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(g.json["total"], 0, "{}", g.json);
    assert!(!g.json.to_string().contains("ann/"), "{}", g.json);
}

pub(super) fn app_of(root: std::path::PathBuf, s: Store) -> Shared {
    Arc::new(crate::App::for_test(s).base(root).build())
}

/// Card 218: Duplicates looks at the whole library, whatever folder is open, and never shows
/// anyone else's copy, path or count, unless that folder was shared with me by name.
#[tokio::test]
async fn whole_library_and_only_mine() {
    use crate::sharing::{self, Item};
    let root = tmp("dups-whole");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob"), ("cat", "Cat")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let same = jpeg(&halves(60, 40));
    let files = ["ann/Trip/a.jpg", "ann/Home/a.jpg", "ann/Linked/a.jpg", "bob/Pics/x.jpg", "bob/Pics/More/y.jpg", "cat/Mine/z.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &same).unwrap();
    }
    let _ = s.synced_index().unwrap();
    let folder = |p: &str| s.synced_folders().unwrap().iter().find(|(_, f)| *f == p).unwrap().0.clone();
    let (home, linked) = (folder("ann/Home"), folder("ann/Linked"));
    sharing::update(&s, Item::Folder(&home), "ann/Home", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
    sharing::update(&s, Item::Folder(&linked), "ann/Linked", &json!({"link": "view"}), sharing::Role::Owner).unwrap();
    let app = app_of(root, s);
    for (u, f) in [("ann", "ann"), ("bob", "bob"), ("cat", "cat")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(u), &[], "").await.status, 200);
    }
    // Ann, with only Trip open, still finds the copies in Home and Linked (her own folders).
    let t = Instant::now();
    let ann = loop {
        let g = get(&app, "/api/photos/duplicates?folder=ann/Trip", Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        if g.json["groups"][0]["photos"].as_array().is_some_and(|p| p.len() == 3) {
            break g.json;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never grouped: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(ann["total"], 1, "{ann}");
    // Best copy first by the keep rule (card 302), so compare the folders sorted.
    let mut wheres: Vec<&str> = ann["groups"][0]["photos"].as_array().unwrap().iter().map(|p| p["where"].as_str().unwrap()).collect();
    wheres.sort();
    assert_eq!(wheres, ["ann/Home", "ann/Linked", "ann/Trip"], "{ann}");
    assert!(ann["groups"][0]["photos"].as_array().unwrap().iter().all(|p| p["can_bin"] == true), "{ann}");
    // No folder at all gives the same answer (older apps sent one; it is ignored now).
    assert_eq!(get(&app, "/api/photos/duplicates", Some("ann"), &[]).await.json["groups"], ann["groups"]);
    // Bob: his own two copies, plus Ann's Home if Photos lets him see that shared folder, shown
    // from the shared folder's own name and never binnable; never Trip (not shared) or Linked
    // (only a link), and nothing of Cat's.
    // Bob's own photos are indexed by his own job, which can still be running once Ann's group is
    // ready (a loaded box failed `total 0` here, card 233): wait for his group the same way.
    let t = Instant::now();
    let bob = loop {
        let g = get(&app, "/api/photos/duplicates", Some("bob"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        if g.json["total"] == 1 {
            break g.json;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "bob never grouped: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let text = bob.to_string();
    assert!(!text.contains("Trip") && !text.contains("Linked") && !text.contains("cat/") && !text.contains("ann/"), "{bob}");
    assert_eq!(bob["total"], 1, "{bob}");
    for p in bob["groups"][0]["photos"].as_array().unwrap() {
        let mine = p["where"].as_str().unwrap().starts_with("bob/");
        assert_eq!(p["can_bin"], mine, "{bob}");
        assert!(mine || p["where"] == "Home", "{bob}");
        assert!(mine || p.get("gps").is_none_or(|g| g.is_null()), "{bob}");
    }
    // Cat: one copy of her own, so no group, and no count of other people's copies.
    // Her picture is read by her own job, which can still be running here on a loaded box: until
    // it is, Lookalikes answers "not set up" without a `checking` count (lookalike_route.rs, the
    // `enabled: false` reply). Wait for her picture to be read, as for Bob above.
    let svc = service(&app.store).unwrap();
    let t = Instant::now();
    while svc.row("cat/Mine/z.jpg").is_none_or(|r| r.state != State::Ready) {
        assert!(t.elapsed() < Duration::from_secs(60), "cat's picture never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let cat = get(&app, "/api/photos/duplicates", Some("cat"), &[]).await.json;
    assert_eq!((cat["total"].clone(), cat["wasted"].clone()), (json!(0), json!(0)), "{cat}");
    // Cat's own index job may not have listed her folder yet: until it has, the route answers
    // `enabled: false` with no `checking` block (the flaky failure here). Wait for the real answer.
    let t = Instant::now();
    let looks = loop {
        let l = get(&app, "/api/photos/lookalikes?folder=cat/Mine", Some("cat"), &[]).await.json;
        if l["enabled"] == true {
            break l;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "cat never enabled: {l}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(looks["checking"]["total"].as_u64().unwrap() <= 1, "{looks}");
    // Paging: past the end is an empty page with the same total.
    let past = get(&app, "/api/photos/duplicates?offset=100", Some("ann"), &[]).await.json;
    assert_eq!((past["total"].clone(), past["groups"].as_array().unwrap().len()), (json!(1), 0), "{past}");
}

/// Card 261: someone who picked their own Photos folders (Settings > Folders) still sees a folder
/// shared with them by name: it opens with its pictures (and the sidebar count), and its copy
/// stays out of their Duplicates (card 345 S4, James 19 Dec). A folder not shared with them stays shut.
#[tokio::test]
async fn shared_folder_opens_when_my_photos_folders_are_picked() {
    use crate::mounts::{self, Kind, PhotosMode};
    use crate::sharing::{self, Item};
    let root = tmp("dups-shared-picked");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let bob = auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    let same = jpeg(&halves(60, 40));
    for p in ["ann/Dup/a.jpg", "ann/Private/a.jpg", "bob/Pics/b.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &same).unwrap();
    }
    let _ = s.synced_index().unwrap();
    let dup = s.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Dup").unwrap().0.clone();
    sharing::update(&s, Item::Folder(&dup), "ann/Dup", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
    // Bob's Photos covers only bob/Pics, so his Photos scope is set (James's case on the server).
    mounts::set_photos_mode(&s, &bob, PhotosMode::Only).unwrap();
    mounts::add_path(&s, &bob, Kind::PhotosOnly, "bob/Pics", "").unwrap();
    assert!(mounts::photo_scope(&s, &bob).is_some());
    let app = app_of(root, s);
    for (u, f) in [("ann", "ann/Dup"), ("ann", "ann/Private"), ("bob", "bob/Pics")] {
        let r = send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(u), &[], "").await;
        assert_eq!(r.status, 200, "{f}: {}", r.json);
    }
    // The shared folder opens for Bob (was 403 "You don't have access to that.") with its picture.
    let t = Instant::now();
    loop {
        let g = get(&app, "/api/photos?folder=ann/Dup&sub=1", Some("bob"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        if g.json.to_string().contains("a.jpg") {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "shared picture never listed: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Not shared with him: still refused.
    assert_eq!(get(&app, "/api/photos?folder=ann/Private", Some("bob"), &[]).await.status, 403);
    // Duplicates (card 345 S4, James 19 Dec): the folder shared with him by name is only in his
    // Shared with me, so its copy never joins his Duplicates.
    let dir = "ann/starbase-mounts/Disk";
    let _ = copies_in(&app, dir, &["ann/Dup/a.jpg"]).await;
    let d = get(&app, "/api/photos/duplicates", Some("bob"), &[]).await;
    assert_eq!(d.status, 200, "{}", d.json);
    assert_eq!(d.json["total"], json!(0), "a folder shared by name in Bob's Duplicates: {}", d.json);
    assert!(!d.json.to_string().contains("ann/"), "{}", d.json);
    // Positive control: the same picture in a server folder given to him is grouped with his.
    give(&app, dir, "bob", "view").await;
    let t = Instant::now();
    loop {
        let g = get(&app, "/api/photos/duplicates", Some("bob"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        if g.json["total"].as_u64().unwrap_or(0) >= 1 && g.json.to_string().contains("b.jpg") && g.json.to_string().contains("a.jpg") {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "the copies were never grouped: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
