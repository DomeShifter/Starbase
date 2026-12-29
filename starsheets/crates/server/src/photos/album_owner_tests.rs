//! An album at its own address is the same for its owner as for the people in it, and adding to an album says
//! what happened to every picture that was asked for. Through the real router.

use super::*;

/// The pictures of album `al` as `who` opens it, by name.
async fn page(w: &World, who: &str, al: &str) -> std::collections::BTreeMap<String, Value> {
    let g = get(&w.app, &format!("/api/photos/albums/{al}"), Some(who), &[]).await;
    assert_eq!(g.status, 200, "{who}: {}", g.json);
    let named = |p: &Value| (p["name"].as_str().unwrap().trim_end_matches(".jpg").to_string(), p.clone());
    g.json["photos"].as_array().unwrap().iter().map(named).collect()
}

/// The pictures `who` has by the album alone: each of them is marked with the album and names no folder, and
/// exactly those are the ones whose own file they can't open.
async fn by_the_album(w: &World, who: &str, al: &str) -> String {
    let mut out = Vec::new();
    for (name, p) in page(w, who, al).await {
        let raw = get(&w.app, &format!("/api/files/{}/raw", w.ids[&name]), Some(who), &[]).await.status;
        assert!([200, 403, 404].contains(&raw), "{name}: {raw}");
        let marked = !p["album"].is_null();
        assert_eq!(marked, raw != 200, "{who}, {name}: the file answers {raw}, and the page says {p}");
        assert_eq!(p["folder"] == "", marked, "{who}, {name}: {p}");
        // The preview and the details are there, asked as the page says.
        let q = p["album"].as_str().or(p["ask"].as_str()).map(|a| format!("?album={a}")).unwrap_or_default();
        for what in ["thumb/ID/256", "info/ID"] {
            let g = get(&w.app, &format!("/api/photos/{}{q}", what.replace("ID", &w.ids[&name])), Some(who), &[]).await;
            assert!([200, 202].contains(&g.status), "{who} {what} {name}: {}", g.status);
        }
        if marked {
            assert_eq!(p["album"], json!(al), "{name}");
            out.push(name);
        }
    }
    out.join(" ")
}

#[tokio::test]
async fn an_album_is_the_same_for_its_owner_as_for_its_members() {
    let w = world("owner").await;
    let id = w.album("bob", &["look", "link", "own", "disk"]).await;
    let al = format!("bob/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": {"deb": "editor", "ann": "viewer"}})).await;
    // Work is deb's to change, and bob has it by his album only.
    let work = |bob: Role| w.share("ann/Work", &[("deb", Role::Edit), ("bob", bob)], Role::None);
    work(Role::None);
    post(&w.app, &format!("/api/photos/albums/{al}/add"), "deb", json!({"files": w.files(&["work"])})).await;
    let names = |p: std::collections::BTreeMap<String, Value>| p.into_keys().collect::<Vec<_>>().join(" ");
    assert_eq!(names(page(&w, "bob", &al).await), "disk link look own work");
    assert_eq!(names(page(&w, "ann", &al).await), "link look own work", "all but the server folder, which isn't given to her");
    assert_eq!(by_the_album(&w, "bob", &al).await, "work");
    for (name, p) in page(&w, "ann", &al).await {
        assert!(p["album"].is_null() && p["folder"] == "", "a member asks by the album for all of them, {name}: {p}");
    }
    // The ones he may only look at say so, for him alone.
    let less = |p: &std::collections::BTreeMap<String, Value>| {
        p.iter().filter(|(_, p)| !p["role"].is_null()).map(|(n, p)| format!("{n}:{}", p["role"].as_str().unwrap())).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(less(&page(&w, "bob", &al).await), "disk:view link:view look:view");
    assert_eq!(less(&page(&w, "ann", &al).await), "");
    // By its old address the owner is given what they can open themselves, as before.
    let old = page(&w, "bob", &id).await;
    assert!(old.values().all(|p| p["album"].is_null()), "{old:?}");
    assert_eq!(names(old), "disk link look own");
    // It follows the rights of now.
    work(Role::View);
    assert_eq!(by_the_album(&w, "bob", &al).await, "");
    assert_eq!(less(&page(&w, "bob", &al).await), "disk:view link:view look:view work:view");
    w.share("ann/Look", &[("deb", Role::Edit)], Role::None);
    assert_eq!(names(page(&w, "bob", &al).await), "disk link own work", "nobody in charge of it can open look");
    post(&w.app, &format!("/api/photos/albums/{al}/remove"), "bob", json!({"files": w.files(&["look"])})).await;
    post(&w.app, &format!("/api/photos/albums/{al}/add"), "deb", json!({"files": w.files(&["look"])})).await;
    assert_eq!(by_the_album(&w, "bob", &al).await, "look");
}

/// The card of an own album, and the answers to changing it, count what its page shows.
#[tokio::test]
async fn an_album_s_card_is_the_same_as_its_page() {
    let w = world("card").await;
    let id = w.album("bob", &["look"]).await;
    let al = format!("bob/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": {"deb": "editor"}})).await;
    let card = || async {
        let g = get(&w.app, "/api/photos/albums", Some("bob"), &[]).await.json;
        let c = g["albums"][0].clone();
        assert_eq!(c["at"], json!(al), "the address to read it at: {c}");
        let mut on_page: Vec<Value> = page(&w, "bob", &al).await.into_values().map(|p| p["id"].clone()).collect();
        let mut on_card = c["files"].as_array().unwrap().clone();
        on_page.sort_by_key(Value::to_string);
        on_card.sort_by_key(Value::to_string);
        assert_eq!(on_card, on_page);
        assert_eq!(c["count"], json!(on_page.len()));
        (c["cover"]["id"].as_str().unwrap_or("").to_string(), c["cover_album"].clone())
    };
    assert_eq!(card().await, (w.ids["look"].clone(), Value::Null));
    // Deb puts one in that he has by the album only: it is counted, and the newest.
    w.share("ann/Work", &[("deb", Role::Edit)], Role::None);
    post(&w.app, &format!("/api/photos/albums/{al}/add"), "deb", json!({"files": w.files(&["work"])})).await;
    assert_eq!(card().await, (w.ids["work"].clone(), json!(al)));
    let g = post(&w.app, &format!("/api/photos/albums/{id}/add"), "bob", json!({"files": w.files(&["own"])})).await;
    assert_eq!(g.json["count"], 3, "{}", g.json);
    assert_eq!(card().await, (w.ids["own"].clone(), Value::Null));
    let g = post(&w.app, &format!("/api/photos/albums/{id}/remove"), "bob", json!({"files": w.files(&["own"])})).await;
    assert_eq!(g.json["count"], 2, "{}", g.json);
    // Nobody in charge of it can open work any more.
    w.share("ann/Work", &[], Role::None);
    assert_eq!(card().await, (w.ids["look"].clone(), Value::Null));
}

/// An own album is whole whatever folders its owner's Photos show: what they may open outside those is on the
/// page, on the card and as its cover, and the page names the address its preview is asked at.
#[tokio::test]
async fn an_own_album_is_whole_whatever_folders_my_photos_show() {
    let w = world("chosen").await;
    let user = |n: &str| auth::users(&w.app.store).into_iter().find(|u| u.username == n).unwrap();
    // Their own picture, one of somebody else's behind a link (the server's owner), and one an editor put in.
    let bob = format!("bob/{}", w.album("bob", &["own"]).await);
    let boss = format!("boss/{}", w.album("boss", &["link"]).await);
    let cy = format!("cy/{}", w.album("cy", &["look"]).await);
    for who in ["bob", "boss"] {
        mounts::set_photos_mode(&w.app.store, &user(who), mounts::PhotosMode::Only).unwrap();
    }
    std::fs::write(w.app.store.meta().join("mount-access.json"), json!({ DISK: "edit" }).to_string()).unwrap();
    post(&w.app, &format!("/api/photos/albums/{cy}/members"), "cy", json!({"people": {"bob": "editor"}})).await;
    let g = post(&w.app, &format!("/api/photos/albums/{cy}/add"), "bob", json!({"files": w.files(&["disk"])})).await;
    assert_eq!(g.json["added"], 1, "{}", g.json);
    for (who, al, name, n) in [("bob", &bob, "own", 1), ("boss", &boss, "link", 1), ("cy", &cy, "disk", 2)] {
        let id = &w.ids[name];
        let raw = get(&w.app, &format!("/api/files/{id}/raw"), Some(who), &[]).await;
        assert_eq!(raw.status, 200, "{who} may open {name}");
        // `by_the_album` asks every preview and the details as the page says to.
        assert_eq!(by_the_album(&w, who, al).await, "", "{who} may open them all");
        let p = &page(&w, who, al).await[name];
        assert_eq!((&p["ask"], &p["album"]), (&json!(al), &Value::Null), "{who}: {p}");
        // Outside this album their Photos go on without it.
        let plain = get(&w.app, &format!("/api/photos/thumb/{id}/256"), Some(who), &[]).await;
        assert_eq!(plain.status, 404, "{who}, {name}");
        let c = get(&w.app, "/api/photos/albums", Some(who), &[]).await.json["albums"][0].clone();
        assert_eq!((&c["count"], c["files"].as_array().unwrap().len()), (&json!(n), n), "{who}: {c}");
        assert_eq!((&c["cover"]["id"], &c["cover_album"]), (&json!(id), &json!(al)), "{who}: {c}");
    }
    // One their Photos do show needs no such address.
    assert_eq!(page(&w, "cy", &cy).await["look"]["ask"], Value::Null);
}

/// A picture named again and again is one picture.
#[tokio::test]
async fn each_picture_of_a_request_is_taken_once() {
    let w = world("once").await;
    let al = format!("bob/{}", w.album("bob", &["own", "look"]).await);
    let twice = json!({"files": w.files(&["own", "look", "own", "look", "own"]), "on": true});
    let g = post(&w.app, &format!("/api/photos/albums/{al}/star"), "bob", twice).await;
    assert_eq!(g.json["ids"], json!(w.files(&["own", "look"])));
    // As many as an album holds, each named twice, is no more than that.
    let many = |n: usize| (0..n).flat_map(|i| [format!("p{i}"), format!("p{i}")]).collect::<Vec<_>>();
    let ids = albums::ids_of(&json!({"files": many(20_000)})).ok().unwrap();
    assert_eq!((ids.len(), ids[0].as_str(), ids[19_999].as_str()), (20_000, "p0", "p19999"));
    // One more is refused whole, whatever was asked, and nothing has changed.
    let id = al.strip_prefix("bob/").unwrap();
    for url in [format!("/{id}/add"), format!("/{al}/add"), format!("/{id}/remove"), format!("/{al}/remove"), format!("/{al}/star"), String::new()] {
        let mut files = many(20_000);
        files.insert(0, w.ids["work"].clone());
        files.insert(0, w.ids["own"].clone());
        let b = json!({"name": "Big", "files": files}).to_string();
        let g = send(&w.app, "POST", &format!("/api/photos/albums{url}"), Some("bob"), &[], &b).await;
        assert_eq!((g.status, g.json["error"].as_str()), (400, Some("That's too many pictures in one go: at most 20,000.")), "{url}: {}", g.json);
    }
    let cards = get(&w.app, "/api/photos/albums", Some("bob"), &[]).await.json;
    assert_eq!((cards["albums"].as_array().unwrap().len(), &cards["albums"][0]["count"]), (1, &json!(2)), "{cards}");
}

const GONE: &str = "1 picture wasn't added: it can't be opened here now.";
const DRIVE: &str = "1 picture wasn't added: it is in a shared drive, and those can't be in an album.";
const VIEW: &str = "1 picture wasn't added: you need \"Can edit\" for it.";
const FOLDER: &str = "1 picture wasn't added: its folder isn't in your Photos.";
const FULL: &str = "1 picture wasn't added: an album holds at most 20,000 pictures, and this one is full.";

/// What the answer to adding says: how many went in, how many were there, and about the rest.
fn told(g: &Got) -> (Value, Value, Value) {
    (g.json["added"].clone(), g.json["there"].clone(), g.json["left"].clone())
}

fn says(added: usize, there: usize, left: &[&str]) -> (Value, Value, Value) {
    (json!(added), json!(there), if left.is_empty() { Value::Null } else { json!(left.join(" ")) })
}

#[tokio::test]
async fn adding_to_an_album_says_why_a_picture_was_left_out() {
    let mut w = world("left").await;
    // Three more: one of bob's in Locked, one of his in the Bin, and one in a shared drive.
    let drive = post(&w.app, "/api/drives", "ann", json!({"name": "Team"})).await.json;
    let drive_id = drive["id"].as_str().unwrap().to_string();
    for (i, p) in ["bob/Own/locked.jpg", "bob/Own/binned.jpg", &format!("+{drive_id}/drive.jpg")].iter().enumerate() {
        std::fs::create_dir_all(w.app.store.full(p).parent().unwrap()).unwrap();
        std::fs::write(w.app.store.full(p), picture(80 + 2 * i as u32)).unwrap();
    }
    w.app.store.synced_index().unwrap();
    w.ids = w.app.store.index().iter().map(|(id, p)| (p.rsplit('/').next().unwrap().trim_end_matches(".jpg").to_string(), id.clone())).collect();
    w.ids.insert("unknown".into(), "zz9".into());
    let v = get(&w.app, &format!("/api/drives/{drive_id}"), Some("ann"), &[]).await.json["version"].clone();
    let team = json!({"members": [["ann", "manager"], ["bob", "manager"]], "version": v}).to_string();
    let r = send(&w.app, "PUT", &format!("/api/drives/{drive_id}/members"), Some("ann"), &[], &team).await;
    assert_eq!(r.status, 200, "members: {}", r.json);
    assert_eq!(post(&w.app, "/api/photos/locked/add", "bob", json!({"files": w.files(&["locked"])})).await.json["changed"], 1);
    let r = send(&w.app, "DELETE", &format!("/api/files/{}", w.ids["binned"]), Some("bob"), &[], "").await;
    assert_eq!(r.status, 200, "bin: {}", r.json);
    testkit::settle_async(&service(&w.app.store).unwrap()).await;

    let cy = format!("cy/{}", w.album("cy", &["look"]).await);
    post(&w.app, &format!("/api/photos/albums/{cy}/members"), "cy", json!({"people": {"bob": "editor"}})).await;
    // By itself, in bob's own album and in one of cy's that he may add to.
    for (pic, own, others) in [
        ("unknown", says(0, 0, &[GONE]), says(0, 0, &[GONE])),
        ("locked", says(0, 0, &[GONE]), says(0, 0, &[GONE])),
        ("binned", says(0, 0, &[GONE]), says(0, 0, &[GONE])),
        ("drive", says(0, 0, &[DRIVE]), says(0, 0, &[DRIVE])),
        ("one", says(0, 0, &[FOLDER]), says(0, 0, &[VIEW])),
        ("link", says(1, 0, &[]), says(0, 0, &[VIEW])),
        ("own", says(1, 0, &[]), says(1, 0, &[])),
    ] {
        let id = w.album("bob", &[]).await;
        let mine = post(&w.app, &format!("/api/photos/albums/{id}/add"), "bob", json!({"files": w.files(&[pic])})).await;
        assert_eq!(told(&mine), own, "{pic}, bob's own: {}", mine.json);
        let theirs = post(&w.app, &format!("/api/photos/albums/{cy}/add"), "bob", json!({"files": w.files(&[pic])})).await;
        assert_eq!(told(&theirs), others, "{pic}, cy's: {}", theirs.json);
        // A new album made with it says the same.
        let new = post(&w.app, "/api/photos/albums", "bob", json!({"name": "New", "files": w.files(&[pic])})).await;
        assert_eq!((&new.json["count"], &new.json["there"], &new.json["left"]), (&own.0, &own.1, &own.2), "{pic}, new: {}", new.json);
        // Nothing in the answer tells an unknown one from the ones that are away.
        if own == says(0, 0, &[GONE]) {
            for g in [&mine, &theirs, &new] {
                assert!(!g.json.to_string().contains(w.ids[pic].as_str()), "{pic}: {}", g.json);
            }
        }
    }
    // All at once, each asked twice: every picture is counted once, and each cause is said once, in a fixed order.
    let id = w.album("bob", &["own"]).await;
    let every = ["one", "link", "drive", "own", "unknown", "locked", "binned"];
    let twice: Vec<&str> = every.iter().chain(&every).copied().collect();
    let many = "3 pictures weren't added: they can't be opened here now.";
    for (added, there) in [(1, 1), (0, 2)] {
        let g = post(&w.app, &format!("/api/photos/albums/{id}/add"), "bob", json!({"files": w.files(&twice)})).await;
        assert_eq!(told(&g), says(added, there, &[many, DRIVE, FOLDER]), "{}", g.json);
    }
    let g = post(&w.app, &format!("/api/photos/albums/{cy}/add"), "bob", json!({"files": w.files(&twice)})).await;
    let two = "2 pictures weren't added: you need \"Can edit\" for them.";
    assert_eq!(told(&g), says(0, 1, &[many, DRIVE, two]), "{}", g.json);
    // Can edit, but his own Photos show other folders.
    let bob = auth::users(&w.app.store).into_iter().find(|u| u.username == "bob").unwrap();
    mounts::set_photos_mode(&w.app.store, &bob, mounts::PhotosMode::Only).unwrap();
    w.share("ann/Link", &[], Role::Edit);
    let g = post(&w.app, &format!("/api/photos/albums/{cy}/add"), "bob", json!({"files": w.files(&["link"])})).await;
    assert_eq!(told(&g), says(0, 0, &[FOLDER]), "{}", g.json);
}

/// "There already" is said of a picture the person sees in the album, and of no other.
#[tokio::test]
async fn there_already_is_said_of_what_i_see_in_the_album() {
    let w = world("there").await;
    let id = w.album("bob", &["own"]).await;
    let al = format!("bob/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": {"deb": "editor", "dan": "editor"}})).await;
    w.share("ann/Work", &[("deb", Role::Edit)], Role::None);
    let work = json!({"files": w.files(&["work", "own"])});
    let add = |u: &str| format!("/api/photos/albums/{u}/add");
    assert_eq!(told(&post(&w.app, &add(&al), "deb", work.clone()).await), says(1, 1, &[]));
    for (who, url) in [("bob", &id), ("bob", &al), ("dan", &al)] {
        let g = post(&w.app, &add(url), who, work.clone()).await;
        assert_eq!(told(&g), says(0, 2, &[]), "{who} at {url}: {}", g.json);
    }
    // Deb can't open it any more: it is in the list, and shows to nobody.
    w.share("ann/Work", &[], Role::None);
    for (who, url) in [("bob", &id), ("bob", &al), ("dan", &al), ("deb", &al)] {
        let g = post(&w.app, &add(url), who, work.clone()).await;
        assert_eq!(told(&g), says(0, 1, &[GONE]), "{who} at {url}: {}", g.json);
    }
    // The other changes have nothing to say about it.
    let g = post(&w.app, &format!("/api/photos/albums/{id}/remove"), "bob", json!({"files": w.files(&["own"])})).await;
    assert_eq!(told(&g), says(0, 0, &[]), "{}", g.json);
    let g = post(&w.app, &add(&id), "bob", json!({"files": w.files(&["own"]), "undo": true})).await;
    assert_eq!(told(&g), says(1, 0, &[]), "{}", g.json);
}

#[tokio::test]
async fn a_full_album_says_so() {
    let w = world("full").await;
    let id = w.album("bob", &["own"]).await;
    let mut all = albums::load_for(&w.app, "bob");
    let mut files: Vec<String> = (1..20_000).map(|i| format!("gone{i}")).collect();
    files.push(w.ids["own"].clone());
    all[0]["files"] = json!(files);
    assert!(albums::save_for(&w.app, "bob", all).is_ok());
    for url in [id.clone(), format!("bob/{id}")] {
        let g = post(&w.app, &format!("/api/photos/albums/{url}/add"), "bob", json!({"files": w.files(&["work", "own", "one"])})).await;
        let one = if url.contains('/') { VIEW } else { FOLDER };
        assert_eq!(told(&g), says(0, 1, &[one, FULL]), "{url}: {}", g.json);
        let cause = if url.contains('/') { "view_only" } else { "not_in_photos" };
        assert_eq!(g.json["left_by"], json!({"full": 1, cause: 1}), "{url}");
    }
}

/// Turning a picture is for who may change it: "Can view" and having it by an album are refused by the server,
/// whatever the app offers.
#[tokio::test]
async fn a_picture_to_look_at_is_not_turned() {
    let w = world("turn").await;
    let id = w.album("deb", &["look"]).await;
    post(&w.app, &format!("/api/photos/albums/deb/{id}/members"), "deb", json!({"people": {"dan": "viewer"}})).await;
    assert_eq!(w.seen("dan", &format!("deb/{id}")).await, "look*", "dan has it by the album");
    let turn = |who: &'static str| {
        let (app, uri) = (w.app.clone(), format!("/api/photos/rotate/{}", w.ids["look"]));
        async move { send(&app, "POST", &uri, Some(who), &[], r#"{"dir": "left"}"#).await }
    };
    let side = w.app.store.full("ann/Look/look.jpg.xmp");
    for who in ["bob", "dan"] {
        let g = turn(who).await;
        assert_eq!(g.status, 403, "{who}: {}", g.json);
        assert!(!side.exists(), "{who} changed nothing");
    }
    let g = turn("deb").await;
    assert_eq!(g.status, 200, "she may change it: {}", g.json);
    assert!(side.exists());
}

/// Where a picture was taken: the album's owner reads it of a picture they have by the album when the album shows
/// places, as its members do, and always of their own.
#[tokio::test]
async fn an_albums_places_switch_goes_for_its_owner_too() {
    let w = world("places").await;
    let id = w.album("bob", &["own", "look"]).await;
    let al = format!("bob/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": {"deb": "editor", "dan": "viewer"}})).await;
    w.share("ann/Work", &[("deb", Role::Edit)], Role::None);
    post(&w.app, &format!("/api/photos/albums/{al}/add"), "deb", json!({"files": w.files(&["work"])})).await;
    // Look is his to view only, and nothing he may pass on: the album says nothing about it.
    assert_eq!(w.seen("bob", &al).await, "look own* work*");
    assert_eq!(w.seen("dan", &al).await, "own* work*");
    let place = |name: &'static str| {
        let (app, uri) = (w.app.clone(), format!("/api/photos/info/{}?album={al}", w.ids[name]));
        async move { !get(&app, &uri, Some("bob"), &[]).await.json["exif"]["lat"].is_null() }
    };
    assert!(place("work").await, "Info says the same as the row");
    post(&w.app, &format!("/api/photos/albums/{al}/settings"), "bob", json!({"show_places": false})).await;
    assert_eq!(w.seen("bob", &al).await, "look own* work", "his own stays his to know");
    assert_eq!(w.seen("dan", &al).await, "own work");
    assert!(!place("work").await);
    // The same for one he may only look at by himself, and the page says to ask for it by the album.
    w.share("ann/Work", &[("deb", Role::Edit), ("bob", Role::View)], Role::None);
    for on in [false, true] {
        post(&w.app, &format!("/api/photos/albums/{al}/settings"), "bob", json!({"show_places": on})).await;
        assert_eq!(w.seen("bob", &al).await, if on { "look own* work*" } else { "look own* work" });
        assert_eq!(place("work").await, on, "Info says the same as the row");
        assert!(!place("look").await, "the album doesn't pass it on");
        let p = page(&w, "bob", &al).await;
        assert_eq!((&p["work"]["ask"], &p["look"]["ask"]), (&if on { json!(al) } else { Value::Null }, &Value::Null));
        let plain = get(&w.app, &format!("/api/photos/info/{}", w.ids["work"]), Some("bob"), &[]).await.json;
        assert!(plain["exif"]["lat"].is_null(), "not by the album");
    }
}

/// Info of a picture in somebody's album says why it names nobody.
#[tokio::test]
async fn an_albums_picture_says_why_it_names_nobody() {
    let w = world("names").await;
    let id = w.album("bob", &["own"]).await;
    let al = format!("bob/{id}");
    post(&w.app, &format!("/api/photos/albums/{al}/members"), "bob", json!({"people": {"dan": "viewer"}})).await;
    let faces = || async { get(&w.app, &format!("/api/photos/faces/{}?album={al}", w.ids["own"]), Some("dan"), &[]).await.json };
    let on = service(&w.app.store).unwrap().faces_on();
    assert_eq!(faces().await, json!({"on": on, "names": true, "people": [], "unnamed": 0}));
    // Not in the folders his own Photos show, so his People doesn't have it: nothing is said of what he named.
    let bob = auth::users(&w.app.store).into_iter().find(|u| u.username == "bob").unwrap();
    mounts::set_photos_mode(&w.app.store, &bob, mounts::PhotosMode::Only).unwrap();
    assert_eq!(faces().await, json!({"on": on, "names": null, "people": [], "unnamed": 0}));
    post(&w.app, &format!("/api/photos/albums/{al}/settings"), "bob", json!({"show_names": false})).await;
    assert_eq!(faces().await, json!({"on": on, "names": false, "people": [], "unnamed": 0}));
}
