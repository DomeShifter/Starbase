//! What each person sees in a shared album, picture by picture, and whether they learn where it was
//! taken. Through the real router.

use super::http::{Got, get, send};
use super::*;
use crate::sharing::{self, Item, Role};
use crate::{Shared, auth, mounts};

const DISK: &str = "ann/starbase-mounts/Disk";

fn picture(w: u32) -> Vec<u8> {
    with_exif(&jpeg(&halves(w, 20)), &exif_block(1, "2024:01:01 10:00:00", Some(((51, 30, 36), 'N', (0, 7, 12), 'W'))))
}

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    let g = send(app, "POST", uri, Some(who), &[], &body.to_string()).await;
    assert_eq!(g.status, 200, "{uri} by {who}: {}", g.json);
    g
}

struct World {
    app: Shared,
    ids: HashMap<String, String>,
}

/// boss owns the server. What there is:
/// - look: ann's folder, View for bob, cy and boss, Edit for deb
/// - work: ann's folder, Edit for bob
/// - link: ann's folder, View for bob and for anyone with its link
/// - one: ann's single file, View for bob (Photos never puts one of those in an album)
/// - disk: a server folder given to bob and cy as "Can view"
/// - own: bob's
async fn world(name: &str) -> World {
    let s = Store { root: tmp(&format!("album-view-{name}")), keep: 3, spaces: true };
    for u in ["boss", "ann", "bob", "cy", "deb", "dan"] {
        auth::add(&s, u, u, &format!("{u}password")).unwrap();
    }
    let disk = format!("{DISK}/disk.jpg");
    let paths = ["ann/Look/look.jpg", "ann/Work/work.jpg", "ann/Link/link.jpg", "ann/One/one.jpg", disk.as_str(), "bob/Own/own.jpg"];
    for (i, p) in paths.iter().enumerate() {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), picture(40 + 2 * i as u32)).unwrap();
    }
    let user = |n: &str| auth::users(&s).into_iter().find(|u| u.username == n).unwrap();
    let key = |n: &str| mounts::account_key(&s, &user(n)).unwrap();
    let given = json!({ (key("bob").as_str()): { "disk": DISK }, (key("cy").as_str()): { "disk": DISK } });
    std::fs::write(s.meta().join("mounts.json"), given.to_string()).unwrap();
    std::fs::write(s.meta().join("mount-access.json"), json!({ DISK: "view" }).to_string()).unwrap();
    mounts::fake_mount(&s, DISK);
    // Only bob chose it for his Photos: cy may open it in the Drive all the same.
    mounts::add_path(&s, &user("bob"), mounts::Kind::Photos, DISK, "").unwrap();
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        s.give_extra_ids(std::slice::from_ref(&disk)).unwrap();
    }
    s.synced_index().unwrap();
    let ids = s.index().iter().map(|(id, p)| (p.rsplit('/').next().unwrap().trim_end_matches(".jpg").to_string(), id.clone())).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let w = World { app, ids };
    w.share("ann/Look", &[("bob", Role::View), ("cy", Role::View), ("boss", Role::View), ("deb", Role::Edit)], Role::None);
    w.share("ann/Work", &[("bob", Role::Edit)], Role::None);
    w.share("ann/Link", &[("bob", Role::View)], Role::View);
    let one = [("bob".to_string(), Role::View)];
    sharing::set(&w.app.store, Item::File(&w.ids["one"]), &sharing::Share { people: one.to_vec(), ..Default::default() }).unwrap();
    for (who, f) in [("ann", "ann/Look"), ("ann", "ann/Work"), ("ann", "ann/Link"), ("ann", "ann/One"), ("bob", "bob/Own")] {
        post(&w.app, &format!("/api/photos/enable?folder={f}"), who, json!({})).await;
    }
    // The server folder is only to view: its pictures are read all the same.
    service(&w.app.store).unwrap().enable(DISK, "ann").unwrap();
    testkit::settle_async(&service(&w.app.store).unwrap()).await;
    w
}

impl World {
    fn share(&self, folder: &str, people: &[(&str, Role)], link: Role) {
        let id = self.app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == folder).unwrap().0;
        let people = people.iter().map(|(u, r)| (u.to_string(), *r)).collect();
        sharing::set(&self.app.store, Item::Folder(&id), &sharing::Share { people, link, ..Default::default() }).unwrap();
    }

    fn files(&self, names: &[&str]) -> Vec<&String> {
        names.iter().map(|n| &self.ids[*n]).collect()
    }

    /// `who`'s new album of `names`: its id.
    async fn album(&self, who: &str, names: &[&str]) -> String {
        let g = post(&self.app, "/api/photos/albums", who, json!({"name": "Trip", "files": self.files(names)})).await;
        assert_eq!(g.json["count"], json!(names.len()), "all of them went in: {}", g.json);
        g.json["id"].as_str().unwrap().to_string()
    }

    /// The album as `who` opens it: each picture, with a `*` when it says where it was taken.
    async fn seen(&self, who: &str, album: &str) -> String {
        let g = get(&self.app, &format!("/api/photos/albums/{album}"), Some(who), &[]).await;
        assert_eq!(g.status, 200, "{who}: {}", g.json);
        let mark = |p: &Value| if p["gps"].is_null() { "" } else { "*" };
        let mut out: Vec<String> = g.json["photos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| format!("{}{}", p["name"].as_str().unwrap().trim_end_matches(".jpg"), mark(p)))
            .collect();
        out.sort();
        out.join(" ")
    }
}

const ALL: [&str; 5] = ["look", "work", "link", "disk", "own"];

/// Bob may change work and own, so these show to everyone in his album, and say where they were taken
/// when the album does. Each other picture shows to whoever may open it anyway, and says where by what
/// that person may know.
#[tokio::test]
async fn each_person_sees_the_pictures_that_are_theirs_to_see() {
    let w = world("each").await;
    let id = w.album("bob", &ALL).await;
    let one = post(&w.app, &format!("/api/photos/albums/{id}/add"), "bob", json!({"files": w.files(&["one"])})).await;
    assert_eq!(one.json["added"], 0);
    let al = format!("bob/{id}");
    let people = json!({"ann": "viewer", "boss": "viewer", "cy": "viewer", "deb": "viewer", "dan": "viewer"});
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": people})).await;
    for (who, on, off) in [
        ("bob", "disk link look own* work*", "disk link look own* work*"),
        ("ann", "link* look* own* work*", "link* look* own work"),
        ("boss", "link* look own* work*", "link* look own work"),
        ("cy", "disk link look own* work*", "disk link look own work"),
        ("deb", "link look* own* work*", "link look* own work"),
        ("dan", "link own* work*", "link own work"),
    ] {
        post(&w.app, &format!("/api/photos/albums/{al}/settings"), "bob", json!({"show_places": true})).await;
        assert_eq!(w.seen(who, &al).await, on, "{who}, places on");
        post(&w.app, &format!("/api/photos/albums/{al}/settings"), "bob", json!({"show_places": false})).await;
        assert_eq!(w.seen(who, &al).await, off, "{who}, places off");
        if who == "bob" {
            continue;
        }
        // The card counts the same pictures, and so do the thumbnails, the details and the stars.
        let names: Vec<String> = on.split(' ').map(|n| n.trim_end_matches('*').to_string()).collect();
        let cards = get(&w.app, "/api/photos/albums", Some(who), &[]).await;
        assert_eq!(cards.json["shared"][0]["count"], json!(names.len()), "{who}: {}", cards.json);
        let star = post(&w.app, &format!("/api/photos/albums/{al}/star"), who, json!({"files": w.files(&ALL)})).await;
        assert_eq!(star.json["ids"].as_array().unwrap().len(), names.len(), "{who}: {}", star.json);
        for n in ALL.iter().filter(|n| !names.iter().any(|x| x == *n)) {
            for what in ["thumb/ID/256", "info/ID", "faces/ID"] {
                let g = get(&w.app, &format!("/api/photos/{}?album={al}", what.replace("ID", &w.ids[*n])), Some(who), &[]).await;
                assert_eq!(g.status, 404, "{who} {what} {n}: {}", g.json);
            }
        }
        // Each picture that shows has its preview, also one from a folder they didn't choose for their Photos.
        for n in &names {
            let g = get(&w.app, &format!("/api/photos/thumb/{}/256?album={al}", w.ids[n.as_str()]), Some(who), &[]).await;
            assert!([200, 202].contains(&g.status), "{who} {n}: {}", g.status);
        }
    }
}

/// An album follows what its owner, and whoever added a picture, may do now.
#[tokio::test]
async fn an_album_follows_the_rights_of_now() {
    let w = world("now").await;
    let al = format!("bob/{}", w.album("bob", &["look", "own"]).await);
    let people = json!({"cy": "viewer", "dan": "viewer", "deb": "editor"});
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": people})).await;
    assert_eq!((w.seen("cy", &al).await, w.seen("dan", &al).await), ("look own*".into(), "own*".into()));
    let look = |bob: Role, deb: Role| w.share("ann/Look", &[("bob", bob), ("cy", Role::View), ("deb", deb)], Role::None);
    look(Role::Edit, Role::Edit);
    assert_eq!((w.seen("cy", &al).await, w.seen("dan", &al).await), ("look* own*".into(), "look* own*".into()), "bob may change it now");
    // Nobody in charge of the album sees it any more: it drops out for everyone, as before.
    look(Role::None, Role::Edit);
    assert_eq!((w.seen("cy", &al).await, w.seen("dan", &al).await), ("own*".into(), "own*".into()));
    // Deb, who may change it, adds it herself: it shows through her.
    look(Role::View, Role::Edit);
    post(&w.app, &format!("/api/photos/albums/{al}/remove"), "bob", json!({"files": w.files(&["look"])})).await;
    assert_eq!(post(&w.app, &format!("/api/photos/albums/{al}/add"), "deb", json!({"files": w.files(&["look"])})).await.json["added"], 1);
    assert_eq!((w.seen("bob", &al).await, w.seen("dan", &al).await), ("look own*".into(), "look* own*".into()));
    look(Role::View, Role::View);
    assert_eq!((w.seen("cy", &al).await, w.seen("dan", &al).await), ("look own*".into(), "own*".into()));
}

const ONE: &str = "1 picture you added is shared with you as view only. In this album it shows only to people who can already open it.";
const TWO: &str = "2 pictures you added are shared with you as view only. In this album they show only to people who can already open them.";

/// Whoever shares an album is told how many of its pictures not everyone will see.
#[tokio::test]
async fn sharing_an_album_says_what_not_everyone_will_see() {
    let w = world("told").await;
    let id = w.album("bob", &["work", "own"]).await;
    let members = format!("/api/photos/albums/bob/{id}/members");
    let g = post(&w.app, &members, "bob", json!({"people": {"dan": "viewer"}})).await;
    assert!(g.json["note"].is_null(), "everything shows: {}", g.json);
    let add = format!("/api/photos/albums/{id}/add");
    let g = post(&w.app, &add, "bob", json!({"files": w.files(&["look"])})).await;
    assert_eq!((g.json["added"].clone(), g.json["note"].clone()), (json!(1), json!(ONE)));
    let g = post(&w.app, &add, "bob", json!({"files": w.files(&["link"])})).await;
    assert_eq!(g.json["note"], json!(ONE), "about what was added now: {}", g.json);
    let g = post(&w.app, &members, "bob", json!({"people": {"cy": "viewer"}})).await;
    assert_eq!(g.json["note"], json!(TWO), "{}", g.json);
    // Another role, or one person fewer: nobody new, nothing to say again.
    for change in [json!({"cy": "editor"}), json!({"cy": "remove"})] {
        let g = post(&w.app, &members, "bob", json!({"people": change})).await;
        assert!(g.json["note"].is_null(), "{}", g.json);
    }
    // Shared with nobody (any more), or a picture everyone sees: nothing to say.
    let g = post(&w.app, &members, "bob", json!({"people": {"cy": "remove", "dan": "remove"}})).await;
    assert!(g.json["note"].is_null(), "{}", g.json);
    let alone = w.album("bob", &["own"]).await;
    let g = post(&w.app, &format!("/api/photos/albums/{alone}/add"), "bob", json!({"files": w.files(&["look"])})).await;
    assert!(g.json["added"] == 1 && g.json["note"].is_null(), "{}", g.json);
}

/// The album's page tells each person about the pictures they put in themselves, and nobody about others'.
#[tokio::test]
async fn an_albums_page_tells_about_my_own_pictures_only() {
    let w = world("page").await;
    let id = w.album("bob", &["look", "link", "own"]).await;
    let al = format!("bob/{id}");
    async fn note(w: &World, who: &str, album: &str) -> Value {
        let g = get(&w.app, &format!("/api/photos/albums/{album}"), Some(who), &[]).await;
        assert_eq!(g.status, 200, "{who}: {}", g.json);
        g.json["note"].clone()
    }
    let members = format!("/api/photos/albums/{al}/members");
    assert!(note(&w, "bob", &id).await.is_null(), "shared with nobody");
    post(&w.app, &members, "bob", json!({"people": {"cy": "viewer", "dan": "manager", "deb": "editor"}})).await;
    for album in [&id, &al] {
        assert_eq!(note(&w, "bob", album).await, json!(TWO), "{album}");
    }
    for who in ["cy", "dan", "deb"] {
        assert!(note(&w, who, &al).await.is_null(), "{who}");
    }
    // A Manager who shares it on hears nothing about bob's pictures either.
    let g = post(&w.app, &members, "dan", json!({"people": {"ann": "viewer"}})).await;
    assert!(g.json["note"].is_null(), "{}", g.json);
    // Deb may change this one: it goes on through her, and it still counts as there already.
    let add = format!("/api/photos/albums/{al}/add");
    let g = post(&w.app, &add, "deb", json!({"files": w.files(&["look", "link"])})).await;
    let now = "1 picture that was already in this album now shows to everyone in it.";
    assert_eq!((&g.json["added"], &g.json["ids"], &g.json["note"]), (&json!(0), &json!([]), &json!(now)));
    assert_eq!(w.seen("dan", &al).await, "link look* own*");
    assert!(post(&w.app, &add, "deb", json!({"files": w.files(&["look"])})).await.json["note"].is_null(), "once");
    assert!(note(&w, "deb", &al).await.is_null(), "everyone sees it");
    // Now she may only view it.
    let look = |bob: Role, deb: Role| w.share("ann/Look", &[("bob", bob), ("deb", deb)], Role::None);
    look(Role::View, Role::View);
    assert_eq!((note(&w, "deb", &al).await, note(&w, "bob", &id).await, note(&w, "bob", &al).await), (json!(ONE), json!(ONE), json!(ONE)));
    // The owner still sees it, she no longer does: nothing about it.
    look(Role::View, Role::None);
    assert!(note(&w, "deb", &al).await.is_null());
    let g = post(&w.app, &members, "deb", json!({"people": {"boss": "viewer"}})).await;
    assert!(g.json["note"].is_null(), "{}", g.json);
}

/// Photos set to "only these folders" chooses what a person's own Photos show, not what they may open.
#[tokio::test]
async fn an_album_shows_what_i_may_open_also_outside_my_photos_folders() {
    let w = world("narrow").await;
    let al = format!("bob/{}", w.album("bob", &["look", "own"]).await);
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": {"cy": "viewer", "dan": "viewer"}})).await;
    let user = |n: &str| auth::users(&w.app.store).into_iter().find(|u| u.username == n).unwrap();
    for who in ["cy", "dan"] {
        mounts::set_photos_mode(&w.app.store, &user(who), mounts::PhotosMode::Only).unwrap();
    }
    assert_eq!((w.seen("cy", &al).await, w.seen("dan", &al).await), ("look own*".into(), "own*".into()));
    for (who, ok) in [("cy", true), ("dan", false)] {
        let g = get(&w.app, &format!("/api/photos/thumb/{}/256?album={al}", w.ids["look"]), Some(who), &[]).await;
        assert_eq!([200, 202].contains(&g.status), ok, "{who}: {}", g.status);
    }
}

/// Whoever opens an album by its link sees what a member sees: the pictures passed on, and their own to open.
#[tokio::test]
async fn an_album_opened_by_its_link_shows_the_same_as_to_a_member() {
    let w = world("link").await;
    let al = format!("bob/{}", w.album("bob", &ALL).await);
    let settings = format!("/api/photos/albums/{al}/settings");
    let g = post(&w.app, &settings, "bob", json!({"link": true})).await;
    assert!(g.json["note"].as_str().is_some_and(|n| n.starts_with("3 pictures you added")), "{}", g.json);
    assert!(post(&w.app, &settings, "bob", json!({"link": true})).await.json["note"].is_null(), "it was on already");
    for (who, want) in [("dan", "link own* work*"), ("cy", "disk link look own* work*"), ("deb", "link look* own* work*")] {
        assert_eq!(w.seen(who, &al).await, want, "{who}");
        let g = get(&w.app, &format!("/api/photos/albums/{al}"), Some(who), &[]).await;
        assert!(g.json["note"].is_null() && g.json["role"] == "viewer", "{who}: {}", g.json);
    }
    let g = get(&w.app, &format!("/api/photos/thumb/{}/256?album={al}", w.ids["look"]), Some("dan"), &[]).await;
    assert_eq!(g.status, 404);
}
