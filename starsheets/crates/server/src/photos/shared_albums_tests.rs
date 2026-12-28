//! Shared albums through the router (shared_albums.rs): who may do what, and that the album pass
//! opens only the album's own pictures, only through the album routes.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth, sharing};

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

fn names(g: &Got) -> Vec<String> {
    let mut n: Vec<String> = g.json["photos"].as_array().into_iter().flatten().filter_map(|p| p["name"].as_str().map(str::to_string)).collect();
    n.sort();
    n
}

fn leaks(g: &Got, ids: &[&String]) -> bool {
    let text = String::from_utf8_lossy(&g.bytes);
    ids.iter().any(|id| text.contains(id.as_str()))
}

#[tokio::test]
async fn shared_albums_open_only_the_album_through_the_album_routes() {
    let root = tmp("shared-albums");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob"), ("cat", "Cat"), ("dan", "Dan")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let put = |p: &str, b: Vec<u8>| {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    };
    let london = Some(((51, 30, 0), 'N', (0, 7, 0), 'W'));
    // Each file's bytes differ (Photos stores identical files once).
    let pic = |date: &str, gps| with_exif(&jpeg(&halves(60, 40)), &exif_block(1, date, gps));
    put("ann/Trip/a.jpg", pic("2024:07:14 18:30:05", london));
    put("ann/Trip/b.jpg", pic("2023:01:01 00:00:00", None));
    put("ann/Trip/d.jpg", pic("2022:01:01 00:00:00", None));
    put("ann/Trip/e.jpg", pic("2021:01:01 00:00:00", None));
    put("ann/Private/c.jpg", pic("2020:01:01 00:00:00", None));
    put("cat/Mine/k.jpg", pic("2019:01:01 00:00:00", None));
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let id = |p: &str| ids[p].clone();
    let (a, b, c, d, e, k) =
        (id("ann/Trip/a.jpg"), id("ann/Trip/b.jpg"), id("ann/Private/c.jpg"), id("ann/Trip/d.jpg"), id("ann/Trip/e.jpg"), id("cat/Mine/k.jpg"));
    for (f, who) in [("ann/Trip", "ann"), ("ann/Private", "ann"), ("cat/Mine", "cat")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(who), &[], "").await.status, 200);
    }
    let t = Instant::now();
    loop {
        let st = get(&app, "/api/photos/status", Some("boss"), &[]).await;
        if st.json["pictures"]["ready"].as_u64().unwrap_or(0) >= 6 && st.json["pictures"]["pending"].as_u64() == Some(0) {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", st.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let g = post(&app, "/api/photos/albums", "ann", json!({"name": "Family", "files": [a, b, d, e]})).await;
    assert_eq!(g.json["count"], 4, "{}", g.json);
    let al = g.json["id"].as_str().unwrap().to_string();
    let url = format!("/api/photos/albums/ann/{al}");
    let pass = format!("album=ann/{al}");

    // Not a member yet, an unknown album, an unknown owner: all the same plain 404.
    let no = get(&app, &url, Some("bob"), &[]).await;
    assert_eq!(no.status, 404);
    for u in ["/api/photos/albums/ann/nosuch".to_string(), format!("/api/photos/albums/nobody/{al}")] {
        let g = get(&app, &u, Some("bob"), &[]).await;
        assert_eq!((g.status, &g.json), (404, &no.json), "{u}");
    }
    assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/256?{pass}"), Some("bob"), &[]).await.status, 404, "no pass before joining");

    // Members: real accounts only; the owner can't be put on the list; Viewers and Editors can't change it.
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"members": [["ghost", "viewer"]]})).await.status, 400);
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"members": [["ann", "viewer"]]})).await.status, 400);
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"members": [["bob", "boss"]]})).await.status, 400);
    let g = post(&app, &format!("{url}/members"), "ann", json!({"members": [["bob", "viewer"], ["cat", "editor"]]})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    // The owner's own view (by ID only) lists the members too: the Share dialog and the album header read it there.
    let g = get(&app, &format!("/api/photos/albums/{al}"), Some("ann"), &[]).await;
    let who: Vec<&str> = g.json["members"].as_array().unwrap().iter().map(|m| m["username"].as_str().unwrap()).collect();
    assert_eq!(who, ["ann", "bob", "cat"], "{}", g.json);
    // The owner's Albums page marks it shared (card 127 step 7: "4 pictures · shared").
    let g = get(&app, "/api/photos/albums", Some("ann"), &[]).await;
    let card = g.json["albums"].as_array().unwrap().iter().find(|c| c["id"] == json!(al)).cloned().unwrap_or_default();
    assert_eq!(card["shared"], json!(true), "{}", g.json);
    assert_eq!(card["people"], json!(2), "card 111: shared with two people: {}", g.json);

    // Bob sees the album: four pictures, no folders, places shown by default (James 2026-11-29).
    let g = get(&app, &url, Some("bob"), &[]).await;
    assert_eq!((g.status, g.json["role"].as_str()), (200, Some("viewer")), "{}", g.json);
    assert_eq!(names(&g), ["a.jpg", "b.jpg", "d.jpg", "e.jpg"]);
    assert!(g.json["photos"].as_array().unwrap().iter().all(|p| p["folder"] == ""), "{}", g.json);
    assert!(!String::from_utf8_lossy(&g.bytes).contains("ann/Trip"), "no owner paths: {}", g.json);
    assert!(g.json["photos"].as_array().unwrap().iter().any(|p| p["gps"]["lat"].is_number()), "{}", g.json);
    let shared = get(&app, "/api/photos/albums", Some("bob"), &[]).await;
    let card = &shared.json["shared"][0];
    assert_eq!((card["owner"].as_str(), card["role"].as_str(), card["count"].as_u64()), (Some("ann"), Some("viewer"), Some(4)), "{}", shared.json);
    assert_eq!(card["people"], json!(2), "card 111: Bob sees Ann and Cat: {}", shared.json);
    assert_eq!(shared.json["albums"], json!([]), "not one of Bob's own albums");
    assert!(get(&app, "/api/photos/albums", Some("dan"), &[]).await.json["shared"].as_array().unwrap().is_empty());
    assert_eq!(get(&app, &url, Some("dan"), &[]).await.status, 404, "not a member");

    // The pass: thumb, info and faces through the album only; never a picture outside it.
    assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/256"), Some("bob"), &[]).await.status, 403, "no pass without the album");
    assert!([200, 202].contains(&get(&app, &format!("/api/photos/thumb/{a}/256?{pass}"), Some("bob"), &[]).await.status));
    for u in
        [format!("/api/photos/thumb/{c}/256?{pass}"), format!("/api/photos/thumb/{a}/256?album=ann/nosuch"), format!("/api/photos/info/{c}?{pass}")]
    {
        assert_eq!(get(&app, &u, Some("bob"), &[]).await.status, 404, "{u}");
    }
    assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/256?{pass}"), Some("dan"), &[]).await.status, 404, "a non-member can't use the pass");
    let g = get(&app, &format!("/api/photos/info/{a}?{pass}"), Some("bob"), &[]).await;
    assert_eq!((g.status, g.json["folder"].as_str(), g.json["writable"].as_bool()), (200, Some(""), Some(false)), "{}", g.json);
    assert!(g.json["exif"]["lat"].is_number(), "{}", g.json);
    assert_ne!(get(&app, &format!("/api/photos/info/{a}"), Some("bob"), &[]).await.status, 200);
    let g = get(&app, &format!("/api/photos/faces/{a}?{pass}"), Some("bob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert!(g.json["people"].as_array().unwrap().iter().all(|p| p.get("id").is_none() && p.get("pic").is_none()));

    // No leaks: Drive listing, search, zip, the owner's Timeline, Places, People, Events.
    let pics = [&a, &b, &c, &d, &e];
    for u in [
        "/api/files".to_string(),
        "/api/content-search?q=jpg".to_string(),
        "/api/photos?folder=ann/Trip".to_string(),
        "/api/photos?all=1".to_string(),
        "/api/photos/places".to_string(),
        "/api/photos/places?all=1".to_string(),
        "/api/photos/events".to_string(),
        "/api/photos/people".to_string(),
        format!("/api/files/{a}"),
        format!("/api/files/{a}/raw"),
        format!("/api/photos/edits/{a}"),
    ] {
        let g = get(&app, &u, Some("bob"), &[]).await;
        assert!(!leaks(&g, &pics), "{u} leaked an album picture to a guest: {} {}", g.status, String::from_utf8_lossy(&g.bytes));
    }
    for u in [format!("/api/zip?files={a}"), format!("/api/files/{a}/raw"), format!("/api/photos/export/{a}")] {
        assert_ne!(get(&app, &u, Some("bob"), &[]).await.status, 200, "{u}");
    }

    // Viewer: may star, nothing else.
    for act in ["add", "remove", "rename", "members", "settings", "delete"] {
        let g = post(&app, &format!("{url}/{act}"), "bob", json!({"files": [b], "name": "x", "members": []})).await;
        assert_eq!(g.status, 403, "viewer {act}: {}", g.json);
    }
    assert_eq!(post(&app, &format!("{url}/star"), "bob", json!({"files": [a, c], "on": true})).await.json["ids"], json!([a]));
    let g = get(&app, &url, Some("bob"), &[]).await;
    assert!(g.json["photos"].as_array().unwrap().iter().any(|p| p["id"] == json!(a) && p["starred"] == true), "{}", g.json);
    assert!(
        get(&app, &url, Some("ann"), &[]).await.json["photos"].as_array().unwrap().iter().all(|p| p["starred"] == false),
        "Bob's star is his own"
    );

    // Editor ("Can add photos"): adds only pictures she may see herself; can't rename or change settings.
    let g = post(&app, &format!("{url}/add"), "cat", json!({"files": [k, c, "nosuchid"]})).await;
    assert_eq!((g.status, g.json["ids"].clone()), (200, json!([k])), "{}", g.json);
    for act in ["rename", "settings", "delete"] {
        assert_eq!(post(&app, &format!("{url}/{act}"), "cat", json!({"name": "x", "members": []})).await.status, 403, "editor {act}");
    }
    // She may share, up to her own role (card 159): never "Can manage", never the owner.
    let g = post(&app, &format!("{url}/members"), "cat", json!({"people": {"bob": "manager"}})).await;
    assert_eq!((g.status, g.json["error"].clone()), (403, json!(starbase_design::share_rule::ABOVE_YOU)), "{}", g.json);
    assert_eq!(post(&app, &format!("{url}/members"), "cat", json!({"people": {"ann": "remove"}})).await.status, 403, "the owner");
    let g = post(&app, &format!("{url}/members"), "cat", json!({"people": {"bob": "editor"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(g.json["members"], json!([["bob", "editor"], ["cat", "editor"]]), "only Bob changed, in his place");
    assert_eq!(post(&app, &format!("{url}/members"), "cat", json!({"people": {"bob": "viewer"}})).await.status, 200);
    assert_eq!(post(&app, &format!("{url}/members"), "cat", json!({"people": {"nobody": "viewer"}})).await.status, 400, "no such account");
    // A view-only picture from a third person is refused (rule 3); once it is hers to edit it goes in.
    let private_id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Private").unwrap().0;
    let share = |role| sharing::Share { people: vec![("cat".into(), role)], link: sharing::Role::None, ..Default::default() };
    sharing::set(&app.store, sharing::Item::Folder(&private_id), &share(sharing::Role::View)).unwrap();
    let g = post(&app, &format!("{url}/add"), "cat", json!({"files": [c]})).await;
    assert_eq!((g.status, g.json["ids"].clone()), (200, json!([])), "view-only picture refused: {}", g.json);
    sharing::set(&app.store, sharing::Item::Folder(&private_id), &share(sharing::Role::None)).unwrap();
    // Remove keeps the file.
    assert_eq!(post(&app, &format!("{url}/remove"), "cat", json!({"files": [b]})).await.json["count"], 4);
    assert!(app.store.full("ann/Trip/b.jpg").is_file());
    assert_eq!(names(&get(&app, &url, Some("bob"), &[]).await), ["a.jpg", "d.jpg", "e.jpg", "k.jpg"]);

    // A Manager can't remove or demote the owner; Cat leaving keeps her picture in (Q3).
    post(&app, &format!("{url}/members"), "ann", json!({"members": [["bob", "manager"], ["cat", "editor"]]})).await;
    assert_eq!(post(&app, &format!("{url}/members"), "bob", json!({"members": [["ann", "viewer"]]})).await.status, 403);
    // An editor can't remove or demote a Manager, even with the old whole-list request.
    assert_eq!(post(&app, &format!("{url}/members"), "cat", json!({"people": {"bob": "remove"}})).await.status, 403);
    assert_eq!(post(&app, &format!("{url}/members"), "cat", json!({"members": [["cat", "editor"]]})).await.status, 403);
    // A deleted account left on the list never blocks a save (card 159).
    let mut all = super::albums::load_for(&app, "ann");
    let at = all.iter().position(|al| url.ends_with(al["id"].as_str().unwrap())).unwrap();
    all[at]["members"] = json!([["bob", "manager"], ["cat", "editor"], ["ghost", "manager"]]);
    assert!(super::albums::save_for(&app, "ann", all).is_ok());
    let g = post(&app, &format!("{url}/members"), "cat", json!({"members": [["bob", "manager"], ["cat", "editor"], ["ghost", "manager"]]})).await;
    assert_eq!((g.status, g.json["skipped"].clone()), (200, json!(["ghost"])), "{}", g.json);
    // An Editor's old whole-list save that leaves out a deleted Manager takes it off: no rank needed.
    let g = post(&app, &format!("{url}/members"), "cat", json!({"members": [["bob", "manager"], ["cat", "editor"]]})).await;
    assert_eq!((g.status, g.json["members"].clone()), (200, json!([["bob", "manager"], ["cat", "editor"]])), "{}", g.json);
    assert_eq!(post(&app, &format!("{url}/members"), "bob", json!({"members": [["bob", "manager"]]})).await.status, 200);
    assert_eq!(get(&app, &url, Some("ann"), &[]).await.json["role"], "manager");
    // A Manager can't delete the album (rule 1) or touch the owner's switches (rule 2).
    for act in ["delete", "settings"] {
        assert_eq!(post(&app, &format!("{url}/{act}"), "bob", json!({"show_places": true})).await.status, 403, "manager {act}");
    }
    assert_eq!(get(&app, &url, Some("ann"), &[]).await.status, 200, "album still there");
    assert_eq!(get(&app, &url, Some("cat"), &[]).await.status, 404, "Cat is no longer a member");
    assert!(names(&get(&app, &url, Some("bob"), &[]).await).contains(&"k.jpg".to_string()));

    // The owner's switch hides places from guests.
    assert_eq!(post(&app, &format!("{url}/settings"), "ann", json!({"show_places": false})).await.json["show_places"], false);
    let g = get(&app, &url, Some("bob"), &[]).await;
    assert!(g.json["photos"].as_array().unwrap().iter().all(|p| p["gps"].is_null()), "{}", g.json);
    assert!(get(&app, &format!("/api/photos/info/{a}?{pass}"), Some("bob"), &[]).await.json["exif"]["lat"].is_null());

    // Locked or in the Bin: out of the album for everyone at once.
    assert_eq!(post(&app, "/api/photos/locked/add", "ann", json!({"files": [d]})).await.json["changed"], 1);
    assert_eq!(send(&app, "DELETE", &format!("/api/files/{e}"), Some("ann"), &[], "").await.status, 200);
    assert_eq!(names(&get(&app, &url, Some("bob"), &[]).await), ["a.jpg", "k.jpg"]);
    assert_eq!(get(&app, &format!("/api/photos/thumb/{d}/256?{pass}"), Some("bob"), &[]).await.status, 404);

    // "Anyone signed in with the link" (role_in): off, a non-member gets the plain 404; on, any
    // signed-in person views; off again, closed again.
    assert_eq!(get(&app, &url, Some("dan"), &[]).await.status, 404, "link off: non-member denied");
    assert_eq!(post(&app, &format!("{url}/settings"), "ann", json!({"link": true})).await.json["link"], true);
    let g = get(&app, &url, Some("dan"), &[]).await;
    assert_eq!(g.status, 200, "link on: signed-in viewer allowed");
    assert_eq!(names(&g), ["a.jpg", "k.jpg"]);
    // The link opens it by its address only: it is in no list of somebody the album doesn't name,
    // pictures and address included. Bob, who is named, has it in both.
    for u in ["/api/photos/albums", "/api/photos/shared", "/api/photos/library", "/api/photos?all=1", "/api/share-notices", "/api/files"] {
        let told = |g: &Got| {
            let t = g.json.to_string();
            [al.as_str(), a.as_str(), "a.jpg", "k.jpg"].into_iter().filter(|w| t.contains(w)).map(str::to_string).collect::<Vec<_>>()
        };
        let g = get(&app, u, Some("dan"), &[]).await;
        assert!(told(&g).is_empty(), "{u} tells somebody not named: {:?} {}", told(&g), g.json);
        if ["/api/photos/albums", "/api/photos/shared"].contains(&u) {
            let g = get(&app, u, Some("bob"), &[]).await;
            assert!(g.status == 200 && g.json.to_string().contains(&al), "control, {u} for a named member: {} {}", g.status, g.json);
        }
    }
    assert_eq!(post(&app, &format!("{url}/add"), "dan", json!({"files": [a]})).await.status, 403, "link gives Viewer only");
    assert_eq!(post(&app, &format!("{url}/settings"), "ann", json!({"link": false})).await.json["link"], false);
    assert_eq!(get(&app, &url, Some("dan"), &[]).await.status, 404, "link off again");

    // A hidden album (made to share a few pictures) is off "My albums", listed under "Shared by me".
    let h = post(&app, "/api/photos/albums", "ann", json!({"name": "2 pictures", "files": [a], "hidden": true})).await;
    let hid = h.json["id"].as_str().unwrap().to_string();
    let list = get(&app, "/api/photos/albums", Some("ann"), &[]).await;
    let ids_in =
        |k: &str| -> Vec<String> { list.json[k].as_array().into_iter().flatten().filter_map(|c| c["id"].as_str().map(str::to_string)).collect() };
    assert!(!ids_in("albums").contains(&hid), "{}", list.json);
    assert!(ids_in("albums").contains(&al), "{}", list.json);
    assert_eq!(ids_in("shared_by_me"), vec![hid.clone()], "{}", list.json);
    assert_eq!(post(&app, &format!("/api/photos/albums/{hid}/delete"), "ann", json!({})).await.status, 200);

    // Account removal: off every member list. The owner deleting the album keeps the files.
    crate::photolink::hand_over_albums(&app.store, &auth::users(&app.store), "bob", "boss").unwrap();
    assert_eq!(get(&app, &url, Some("bob"), &[]).await.status, 404);
    assert_eq!(post(&app, &format!("{url}/delete"), "ann", json!({})).await.json["deleted"], true);
    assert!(app.store.full("ann/Trip/a.jpg").is_file());
    let _ = std::fs::remove_dir_all(&root);
}

/// Card 355 S7: an album share notice, through the routes, with a second and third person.
#[tokio::test]
async fn s7_adding_a_member_writes_one_album_notice_and_nothing_else_does() {
    let root = tmp("shared-album-notices");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob"), ("cat", "Cat"), ("dan", "Dan")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    std::fs::create_dir_all(s.full("ann/Trip")).unwrap();
    std::fs::write(s.full("ann/Trip/a.jpg"), with_exif(&jpeg(&halves(60, 40)), &exif_block(1, "2024:07:14 18:30:05", None))).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let a = ids["ann/Trip/a.jpg"].clone();
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Trip", Some("ann"), &[], "").await.status, 200);
    let t = Instant::now();
    loop {
        let st = get(&app, "/api/photos/status", Some("boss"), &[]).await;
        if st.json["pictures"]["ready"].as_u64().unwrap_or(0) >= 1 && st.json["pictures"]["pending"].as_u64() == Some(0) {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", st.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let g = post(&app, "/api/photos/albums", "ann", json!({"name": "Family", "files": [a]})).await;
    let al = g.json["id"].as_str().unwrap().to_string();
    let url = format!("/api/photos/albums/ann/{al}");
    let key = format!("ann/{al}");
    let notices = |who: &'static str| {
        let app = app.clone();
        async move { get(&app, "/api/share-notices", Some(who), &[]).await }
    };
    // The positive control: a share-notices read that shows an album notice at all.
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"people": {"bob": "viewer"}})).await.status, 200);
    let g = notices("bob").await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(
        g.json["notices"]
            .as_array()
            .map(|n| n.iter().map(|x| (x["item"].clone(), x["key"].clone(), x["name"].clone(), x["by"].clone())).collect::<Vec<_>>()),
        Some(vec![(json!("album"), json!(key), json!("Family"), json!("Ann"))]),
        "exactly one album notice for Bob: {}",
        g.json
    );
    // Nothing for anyone else: not the owner, not people who were never added.
    for who in ["ann", "cat", "dan"] {
        assert_eq!(notices(who).await.json["notices"], json!([]), "{who}");
    }
    // A role change, the link switch and a name change write none for Bob (his one entry stays one).
    let at_first = notices("bob").await.json["notices"][0]["at"].clone();
    tokio::time::sleep(Duration::from_millis(20)).await; // a re-written notice would carry a later time
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"people": {"bob": "editor"}})).await.status, 200);
    assert_eq!(post(&app, &format!("{url}/settings"), "ann", json!({"link": true})).await.status, 200);
    assert_eq!(post(&app, &format!("{url}/settings"), "ann", json!({"link": false})).await.status, 200);
    assert_eq!(post(&app, &format!("{url}/rename"), "ann", json!({"name": "Family 2"})).await.status, 200);
    let g = notices("bob").await;
    assert_eq!((g.json["notices"].as_array().map(Vec::len), g.json["notices"][0]["at"].clone()), (Some(1), at_first), "no new notice: {}", g.json);
    assert_eq!(g.json["notices"][0]["name"], "Family 2", "the CURRENT name, resolved on read");
    // The link switch gives Dan no notice (and he was never a member); Bob editing the list tells the new person only.
    assert_eq!(notices("dan").await.json["notices"], json!([]));
    assert_eq!(post(&app, &format!("{url}/members"), "bob", json!({"people": {"cat": "viewer"}})).await.status, 200);
    assert_eq!(notices("cat").await.json["notices"].as_array().map(Vec::len), Some(1));
    assert_eq!(notices("cat").await.json["notices"][0]["by"], "Bob");
    assert_eq!(notices("bob").await.json["notices"].as_array().map(Vec::len), Some(1), "Bob (the saver) got no second one");
    // A removal writes none for anyone else; once removed, the notice is gone from his GET.
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"people": {"cat": "remove"}})).await.status, 200);
    assert_eq!(notices("cat").await.json["notices"], json!([]), "removed: gone from Cat's GET");
    // An Undo (quiet) tells nobody.
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"people": {"cat": "remove"}, "quiet": true})).await.status, 200);
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"people": {"dan": "viewer"}, "quiet": true})).await.status, 200);
    assert_eq!(notices("dan").await.json["notices"], json!([]), "quiet: no notice");
    // The whole-list request: only the person newly in it is told.
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"members": [["bob", "editor"], ["cat", "viewer"]]})).await.status, 200);
    assert_eq!(notices("cat").await.json["notices"].as_array().map(Vec::len), Some(1));
    // Bob removed: gone; a link alone never shows one (Dan opens it by link, no notice).
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"people": {"bob": "remove"}})).await.status, 200);
    assert_eq!(notices("bob").await.json["notices"], json!([]));
    assert_eq!(post(&app, &format!("{url}/settings"), "ann", json!({"link": true})).await.status, 200);
    assert_eq!(notices("dan").await.json["notices"], json!([]));
    // The DELETE route clears an album notice (the app's Open and Dismiss).
    let g = send(&app, "DELETE", "/api/share-notices", Some("cat"), &[], &json!({"item": "album", "key": key}).to_string()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(notices("cat").await.json["notices"], json!([]));
    // The album deleted: its notice goes too.
    assert_eq!(post(&app, &format!("{url}/members"), "ann", json!({"people": {"dan": "viewer"}})).await.status, 200);
    assert_eq!(notices("dan").await.json["notices"].as_array().map(Vec::len), Some(1));
    assert_eq!(post(&app, &format!("{url}/delete"), "ann", json!({})).await.status, 200);
    assert_eq!(notices("dan").await.json["notices"], json!([]), "album gone");
    let _ = std::fs::remove_dir_all(&root);
}
