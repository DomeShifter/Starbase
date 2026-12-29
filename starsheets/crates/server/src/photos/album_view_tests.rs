//! What each person sees in a shared album, picture by picture, and whether they learn where it was
//! taken. Through the real router.

use super::http::{Got, get, send};
use super::*;
use crate::sharing::{self, Item, Role};
use crate::{Shared, auth, mounts};

#[path = "album_handover_tests.rs"]
mod album_handover_tests;
#[path = "album_owner_tests.rs"]
mod album_owner_tests;
#[path = "info_words_tests.rs"]
mod info_words_tests;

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
    for u in ["boss", "ann", "bob", "cy", "deb", "dan", "eve"] {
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
    // The album shows places, so its owner is told this one too, as its members are.
    assert_eq!((w.seen("bob", &al).await, w.seen("dan", &al).await), ("look* own*".into(), "look* own*".into()));
    look(Role::View, Role::View);
    assert_eq!((w.seen("cy", &al).await, w.seen("dan", &al).await), ("look own*".into(), "own*".into()));
}

const ONE: &str = "In this album, 1 picture you added shows only to people who can already open it: it isn't shared with you as \"Can edit\".";
/// The same in the owner's own album, which also holds what people put in whose accounts are gone.
const ONE_HERE: &str = "In this album, 1 picture shows only to people who can already open it: it isn't shared with you as \"Can edit\".";
const TWO_HERE: &str = "In this album, 2 pictures show only to people who can already open them: they aren't shared with you as \"Can edit\".";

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
    assert_eq!(g.json["note"], json!(TWO_HERE), "{}", g.json);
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
        assert_eq!(note(&w, "bob", album).await, json!(TWO_HERE), "{album}");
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
    assert_eq!((note(&w, "deb", &al).await, note(&w, "bob", &id).await, note(&w, "bob", &al).await), (json!(ONE), json!(ONE_HERE), json!(ONE_HERE)));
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
    assert!(g.json["note"].as_str().is_some_and(|n| n.starts_with("In this album, 3 pictures show only")), "{}", g.json);
    assert!(post(&w.app, &settings, "bob", json!({"link": true})).await.json["note"].is_null(), "it was on already");
    for (who, want) in [("dan", "link own* work*"), ("cy", "disk link look own* work*"), ("deb", "link look* own* work*")] {
        assert_eq!(w.seen(who, &al).await, want, "{who}");
        let g = get(&w.app, &format!("/api/photos/albums/{al}"), Some(who), &[]).await;
        assert!(g.json["note"].is_null() && g.json["role"] == "viewer", "{who}: {}", g.json);
    }
    let g = get(&w.app, &format!("/api/photos/thumb/{}/256?album={al}", w.ids["look"]), Some("dan"), &[]).await;
    assert_eq!(g.status, 404);
}

impl World {
    /// Asserts that `who` sees `picture` in album `al` as `want` ("" = not at all): on the page, on the
    /// card with its count and cover, as a thumbnail and in the details. `named`: a member, so with a card.
    async fn shows(&self, who: &str, al: &str, picture: &str, want: &str, named: bool, when: &str) {
        assert_eq!(self.seen(who, al).await, want, "{who}, {when}");
        for what in ["thumb/ID/256", "info/ID"] {
            let g = get(&self.app, &format!("/api/photos/{}?album={al}", what.replace("ID", &self.ids[picture])), Some(who), &[]).await;
            assert_eq!([200, 202].contains(&g.status), !want.is_empty(), "{who} {what}, {when}: {}", g.status);
        }
        if named {
            let cards = get(&self.app, "/api/photos/albums", Some(who), &[]).await;
            let card = &cards.json["shared"][0];
            assert_eq!((&card["count"], card["cover"].is_null()), (&json!(usize::from(!want.is_empty())), want.is_empty()), "{who}, {when}: {card}");
        }
    }

    async fn note(&self, who: &str, album: &str) -> Value {
        get(&self.app, &format!("/api/photos/albums/{album}"), Some(who), &[]).await.json["note"].clone()
    }

    /// Look shared with the server's owner as `boss`, and by link as `link`.
    fn look_for_boss(&self, boss: Role, link: Role) {
        let people: &[(&str, Role)] = if boss == Role::None { &[("cy", Role::View)] } else { &[("cy", Role::View), ("boss", boss)] };
        self.share("ann/Look", people, link);
    }
}

/// How Look is shared with the server's owner, one after the other, and whether an album of theirs shows it
/// to everyone in it then.
const STAGES: [(&str, Role, Role, bool); 5] = [
    ("not shared yet", Role::None, Role::None, false),
    ("Can view", Role::View, Role::None, false),
    ("Can edit", Role::Edit, Role::None, true),
    ("no longer shared", Role::None, Role::None, false),
    ("its link can edit", Role::None, Role::Edit, true),
];

/// The server's owner in an album is a person like the others: a picture in somebody's own files goes on to
/// everyone only while it is shared with them to change.
#[tokio::test]
async fn the_server_owners_album_follows_what_is_shared_with_them() {
    let w = world("owners").await;
    w.look_for_boss(Role::None, Role::None);
    let id = w.album("boss", &["look"]).await;
    let al = format!("boss/{id}");
    let g =
        post(&w.app, &format!("/api/photos/albums/{al}/members"), "boss", json!({"people": {"dan": "viewer", "cy": "viewer"}, "link": true})).await;
    assert_eq!(g.json["note"], json!(ONE_HERE), "{}", g.json);
    for (when, named, link, all) in STAGES {
        w.look_for_boss(named, link);
        let want = if all { "look*" } else { "" };
        w.shows("dan", &al, "look", want, true, when).await;
        w.shows("eve", &al, "look", want, false, when).await;
        assert!(w.seen("cy", &al).await.starts_with("look"), "cy has it in their own account, {when}");
        assert!(w.seen("boss", &al).await.starts_with("look"), "{when}");
        for page in [&id, &al] {
            assert_eq!(w.note("boss", page).await, if all { Value::Null } else { json!(ONE_HERE) }, "{when}");
        }
    }
}

/// The same for a picture the server's owner put in somebody else's album.
#[tokio::test]
async fn what_the_server_owner_adds_follows_what_is_shared_with_them() {
    let w = world("adds").await;
    w.look_for_boss(Role::None, Role::None);
    let al = format!("bob/{}", w.album("bob", &[]).await);
    let members = format!("/api/photos/albums/{al}/members");
    post(&w.app, &members, "bob", json!({"people": {"boss": "editor", "dan": "viewer"}, "link": true})).await;
    let add = format!("/api/photos/albums/{al}/add");
    let g = post(&w.app, &add, "boss", json!({"files": w.files(&["look"])})).await;
    assert_eq!((&g.json["added"], &g.json["note"], &g.json["count"]), (&json!(1), &json!(ONE), &json!(1)), "{}", g.json);
    for (when, named, link, all) in STAGES {
        w.look_for_boss(named, link);
        let want = if all { "look*" } else { "" };
        w.shows("dan", &al, "look", want, true, when).await;
        w.shows("eve", &al, "look", want, false, when).await;
        assert!(w.seen("boss", &al).await.starts_with("look"), "{when}");
        assert_eq!(w.note("boss", &al).await, if all { Value::Null } else { json!(ONE) }, "{when}");
    }
    // One that is there already goes on through them only when it is theirs to pass on.
    let al = format!("cy/{}", w.album("cy", &["look"]).await);
    w.look_for_boss(Role::None, Role::None);
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "cy", json!({"people": {"boss": "editor", "eve": "viewer"}})).await;
    let g = post(&w.app, &format!("/api/photos/albums/{al}/add"), "boss", json!({"files": w.files(&["look"])})).await;
    assert!(g.json["added"] == 0 && g.json["note"].is_null(), "{}", g.json);
    assert_eq!(w.seen("eve", &al).await, "");
}

/// Folders in nobody's own files, and those of an account that is gone, are the server owner's to pass on.
#[tokio::test]
async fn folders_of_no_account_go_on_through_the_server_owner() {
    let w = world("nobodys").await;
    let s = &w.app.store;
    auth::add(s, "gil", "gil", "gilpassword").unwrap();
    for (i, p) in ["gil/Old/old.jpg", "Family/fam.jpg"].iter().enumerate() {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), picture(60 + 2 * i as u32)).unwrap();
    }
    s.synced_index().unwrap();
    let album = |files: Vec<String>| json!({"name": "Trip", "files": files});
    let id_of = |p: &str| s.index().iter().find(|(_, x)| x.as_str() == p).unwrap().0.clone();
    let files = vec![id_of("gil/Old/old.jpg"), id_of("Family/fam.jpg")];
    for f in ["gil/Old", "Family"] {
        post(&w.app, &format!("/api/photos/enable?folder={f}"), "boss", json!({})).await;
    }
    testkit::settle_async(&service(s).unwrap()).await;
    let g = post(&w.app, "/api/photos/albums", "boss", album(files)).await;
    assert_eq!(g.json["count"], 2, "{}", g.json);
    let al = format!("boss/{}", g.json["id"].as_str().unwrap());
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "boss", json!({"people": {"dan": "viewer"}})).await;
    assert_eq!(w.seen("dan", &al).await, "fam*", "gil is still here");
    auth::remove(s, "gil").unwrap();
    assert_eq!(w.seen("dan", &al).await, "fam* old*");
}

/// Taken out of an album and put back by Undo, a picture shows to the same people as before, whoever did it.
#[tokio::test]
async fn undo_of_a_removal_shows_the_picture_to_the_same_people() {
    let w = world("undo").await;
    let people = json!({"people": {"cy": "editor", "deb": "editor", "dan": "viewer"}});
    // Bob may only view it, deb may change it: she takes it out and undoes that.
    let id = w.album("bob", &["look"]).await;
    let al = format!("bob/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", people.clone()).await;
    for who in ["deb", "cy"] {
        let g = post(&w.app, &format!("/api/photos/albums/{al}/remove"), who, json!({"files": w.files(&["look"])})).await;
        assert_eq!((&g.json["ids"], &g.json["count"]), (&json!(w.files(&["look"])), &json!(0)), "{}", g.json);
        assert_eq!(w.seen("cy", &al).await, "");
        // A name in the request is nobody's word for it.
        let undo = json!({"files": w.files(&["look"]), "undo": true, "added": {(w.ids["look"].as_str()): "deb"}, "by": "deb"});
        let g = post(&w.app, &format!("/api/photos/albums/{al}/add"), who, undo).await;
        assert_eq!((&g.json["ids"], &g.json["count"]), (&json!(w.files(&["look"])), &json!(1)), "{who}: {}", g.json);
        assert_eq!((w.seen("cy", &al).await, w.seen("dan", &al).await), ("look".into(), "".into()), "undone by {who}");
        assert_eq!((w.note("bob", &id).await, w.note(who, &al).await), (json!(ONE_HERE), Value::Null), "still bob's");
    }
    // Deb put it in: bob takes it out and undoes that, by both ways to his own album.
    let id = w.album("bob", &["own"]).await;
    let al = format!("bob/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", people).await;
    post(&w.app, &format!("/api/photos/albums/{al}/add"), "deb", json!({"files": w.files(&["look"])})).await;
    for url in [&id, &al] {
        post(&w.app, &format!("/api/photos/albums/{url}/remove"), "bob", json!({"files": w.files(&["look", "own"])})).await;
        assert_eq!(w.seen("dan", &al).await, "");
        let g = post(&w.app, &format!("/api/photos/albums/{url}/add"), "bob", json!({"files": w.files(&["look", "own"]), "undo": true})).await;
        assert_eq!((g.json["added"].clone(), g.json["count"].clone(), w.seen("dan", &al).await), (json!(2), json!(2), "look* own*".into()), "{url}");
        assert!(w.note("bob", &id).await.is_null(), "still hers");
    }
}

/// Undo puts back only what the server wrote down when that person took it out, and only for somebody who may
/// still change the album.
#[tokio::test]
async fn undo_of_a_removal_is_for_whoever_did_it_and_may_still_change_the_album() {
    let w = world("undo-who").await;
    let id = w.album("bob", &["look", "own"]).await;
    let al = format!("bob/{id}");
    let url = |act: &str| format!("/api/photos/albums/{al}/{act}");
    let look = json!({"files": w.files(&["look"])});
    let undo = json!({"files": w.files(&["look"]), "undo": true});
    let role = |r: &str| json!({"people": {"deb": r}});
    post(&w.app, &url("members"), "bob", json!({"people": {"cy": "viewer", "deb": "editor"}})).await;
    async fn say(w: &World, uri: &str, who: &str, b: &Value) -> (u16, String) {
        let g = send(&w.app, "POST", uri, Some(who), &[], &b.to_string()).await;
        (g.status, g.json["error"].as_str().unwrap_or_default().to_string())
    }
    const CHANGED: &str = "That can't be undone any more: the album has changed since.";
    // Bob took it out himself: nobody else's Undo brings it back.
    post(&w.app, &url("remove"), "bob", look.clone()).await;
    assert_eq!(say(&w, &url("add"), "deb", &undo).await, (409, CHANGED.into()));
    assert_eq!(w.seen("cy", &al).await, "own*");
    post(&w.app, &url("add"), "bob", undo.clone()).await;
    assert_eq!(w.seen("cy", &al).await, "look own*");
    // Once more: it is there, so there is nothing to do.
    let g = post(&w.app, &url("add"), "bob", undo.clone()).await;
    assert_eq!((&g.json["added"], &g.json["ids"]), (&json!(0), &json!([])));
    // Deb took it out, and lost the album since.
    post(&w.app, &url("remove"), "deb", look.clone()).await;
    for (r, status) in [("viewer", 403), ("remove", 404)] {
        post(&w.app, &url("members"), "bob", role(r)).await;
        assert_eq!(say(&w, &url("add"), "deb", &undo).await.0, status, "{r}");
        assert_eq!(w.seen("cy", &al).await, "own*", "{r}");
    }
    post(&w.app, &url("members"), "bob", role("editor")).await;
    post(&w.app, &url("add"), "deb", undo.clone()).await;
    assert_eq!(w.seen("cy", &al).await, "look own*", "she may change it again");
    // Put back by hand in between, and taken out by somebody else: bob's own removal is over.
    post(&w.app, &url("remove"), "bob", look.clone()).await;
    post(&w.app, &url("add"), "deb", look.clone()).await;
    post(&w.app, &url("remove"), "deb", look.clone()).await;
    assert_eq!(say(&w, &url("add"), "bob", &undo).await, (409, CHANGED.into()));
    // All of it, or nothing.
    post(&w.app, &url("remove"), "bob", json!({"files": w.files(&["own"])})).await;
    let both = json!({"files": w.files(&["own", "look"]), "undo": true});
    assert_eq!(say(&w, &url("add"), "bob", &both).await.0, 409);
    assert_eq!(w.seen("bob", &al).await, "");
    // She had put it in, bob took it out, and her account is gone: it comes back as the album owner's.
    post(&w.app, &url("add"), "deb", undo.clone()).await;
    post(&w.app, &url("remove"), "bob", look.clone()).await;
    crate::photolink::hand_over_albums(&w.app.store, &auth::users(&w.app.store), "deb", "boss").unwrap();
    assert!(!json!(albums::load_for(&w.app, "bob")).to_string().contains("\"deb\""));
    post(&w.app, &url("add"), "bob", undo.clone()).await;
    assert_eq!((w.seen("cy", &al).await, w.note("bob", &id).await), ("look".into(), json!(ONE_HERE)));
    // The list of what was taken out is kept for a day.
    post(&w.app, &url("remove"), "bob", look.clone()).await;
    let mut all = albums::load_for(&w.app, "bob");
    all[0]["removed"][&w.ids["look"]][2] = json!(1);
    assert!(albums::save_for(&w.app, "bob", all).is_ok());
    assert_eq!(say(&w, &url("add"), "bob", &undo).await, (409, CHANGED.into()));
    post(&w.app, &url("add"), "bob", json!({"files": w.files(&["work"])})).await;
    post(&w.app, &url("remove"), "bob", json!({"files": w.files(&["work"])})).await;
    let kept = albums::load_for(&w.app, "bob")[0]["removed"].clone();
    assert!(kept[&w.ids["look"]].is_null() && kept[&w.ids["work"]].is_array(), "the old line went: {kept}");
}

/// Which folders a person chose for their own Photos is no matter for an album they put pictures in.
#[tokio::test]
async fn what_i_put_in_an_album_stays_when_my_own_photos_show_other_folders() {
    let w = world("own-choice").await;
    let id = w.album("cy", &[]).await;
    let al = format!("cy/{id}");
    let people = json!({"people": {"bob": "editor", "dan": "viewer"}, "link": true});
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "cy", people).await;
    post(&w.app, &format!("/api/photos/albums/{al}/add"), "bob", json!({"files": w.files(&["own", "work"])})).await;
    let user = |n: &str| auth::users(&w.app.store).into_iter().find(|u| u.username == n).unwrap();
    // Nobody yet, then one more person each time: the adder, the album's owner, a member.
    for who in ["", "bob", "cy", "dan"] {
        if !who.is_empty() {
            mounts::set_photos_mode(&w.app.store, &user(who), mounts::PhotosMode::Only).unwrap();
        }
        for person in ["bob", "cy", "dan", "eve"] {
            // The album shows places: its owner, who has neither in their own account, is told them too.
            assert_eq!(w.seen(person, &al).await, "own* work*", "{person}, after {who:?} chose");
            assert!(w.note(person, &al).await.is_null(), "{person}, after {who:?} chose");
        }
        assert!(w.note("cy", &id).await.is_null(), "after {who:?} chose");
        // Everywhere else the album shows to a member: its card on both pages, and all that is shared with them.
        let cards = get(&w.app, "/api/photos/albums", Some("dan"), &[]).await;
        let page = get(&w.app, "/api/photos/shared", Some("dan"), &[]).await;
        assert_eq!((&cards.json["shared"][0]["count"], &page.json["albums"][0]["count"]), (&json!(2), &json!(2)), "after {who:?} chose");
        let every = get(&w.app, "/api/photos?shared=with_me", Some("dan"), &[]).await;
        let of_album = every.json["photos"].as_array().unwrap().iter().filter(|p| p["album"] == json!(al)).count();
        assert_eq!(of_album, 2, "after {who:?} chose");
        let g = get(&w.app, &format!("/api/photos/thumb/{}/256?album={al}", w.ids["own"]), Some("dan"), &[]).await;
        assert!([200, 202].contains(&g.status), "after {who:?} chose: {}", g.status);
    }
}

/// When the person who put a picture in is gone, nobody is told that they added it themselves.
#[tokio::test]
async fn a_picture_whose_adder_is_gone_is_not_called_the_owners() {
    for undone in [false, true] {
        let w = world(if undone { "gone-undo" } else { "gone" }).await;
        let id = w.album("cy", &[]).await;
        let al = format!("cy/{id}");
        let url = |act: &str| format!("/api/photos/albums/{al}/{act}");
        let look = json!({"files": w.files(&["look"])});
        post(&w.app, &url("members"), "cy", json!({"people": {"deb": "editor", "dan": "manager", "bob": "viewer"}})).await;
        post(&w.app, &url("add"), "deb", look.clone()).await;
        assert_eq!((w.seen("dan", &al).await, w.note("cy", &id).await), ("look*".into(), Value::Null));
        if undone {
            post(&w.app, &url("remove"), "cy", look.clone()).await;
        }
        crate::photolink::hand_over_albums(&w.app.store, &auth::users(&w.app.store), "deb", "boss").unwrap();
        if undone {
            post(&w.app, &url("add"), "cy", json!({"files": w.files(&["look"]), "undo": true})).await;
        }
        assert_eq!((w.seen("dan", &al).await, w.seen("bob", &al).await), ("".into(), "look".into()));
        for page in [&id, &al] {
            assert_eq!(w.note("cy", page).await, json!(ONE_HERE), "{page}, undone: {undone}");
        }
        let g = post(&w.app, &url("members"), "cy", json!({"people": {"eve": "viewer"}})).await;
        assert_eq!(g.json["note"], json!(ONE_HERE), "{}", g.json);
        assert!(w.note("dan", &al).await.is_null() && w.note("bob", &al).await.is_null());
    }
}

/// A server folder given to its owner as "Can view" goes by the same rule as one given to anybody.
#[tokio::test]
async fn a_folder_given_to_the_server_owner_to_view_is_not_passed_on() {
    let w = world("given").await;
    let s = &w.app.store;
    let boss = auth::users(s).into_iter().find(|u| u.username == "boss").unwrap();
    let mut given: Value = serde_json::from_slice(&std::fs::read(s.meta().join("mounts.json")).unwrap()).unwrap();
    given[mounts::account_key(s, &boss).unwrap()] = json!({"disk": DISK});
    std::fs::write(s.meta().join("mounts.json"), given.to_string()).unwrap();
    mounts::add_path(s, &boss, mounts::Kind::Photos, DISK, "").unwrap();
    let id = w.album("boss", &["disk"]).await;
    let al = format!("boss/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "boss", json!({"people": {"dan": "viewer", "cy": "viewer"}})).await;
    for (access, dan, note) in [("view", "", json!(ONE_HERE)), ("change", "disk*", Value::Null)] {
        std::fs::write(s.meta().join("mount-access.json"), json!({ DISK: access }).to_string()).unwrap();
        assert!(w.seen("cy", &al).await.starts_with("disk"), "{access}: theirs to open");
        assert_eq!((w.seen("dan", &al).await, w.note("boss", &id).await), (dan.into(), note), "{access}");
    }
}

/// The answer to adding speaks of the album, not only of whoever adds; and a picture that is there already
/// stays with the one who put it in for as long as it goes on through them.
#[tokio::test]
async fn adding_says_and_keeps_what_is_true_of_the_album() {
    let w = world("adding").await;
    // Not shared with the server's owner, but with the album's owner as "Can edit": everyone sees it.
    w.share("ann/Look", &[("deb", Role::Edit)], Role::None);
    let al = format!("deb/{}", w.album("deb", &[]).await);
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "deb", json!({"people": {"boss": "editor", "dan": "viewer"}})).await;
    let g = post(&w.app, &format!("/api/photos/albums/{al}/add"), "boss", json!({"files": w.files(&["look"])})).await;
    assert_eq!((&g.json["added"], &g.json["note"], w.seen("dan", &al).await), (&json!(1), &Value::Null, "look*".into()), "{}", g.json);
    // Deb puts it in cy's album, then ann (it is hers) adds it as well.
    let al = format!("cy/{}", w.album("cy", &[]).await);
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "cy", json!({"people": {"deb": "editor", "ann": "editor", "dan": "viewer"}})).await;
    let add = format!("/api/photos/albums/{al}/add");
    let look = json!({"files": w.files(&["look"])});
    let adder = || albums::load_for(&w.app, "cy")[0]["added"][&w.ids["look"]].clone();
    post(&w.app, &add, "deb", look.clone()).await;
    let user = |n: &str| auth::users(&w.app.store).into_iter().find(|u| u.username == n).unwrap();
    mounts::set_photos_mode(&w.app.store, &user("deb"), mounts::PhotosMode::Only).unwrap();
    let g = post(&w.app, &add, "ann", look.clone()).await;
    assert_eq!((adder(), &g.json["note"]), (json!("deb"), &Value::Null), "it went on through her already");
    w.share("ann/Look", &[("deb", Role::View)], Role::None);
    assert_eq!(w.seen("dan", &al).await, "");
    post(&w.app, &add, "ann", look).await;
    assert_eq!((adder(), w.seen("dan", &al).await), (json!("ann"), "look*".into()));
}

/// After a change the count is of the pictures the person sees, as on the album's page.
#[tokio::test]
async fn a_change_counts_the_pictures_the_person_sees() {
    let w = world("count").await;
    let id = w.album("bob", &["look", "link", "own"]).await;
    let al = format!("bob/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": {"dan": "manager", "deb": "editor"}})).await;
    let calls = [
        ("rename", json!({"name": "Trip 2"})),
        ("members", json!({"people": {"cy": "viewer"}})),
        ("add", json!({"files": []})),
        ("remove", json!({"files": []})),
    ];
    for (act, b) in &calls {
        let g = post(&w.app, &format!("/api/photos/albums/{al}/{act}"), "dan", b.clone()).await;
        assert_eq!(g.json["count"], 2, "{act}, own and link: {}", g.json);
    }
    // One deb put in that bob can't open himself: each answer counts what the album's page and card show him.
    // (The old address leaves that one out of its page; no page of the app reads there.)
    w.share("ann/Work", &[("deb", Role::Edit)], Role::None);
    let g = post(&w.app, &format!("/api/photos/albums/{al}/add"), "deb", json!({"files": w.files(&["work"])})).await;
    assert_eq!((&g.json["added"], &g.json["count"]), (&json!(1), &json!(4)), "all of them: {}", g.json);
    for (url, n) in [(&id, 3), (&al, 4)] {
        let g = post(&w.app, &format!("/api/photos/albums/{url}/rename"), "bob", json!({"name": "Trip"})).await;
        assert_eq!(g.json["count"], 4, "{url}: {}", g.json);
        assert_eq!(w.seen("bob", url).await.split(' ').count(), n, "{url}: the page");
    }
}
