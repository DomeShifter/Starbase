//! Card 316 slice 3: `GET /api/photos/shared`, through the real router, two users (13h).
//! ada keeps everything under a folder named `ZZPRIVATEPARENT` (card 252 marker): bob gets her
//! view-shared folder and her single shared pictures, never her shared .csv, never her unshared
//! folder, and no byte of the answer names the marker or a path in ada's space. The server's
//! owner sees only what bob shared with him by name, with the share's role (265).

use super::http::{get, send};
use super::*;
use crate::sharing::{self, Item, Role};
use crate::{Shared, auth};
use serde_json::{Value, json};

const MARK: &str = "ZZPRIVATEPARENT";

fn app_of(s: Store, root: std::path::PathBuf) -> Shared {
    Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    })
}

fn names(j: &Value, list: &str) -> Vec<String> {
    let mut v: Vec<String> = j[list].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(str::to_string)).collect();
    v.sort();
    v
}

/// The whole answer, body and headers, holds neither the marker nor a path in ada's space.
fn no_leak(g: &super::http::Got, what: &str) {
    let mut all = String::from_utf8_lossy(&g.bytes).to_string();
    for (k, v) in &g.headers {
        all.push_str(&format!("\n{k}: {}", String::from_utf8_lossy(v.as_bytes())));
    }
    for mark in [MARK, "\"ada/", "ada%2F", "Unshared"] {
        assert!(!all.contains(mark), "{what} shows {mark}: {all}");
    }
}

#[tokio::test]
async fn shared_page_lists_only_what_was_named_for_me_without_the_owners_paths() {
    let root = tmp("shared-page-316");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada", "Ada"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let holiday = format!("ada/{MARK}/Holiday");
    for (p, b) in [
        (format!("{holiday}/a.jpg"), jpeg(&halves(60, 40))),
        (format!("{holiday}/b.jpg"), jpeg(&halves(40, 60))),
        (format!("ada/{MARK}/Single1.jpg"), jpeg(&halves(30, 30))),
        (format!("ada/{MARK}/Single2.jpg"), jpeg(&halves(32, 30))),
        (format!("ada/{MARK}/Single3.jpg"), jpeg(&halves(34, 30))),
        (format!("ada/{MARK}/Data.csv"), b"a,b\n".to_vec()),
        (format!("ada/{MARK}/Unshared/c.jpg"), jpeg(&halves(50, 50))),
        ("bob/BobShared/d.jpg".to_string(), jpeg(&halves(20, 20))),
        ("bob/BobOther/e.jpg".to_string(), jpeg(&halves(22, 20))),
    ] {
        std::fs::create_dir_all(s.full(&p).parent().unwrap()).unwrap();
        std::fs::write(s.full(&p), b).unwrap();
    }
    let files = s.synced_index().unwrap();
    let folders = s.synced_folders().unwrap();
    let fid = |p: &str| folders.iter().find(|(_, f)| *f == p).unwrap_or_else(|| panic!("no folder {p}")).0.clone();
    let id = |p: &str| files.iter().find(|(_, f)| *f == p).unwrap_or_else(|| panic!("no file {p}")).0.clone();
    let view = json!({"people": {"bob": "view"}});
    sharing::update(&s, Item::Folder(&fid(&holiday)), &holiday, &view, Role::Owner).unwrap();
    for f in ["Single1.jpg", "Single2.jpg", "Single3.jpg", "Data.csv"] {
        let p = format!("ada/{MARK}/{f}");
        sharing::update(&s, Item::File(&id(&p)), &p, &view, Role::Owner).unwrap();
    }
    // bob shares one folder view-only with the server's owner; BobOther stays his alone.
    sharing::update(&s, Item::Folder(&fid("bob/BobShared")), "bob/BobShared", &json!({"people": {"boss": "view"}}), Role::Owner).unwrap();
    let app = app_of(s, root);

    // bob: ada's folder (under a stand-in) and her three pictures; no csv, no unshared folder.
    let g = get(&app, "/api/photos/shared", Some("bob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    no_leak(&g, "bob's Shared with me");
    assert_eq!(names(&g.json, "folders"), ["Holiday"], "{}", g.json);
    assert_eq!(names(&g.json, "photos"), ["Single1.jpg", "Single2.jpg", "Single3.jpg"], "no csv: {}", g.json);
    let row = &g.json["folders"][0];
    assert_eq!(row["role"], json!("view"), "{row}");
    assert_eq!(row["owner_name"], json!("Ada"), "{row}");
    let shown = row["folder"].as_str().unwrap().to_string();
    assert!(!shown.is_empty() && !shown.starts_with("ada"), "stand-in, not ada's path: {shown}");
    for p in g.json["photos"].as_array().unwrap() {
        assert_eq!(p["role"], json!("view"), "{p}");
        assert_eq!(p["type"], json!("image/jpeg"), "{p}");
    }
    // No position of any kind (critic L2).
    for key in ["gps", "lat", "lon", "place", "camera"] {
        assert!(!g.json.to_string().contains(&format!("\"{key}\"")), "{key} in {}", g.json);
    }

    // Once Photos has read the shared folder (bob opening it, card 292), its count and cover come.
    let t = Instant::now();
    let mut last = json!(null);
    while t.elapsed() < Duration::from_secs(20) {
        let _ = get(&app, &format!("/api/photos?folder={}", urlencode(&shown)), Some("bob"), &[]).await;
        last = get(&app, "/api/photos/shared", Some("bob"), &[]).await.json;
        if last["folders"][0]["count"] == json!(2) && last["folders"][0]["cover"].is_object() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(last["folders"][0]["count"], json!(2), "{last}");
    assert!(last["folders"][0]["cover"]["v"].is_string(), "{last}");
    let g = get(&app, "/api/photos/shared", Some("bob"), &[]).await;
    no_leak(&g, "bob's page once read");

    // Paging the single pictures: 2, then the last one, then no cursor.
    let p1 = get(&app, "/api/photos/shared?limit=2", Some("bob"), &[]).await;
    assert_eq!(p1.json["photos"].as_array().unwrap().len(), 2, "{}", p1.json);
    let next = p1.json["next"].as_str().unwrap_or_else(|| panic!("a next cursor: {}", p1.json)).to_string();
    let p2 = get(&app, &format!("/api/photos/shared?limit=2&after={next}"), Some("bob"), &[]).await;
    assert_eq!(p2.json["photos"].as_array().unwrap().len(), 1, "{}", p2.json);
    assert_eq!(p2.json["next"], json!(null), "{}", p2.json);
    assert_eq!(p2.json["folders"], json!([]), "folders come on the first page only: {}", p2.json);
    let mut all = names(&p1.json, "photos");
    all.extend(names(&p2.json, "photos"));
    all.sort();
    assert_eq!(all, ["Single1.jpg", "Single2.jpg", "Single3.jpg"], "every picture once");
    assert_eq!(get(&app, "/api/photos/shared?after=x", Some("bob"), &[]).await.status, 400);
    assert_eq!(send(&app, "POST", "/api/photos/shared", Some("bob"), &[], "").await.status, 405);

    // The server's owner: only what bob named for him, with that share's role (265); not
    // BobOther, not ada's things (he reaches them as owner, but nobody shared them with him).
    let g = get(&app, "/api/photos/shared", Some("boss"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(names(&g.json, "folders"), ["BobShared"], "{}", g.json);
    assert_eq!(g.json["folders"][0]["role"], json!("view"), "{}", g.json);
    assert_eq!(g.json["photos"], json!([]), "{}", g.json);

    // ada, who shared: her own page is empty (sharing changes nothing for her).
    let g = get(&app, "/api/photos/shared", Some("ada"), &[]).await;
    assert_eq!((names(&g.json, "folders"), names(&g.json, "photos")), (vec![], vec![]), "{}", g.json);

    // A share that ends is gone at once: the folder and one picture.
    // `{"people": {}}` names nobody and so changes nothing (sharing::update only acts on the
    // people it is given); ending bob's share is `"bob": "remove"`, as the share dialog sends.
    let none = json!({"people": {"bob": "remove"}});
    sharing::update(&app.store, Item::Folder(&fid(&holiday)), &holiday, &none, Role::Owner).unwrap();
    let p = format!("ada/{MARK}/Single1.jpg");
    sharing::update(&app.store, Item::File(&id(&p)), &p, &none, Role::Owner).unwrap();
    crate::listcache::changed();
    let g = get(&app, "/api/photos/shared", Some("bob"), &[]).await;
    assert_eq!(names(&g.json, "folders"), Vec::<String>::new(), "{}", g.json);
    assert_eq!(names(&g.json, "photos"), ["Single2.jpg", "Single3.jpg"], "{}", g.json);
    no_leak(&g, "after the share ended");
}

/// An album shared with bob holds a picture from a folder its owner can no longer see: that
/// picture is not counted and never becomes the cover (card 316 S3 review). Shared albums judge
/// each picture by what the album's owner (or whoever added it) can see, so the folder is
/// zoe's, shared with carl, and carl's album is shared with bob. zoe's path sorts first, so
/// while the share lasts her picture is the cover.
#[tokio::test]
async fn shared_page_album_drops_a_picture_whose_folder_is_no_longer_shared() {
    let root = tmp("shared-page-316-album");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("zoe", "Zoe"), ("carl", "Carl"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let trip = format!("zoe/{MARK}/Trip");
    for (p, b) in [(format!("{trip}/x.jpg"), jpeg(&halves(60, 40))), ("carl/Mine/y.jpg".to_string(), jpeg(&halves(40, 60)))] {
        std::fs::create_dir_all(s.full(&p).parent().unwrap()).unwrap();
        std::fs::write(s.full(&p), b).unwrap();
    }
    let files = s.synced_index().unwrap();
    let folders = s.synced_folders().unwrap();
    let fid = folders.iter().find(|(_, f)| **f == trip).unwrap().0.clone();
    let id = |p: &str| files.iter().find(|(_, f)| *f == p).unwrap_or_else(|| panic!("no file {p}")).0.clone();
    let (x, y) = (id(&format!("{trip}/x.jpg")), id("carl/Mine/y.jpg"));
    sharing::update(&s, Item::Folder(&fid), &trip, &json!({"people": {"carl": "view"}}), Role::Owner).unwrap();
    let app = app_of(s, root);

    // carl puts zoe's picture and his own in an album and shares it with bob.
    let g = send(&app, "POST", "/api/photos/albums", Some("carl"), &[], &json!({"name": "Both", "files": [x, y]}).to_string()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let al = g.json["id"].as_str().unwrap().to_string();
    let m = json!({"members": [["bob", "viewer"]]}).to_string();
    assert_eq!(send(&app, "POST", &format!("/api/photos/albums/carl/{al}/members"), Some("carl"), &[], &m).await.status, 200);

    // Photos reads both pictures: each owner switches their folder on (as shared_albums_tests
    // does) and the reader finishes; then bob's page counts two, zoe's picture the cover.
    for (f, who) in [(trip.as_str(), "zoe"), ("carl/Mine", "carl")] {
        let u = format!("/api/photos/enable?folder={}", urlencode(f));
        assert_eq!(send(&app, "POST", &u, Some(who), &[], "").await.status, 200, "{f}");
    }
    let t = Instant::now();
    loop {
        let st = get(&app, "/api/photos/status", Some("boss"), &[]).await;
        if st.json["pictures"]["ready"].as_u64().unwrap_or(0) >= 2 && st.json["pictures"]["pending"].as_u64() == Some(0) {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", st.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let last = get(&app, "/api/photos/shared", Some("bob"), &[]).await.json;
    assert_eq!(names(&last, "albums"), ["Both"], "{last}");
    assert_eq!(last["albums"][0]["count"], json!(2), "{last}");
    assert_eq!(last["albums"][0]["cover"]["id"], json!(x), "zoe's picture sorts first: {last}");

    // zoe stops sharing the folder with carl: bob's album counts one and the cover is carl's.
    sharing::update(&app.store, Item::Folder(&fid), &trip, &json!({"people": {"carl": "remove"}}), Role::Owner).unwrap();
    crate::listcache::changed();
    let g = get(&app, "/api/photos/shared", Some("bob"), &[]).await;
    assert_eq!(names(&g.json, "albums"), ["Both"], "{}", g.json);
    assert_eq!(g.json["albums"][0]["count"], json!(1), "{}", g.json);
    assert_eq!(g.json["albums"][0]["cover"]["id"], json!(y), "{}", g.json);
    let text = String::from_utf8_lossy(&g.bytes);
    for mark in [MARK, x.as_str(), "zoe/", "zoe%2F"] {
        assert!(!text.contains(mark), "{mark} in {text}");
    }
}

fn urlencode(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}
