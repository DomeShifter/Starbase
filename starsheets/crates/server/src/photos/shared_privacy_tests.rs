//! Card 341 (test gap from the #1005 review): what a viewer and a stranger can and cannot see on
//! the Shared page and in "seen in" ([`super::albums::seen_in`]). Three checks guard it and each
//! one has a test that fails alone when it is removed (mutation-proved, see the PR):
//! - `photo_allowed` in `seen_in`: a picture shared only by link, outside bob's chosen Photos
//!   folders, is not his;
//! - `file_role < View` in `seen_in`: with Photos on its default scope every unshared picture of
//!   someone else passes `photo_allowed`, and only the role keeps it out;
//! - `named(s)` in `Access::shared_roots`: only shares that name me are tops of Shared with me.
//!
//! No timing assertions; the route test waits with `testkit::settle_async`.

use crate::photos::albums::seen_in;
use super::http::{get, send};
use super::*;
use crate::sharing::{self, Access, Item, Role};
use crate::{Shared, auth};
use serde_json::{Value, json};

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

struct World {
    app: Shared,
    ids: HashMap<String, String>,
}

impl World {
    fn id(&self, p: &str) -> String {
        self.ids.get(p).unwrap_or_else(|| panic!("no file {p}")).clone()
    }
    fn user(&self, name: &str) -> auth::User {
        auth::users(&self.app.store).into_iter().find(|u| u.username == name).unwrap_or_else(|| panic!("no user {name}"))
    }
    fn access(&self, who: &str) -> Access {
        Access::new(&self.app.store, true, Some(&self.user(who)))
    }
    fn seen(&self, who: &str, p: &str) -> bool {
        let acc = self.access(who);
        seen_in(&self.app, &acc, &self.id(p), &mut HashMap::new()).is_some()
    }
}

/// ada owns five folders and two single pictures; bob, carol and dave have accounts.
/// Named/ and Named.jpg go to bob by name, ForCarol/ and ForCarol.jpg to carol by name, LinkOnly/
/// and LinkOnly.jpg have "anyone signed in with the link: view" and name nobody, Unshared/ is
/// nobody's.
fn world(what: &str) -> World {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada", "Ada"), ("bob", "Bob"), ("carol", "Carol"), ("dave", "Dave")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (i, p) in [
        "ada/Named/a.jpg",
        "ada/ForCarol/b.jpg",
        "ada/LinkOnly/c.jpg",
        "ada/Unshared/d.jpg",
        "ada/Named.jpg",
        "ada/ForCarol.jpg",
        "ada/LinkOnly.jpg",
    ]
    .iter()
    .enumerate()
    {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(30 + i as u32 * 4, 40))).unwrap();
    }
    let files = s.synced_index().unwrap();
    let folders = s.synced_folders().unwrap();
    let fid = |p: &str| folders.iter().find(|(_, f)| *f == p).unwrap_or_else(|| panic!("no folder {p}")).0.clone();
    let id = |p: &str| files.iter().find(|(_, f)| *f == p).unwrap_or_else(|| panic!("no file {p}")).0.clone();
    let by = |who: &str| json!({"people": {who: "view"}});
    let link = json!({"link": "view"});
    for (p, body) in [("ada/Named", by("bob")), ("ada/ForCarol", by("carol")), ("ada/LinkOnly", link.clone())] {
        sharing::update(&s, Item::Folder(&fid(p)), p, &body, Role::Owner).unwrap();
    }
    for (p, body) in [("ada/Named.jpg", by("bob")), ("ada/ForCarol.jpg", by("carol")), ("ada/LinkOnly.jpg", link)] {
        sharing::update(&s, Item::File(&id(p)), p, &body, Role::Owner).unwrap();
    }
    let ids = files.iter().map(|(i, p)| (p.clone(), i.clone())).collect();
    World { app: app_of(s, root), ids }
}

/// Mutation: remove `acc.photo_allowed(..)` from `seen_in`. bob picks "only these folders" (none
/// of ada's), then ada's link-only picture is outside his Photos and not named for him: it must
/// not be "seen". The control (named for him) still is.
#[tokio::test]
async fn seen_in_keeps_a_link_only_picture_out_of_photos_that_do_not_cover_it() {
    let w = world("shared-privacy-allowed");
    crate::mounts::set_photos_mode(&w.app.store, &w.user("bob"), crate::mounts::PhotosMode::Only).unwrap();
    assert!(w.seen("bob", "ada/Named/a.jpg"), "control: shared with bob by name");
    assert!(!w.seen("bob", "ada/LinkOnly/c.jpg"), "photo_allowed: a link-only folder is not in bob's Photos");
    assert!(!w.seen("bob", "ada/Unshared/d.jpg"), "unshared picture");
    assert!(!w.seen("bob", "ada/ForCarol/b.jpg"), "named for carol only");
}

/// Mutation: remove `acc.file_role(id) < Role::View` from `seen_in`. On the default Photos scope
/// every non-private path passes `photo_allowed`, so a stranger (and bob, for what is not his)
/// is kept out by the role alone.
#[tokio::test]
async fn seen_in_needs_a_role_when_photos_covers_everything() {
    let w = world("shared-privacy-role");
    assert!(w.seen("bob", "ada/Named/a.jpg"), "control: bob's folder");
    for p in ["ada/Unshared/d.jpg", "ada/ForCarol/b.jpg"] {
        assert!(!w.seen("bob", p), "role: bob must not see {p}");
    }
    assert!(w.seen("carol", "ada/ForCarol/b.jpg"), "control: carol's folder");
    assert!(!w.seen("carol", "ada/Named/a.jpg"), "role: carol must not see bob's folder");
    for p in ["ada/Named/a.jpg", "ada/ForCarol/b.jpg", "ada/Unshared/d.jpg"] {
        assert!(!w.seen("dave", p), "role: the stranger must not see {p}");
    }
    assert!(w.seen("ada", "ada/Unshared/d.jpg"), "control: the owner sees her own");
}

/// Mutation: remove `named(s)` from `shared_roots` (folders and files). Shares that name someone
/// else, or only a link, are never tops of "Shared with me".
#[tokio::test]
async fn shared_roots_lists_only_what_names_me() {
    let w = world("shared-privacy-roots");
    let named = w.id("ada/Named.jpg");
    assert_eq!(w.access("bob").shared_roots(), (vec!["ada/Named".to_string()], vec![named]), "bob: his folder and his picture only");
    let cf = w.id("ada/ForCarol.jpg");
    assert_eq!(w.access("carol").shared_roots(), (vec!["ada/ForCarol".to_string()], vec![cf]), "carol: hers only");
    assert_eq!(w.access("dave").shared_roots(), (vec![], vec![]), "the stranger: nothing, not even the link-only ones");
    assert_eq!(w.access("ada").shared_roots(), (vec![], vec![]), "the owner: her own are not 'shared with me'");
}

/// Whole route, as a viewer and as a stranger: bob's Shared page lists only what names him, the
/// cover is a picture of his folder, and dave's page is empty. Photos is read first (settle).
#[tokio::test]
async fn shared_page_shows_a_viewer_only_what_names_him_and_a_stranger_nothing() {
    let w = world("shared-privacy-page");
    let app = &w.app;
    for f in ["ada/Named", "ada/ForCarol", "ada/LinkOnly", "ada/Unshared"] {
        let u = format!("/api/photos/enable?folder={f}");
        assert_eq!(send(app, "POST", &u, Some("ada"), &[], "").await.status, 200, "{f}");
    }
    let svc = service(&app.store).expect("photos service");
    crate::photos::testkit::settle_async(&svc).await;
    let names = |j: &Value, k: &str| -> Vec<String> {
        let mut v: Vec<String> = j[k].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(str::to_string)).collect();
        v.sort();
        v
    };
    let g = get(app, "/api/photos/shared", Some("bob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(names(&g.json, "folders"), ["Named"], "{}", g.json);
    assert_eq!(names(&g.json, "photos"), ["Named.jpg"], "{}", g.json);
    assert_eq!(g.json["folders"][0]["cover"]["id"], json!(w.id("ada/Named/a.jpg")), "cover is a picture of his folder: {}", g.json);
    let all = String::from_utf8_lossy(&g.bytes).to_string();
    for not in ["ForCarol", "LinkOnly", "Unshared", "ada/"] {
        assert!(!all.contains(not), "bob's page shows {not}: {all}");
    }
    let g = get(app, "/api/photos/shared", Some("carol"), &[]).await;
    assert_eq!((names(&g.json, "folders"), names(&g.json, "photos")), (vec!["ForCarol".to_string()], vec!["ForCarol.jpg".to_string()]), "{}", g.json);
    let g = get(app, "/api/photos/shared", Some("dave"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!((names(&g.json, "folders"), names(&g.json, "photos"), names(&g.json, "albums")), (vec![], vec![], vec![]), "{}", g.json);
}
