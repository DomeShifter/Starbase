//! Card 694: the albums of a removed account belong to the owner who removes it.

use super::*;
use crate::{lockstat, photolink, removal, spaces, start, store};

impl World {
    async fn remove_bob(&self) -> Got {
        send(&self.app, "DELETE", "/api/users?username=bob", Some("boss"), &[], "").await
    }

    async fn put_away(&self) -> Got {
        send(&self.app, "POST", "/api/users/removal?folder=bob", Some("boss"), &[], "").await
    }

    async fn preview(&self) -> (Value, Value) {
        let g = get(&self.app, "/api/users/removal?username=bob", Some("boss"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        (g.json["albums"].clone(), g.json["album_pictures_left"].clone())
    }

    async fn waiting(&self) -> Value {
        get(&self.app, "/api/users/removal", Some("boss"), &[]).await.json["folders"].clone()
    }

    async fn invite(&self, al: &str, owner: &str, people: Value) {
        post(&self.app, &format!("/api/photos/albums/{al}/members"), owner, json!({"people": people})).await;
    }

    async fn add(&self, al: &str, who: &str, names: &[&str]) {
        let g = post(&self.app, &format!("/api/photos/albums/{al}/add"), who, json!({"files": self.files(names)})).await;
        assert_eq!(g.json["added"], json!(names.len()), "{}", g.json);
    }

    /// Everybody's albums as they are kept: (whose, the album).
    fn kept(&self) -> Vec<(&'static str, Value)> {
        let of = |who: &'static str| albums::load_for(&self.app, who).into_iter().map(move |al| (who, al));
        lockstat::as_request(|| ["boss", "bob", "cy", "deb"].into_iter().flat_map(of).collect())
    }

    /// Photos looks through the folder that came to boss.
    async fn look_again(&self) {
        post(&self.app, "/api/photos/enable?folder=boss/Removed%20%E2%80%93%20bob/Own", "boss", json!({})).await;
        testkit::settle_async(&service(&self.app.store).unwrap()).await;
    }

    fn block(&self, who: &str) -> std::path::PathBuf {
        let path = albums::path_for(&self.app.store, who);
        let tmp = std::path::PathBuf::from(format!("{}.tmp", path.display()));
        std::fs::create_dir_all(tmp.join("x")).unwrap();
        tmp
    }
}

/// The album keeps its name, its people, its link and its choices, and the pictures from their folder
/// with it; those of somebody who is still there stay for as long as that person shares them.
#[tokio::test]
async fn an_album_goes_on_with_its_new_owner() {
    let w = world("handed").await;
    w.share("ann/Work", &[("bob", Role::Edit), ("boss", Role::Edit)], Role::None);
    w.share("ann/One", &[("bob", Role::Edit)], Role::None);
    let id = w.album("bob", &["work", "link", "disk", "own", "one"]).await;
    let (old, new) = (format!("bob/{id}"), format!("boss/{id}"));
    w.invite(&old, "bob", json!({"boss": "viewer", "cy": "viewer", "deb": "editor"})).await;
    post(&w.app, &format!("/api/photos/albums/{old}/settings"), "bob", json!({"link": true, "show_places": false})).await;
    w.add(&old, "deb", &["look"]).await;
    assert_eq!(w.seen("dan", &old).await, "link look one own work");
    assert_eq!(w.preview().await, (json!(1), json!(3)), "link and disk were only his to view, one is not the owner's to pass on");

    let g = w.remove_bob().await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(get(&w.app, &format!("/api/photos/albums/{old}"), Some("cy"), &[]).await.status, 404);
    let page = get(&w.app, &format!("/api/photos/albums/{new}"), Some("boss"), &[]).await.json;
    assert_eq!((&page["name"], &page["link"], &page["show_places"]), (&json!("Trip"), &json!(true), &json!(false)));
    assert_eq!(page["show_names"], json!(false), "the owner never chose to show his names to these people");
    let people: Vec<(&str, &str)> =
        page["members"].as_array().unwrap().iter().map(|m| (m["username"].as_str().unwrap(), m["role"].as_str().unwrap())).collect();
    assert_eq!(people, [("boss", "manager"), ("cy", "viewer"), ("deb", "editor")]);
    for who in ["boss", "cy", "dan"] {
        assert_eq!(w.seen(who, &new).await.replace('*', ""), "look own work", "{who}");
    }
    let mine = get(&w.app, "/api/photos/albums", Some("boss"), &[]).await.json;
    assert_eq!((mine["albums"].as_array().map(Vec::len), &mine["shared"]), (Some(1), &json!([])), "{mine}");
    assert!(!w.kept()[0].1.to_string().contains("bob"), "{:?}", w.kept());

    // The server's owner may open everybody's files; the album goes by what deb and he are given.
    w.share("ann/Look", &[], Role::None);
    w.share("ann/Work", &[], Role::None);
    assert_eq!(w.seen("dan", &new).await, "own");
}

/// In somebody else's album their pictures go on through the new owner, those from their own folder only.
#[tokio::test]
async fn their_pictures_stay_in_other_peoples_albums() {
    let w = world("handed-others").await;
    let al = format!("cy/{}", w.album("cy", &[]).await);
    w.invite(&al, "cy", json!({"bob": "editor", "dan": "viewer"})).await;
    w.add(&al, "bob", &["own", "work"]).await;
    let his = format!("boss/{}", w.album("boss", &[]).await);
    w.invite(&his, "boss", json!({"bob": "editor", "dan": "viewer"})).await;
    w.add(&his, "bob", &["own"]).await;
    assert_eq!(w.seen("dan", &al).await, "own* work*");
    assert_eq!(w.preview().await, (json!(0), json!(0)));
    assert_eq!(w.remove_bob().await.status, 200);
    assert_eq!((w.seen("dan", &al).await, w.seen("dan", &his).await), ("own*".into(), "own*".into()));
    let added: Vec<Value> = w.kept().iter().map(|(_, a)| a["added"].clone()).collect();
    assert_eq!(added, [json!({}), json!({ w.ids["own"].as_str(): "boss" })], "{:?}", w.kept());
}

/// The new owner's list can't be saved: the album waits with their name, and comes with the next try, with
/// the pictures that others shared with them too.
#[tokio::test]
async fn an_album_that_cant_be_saved_waits() {
    let w = world("handed-later").await;
    w.share("ann/Work", &[("bob", Role::Edit), ("boss", Role::Edit)], Role::None);
    let id = w.album("bob", &["own", "work"]).await;
    assert_eq!(w.preview().await, (json!(1), json!(0)));
    w.invite(&format!("bob/{id}"), "bob", json!({"dan": "viewer"})).await;
    let blocked = w.block("boss");
    for again in [false, true] {
        let g = if again { w.put_away().await } else { w.remove_bob().await };
        assert!(g.status >= 400, "{}", g.json);
        assert_eq!((w.kept().len(), w.kept()[0].0, w.waiting().await), (1, "bob", json!(["bob"])), "nothing is lost");
        assert!(w.app.store.full("boss/Removed – bob/Own/own.jpg").is_file(), "the folder doesn't wait");
    }
    let new = json!({"username": "bob", "name": "New", "password": "longpassword"});
    assert!(send(&w.app, "POST", "/api/users", Some("boss"), &[], &new.to_string()).await.status >= 400, "the name is not free");
    let linked = lockstat::as_request(|| auth::add_linked(&w.app.store, "bob", "Bob", "https://id.example", "1", false)).unwrap();
    assert_eq!(linked.username, "bob2", "nor for a single sign-on");
    lockstat::as_request(|| start::finish_stopped(&w.app.store));
    std::fs::remove_dir_all(blocked).unwrap();
    let g = w.put_away().await;
    assert_eq!((g.status, &g.json["albums"], &g.json["album_pictures_left"]), (200, &json!(1), &json!(0)), "{}", g.json);
    assert_eq!((w.seen("dan", &format!("boss/{id}")).await, w.waiting().await), ("own* work*".into(), json!([])));
    assert_eq!(w.kept().len(), 1);
    let left = lockstat::as_request(|| crate::kept_by_name::left_overs(&w.app.store, "bob"));
    assert_eq!(left, Ok(vec![]), "the name is free");
}

/// Stopped after any step, and done again: the album is there once, with its picture.
#[tokio::test]
async fn a_stop_never_loses_or_doubles_an_album() {
    for step in 1.. {
        assert!(step < 30);
        let w = world(&format!("handed-stop-{step}")).await;
        let id = w.album("bob", &["own"]).await;
        w.invite(&format!("bob/{id}"), "bob", json!({"dan": "viewer"})).await;
        let s = &w.app.store;
        let ask = removal::Ask { by: "boss", id: None, end_links: false };
        let stopped = store::stopped_at(step, || drop(lockstat::as_request(|| spaces::remove(s, "bob", &ask)).expect("removed")));
        lockstat::as_request(|| start::finish_stopped(s));
        lockstat::as_request(|| s.synced_index().and_then(|_| s.synced_folders())).unwrap();
        if auth::users(s).iter().any(|u| u.username == "bob") {
            assert_eq!(w.remove_bob().await.status, 200, "step {step}: again");
        }
        if w.waiting().await != json!([]) {
            let g = w.put_away().await;
            assert_eq!(g.status, 200, "step {step}: {}", g.json);
        }
        let kept = w.kept();
        assert_eq!((kept.len(), kept[0].0, &kept[0].1["id"]), (1, "boss", &json!(id)), "step {step}: {kept:?}");
        assert_eq!(w.seen("dan", &format!("boss/{id}")).await, "own*", "step {step}");
        if !stopped {
            assert!(step > 2, "it was stopped: {step}");
            break;
        }
    }
}

/// Saved with one owner when it stopped, and another one goes on: it isn't given twice.
#[tokio::test]
async fn an_album_is_given_once() {
    let w = world("handed-once").await;
    w.album("bob", &["own"]).await;
    let s = &w.app.store;
    let whose = || w.kept().iter().map(|k| k.0).collect::<Vec<_>>();
    let both = |step| {
        store::stopped_at(step, || drop(lockstat::as_request(|| photolink::hand_over_albums(s, &auth::users(s), "bob", "boss"))))
            && whose() == ["boss", "bob"]
    };
    assert!((1..10).any(both), "saved before the old list goes");
    lockstat::as_request(|| photolink::hand_over_albums(s, &auth::users(s), "bob", "deb")).unwrap();
    assert_eq!(whose(), ["boss"]);
    assert!(w.kept()[0].1["show_names"].is_null(), "nobody else is in it");
}

/// A picture in their Locked shows to nobody afterwards. One of somebody else's goes out, and is only counted
/// with the rest: nothing says why.
#[tokio::test]
async fn a_locked_picture_in_an_album_stays_hidden() {
    let w = world("handed-locked").await;
    let id = w.album("bob", &["own", "work", "link"]).await;
    w.invite(&format!("bob/{id}"), "bob", json!({"dan": "viewer"})).await;
    let s = &w.app.store;
    let list = json!({"files": { w.ids["own"].as_str(): "bob", w.ids["work"].as_str(): "ann" }});
    lockstat::as_request(|| s.save_json(&s.meta().join("locked.json"), &list)).unwrap();
    assert_eq!(w.preview().await, (json!(1), json!(2)), "all but his own");
    let g = w.remove_bob().await;
    assert_eq!((g.status, &g.json["album_pictures_left"]), (200, &json!(2)), "{}", g.json);
    assert_eq!(w.kept()[0].1["files"], json!(w.files(&["own"])), "somebody else's can't be judged");
    for who in ["boss", "dan"] {
        let g = get(&w.app, &format!("/api/photos/albums/boss/{id}"), Some(who), &[]).await;
        assert_eq!((g.status, &g.json["photos"]), (200, &json!([])), "{who}: {}", g.json);
        assert!(!["own", "work"].iter().any(|n| g.json.to_string().contains(w.ids[*n].as_str())), "{who}: {}", g.json);
    }
}

/// The names on faces go off in a shared album, and only those where they were on are counted.
#[tokio::test]
async fn names_that_go_off_are_counted() {
    let w = world("handed-names").await;
    let mut ids = Vec::new();
    for (people, names) in [(json!({"dan": "viewer"}), true), (json!({"dan": "viewer"}), false), (json!({}), true), (json!({"boss": "viewer"}), true)]
    {
        let id = w.album("bob", &["own"]).await;
        w.invite(&format!("bob/{id}"), "bob", people).await;
        if !names {
            post(&w.app, &format!("/api/photos/albums/bob/{id}/settings"), "bob", json!({"show_names": false})).await;
        }
        ids.push(id);
    }
    let g = w.remove_bob().await;
    assert_eq!((g.status, &g.json["albums"], &g.json["albums_names_off"]), (200, &json!(4), &json!(1)), "{}", g.json);
    let off = w.kept().iter().filter(|(_, al)| al["show_names"] == false).count();
    assert_eq!((w.kept().len(), off), (ids.len(), 2), "the one nobody else is in now keeps its choice");
}

/// The folder came, the albums didn't yet, and the owner gives the folder another name: the pictures
/// are still theirs, so they stay in the album.
#[tokio::test]
async fn a_renamed_folder_is_still_theirs() {
    let w = world("handed-renamed").await;
    let id = w.album("bob", &["own"]).await;
    w.invite(&format!("bob/{id}"), "bob", json!({"dan": "viewer"})).await;
    let blocked = w.block("boss");
    assert!(w.remove_bob().await.status >= 400);
    std::fs::remove_dir_all(blocked).unwrap();
    post(&w.app, "/api/folders/rename?path=boss/Removed%20%E2%80%93%20bob&name=Old", "boss", json!({})).await;
    assert!(w.app.store.full("boss/Old/Own/own.jpg").is_file());
    let g = w.put_away().await;
    assert_eq!((g.status, &g.json["albums"], &g.json["album_pictures_left"]), (200, &json!(1), &json!(0)), "{}", g.json);
    assert_eq!((w.kept()[0].0, &w.kept()[0].1["files"]), ("boss", &json!(w.files(&["own"]))));
}

/// Whether `who` is an owner of the server from now on.
fn make_owner(w: &World, who: &str, owner: bool) {
    lockstat::as_request(|| {
        let mut users = auth::load(&w.app.store);
        users.iter_mut().find(|u| u["username"] == who).unwrap().insert("owner".into(), json!(owner));
        auth::save(&w.app.store, &users).unwrap();
    });
}

/// Bob's album with `own`, which dan is in. boss removed him and has his folder; the album couldn't be
/// saved with boss and waits. deb is an owner too by now.
async fn halfway(name: &str) -> (World, String) {
    let w = world(name).await;
    let id = w.album("bob", &["own"]).await;
    w.invite(&format!("bob/{id}"), "bob", json!({"dan": "viewer"})).await;
    let blocked = w.block("boss");
    assert!(w.remove_bob().await.status >= 400);
    std::fs::remove_dir_all(blocked).unwrap();
    assert!(w.app.store.full("boss/Removed – bob/Own/own.jpg").is_file() && w.kept()[0].0 == "bob");
    make_owner(&w, "deb", true);
    (w, id)
}

async fn put_away_by(w: &World, who: &str) -> Value {
    let g = send(&w.app, "POST", "/api/users/removal?folder=bob", Some(who), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(w.waiting().await, json!([]));
    g.json
}

/// One owner has the folder already and another one puts away the rest: it goes to the first, so the pictures
/// still show in the album. The other one is told who has it, and nothing of what is in that Drive.
#[tokio::test]
async fn the_rest_goes_to_the_owner_who_has_the_folder() {
    for bin in [false, true] {
        let (w, id) = halfway(&format!("handed-two-{bin}")).await;
        if bin {
            let g = send(&w.app, "DELETE", "/api/folders?path=boss/Removed%20%E2%80%93%20bob", Some("boss"), &[], "").await;
            assert_eq!(g.status, 200, "{}", g.json);
        }
        let told = put_away_by(&w, "deb").await;
        assert_eq!((w.kept().len(), w.kept()[0].0), (1, "boss"), "in the Bin: {bin}");
        if bin {
            let g = post(&w.app, "/api/bin/restore?name=Removed%20%E2%80%93%20bob", "boss", json!({})).await;
            assert_eq!(g.status, 200, "{}", g.json);
            w.look_again().await;
        }
        assert_eq!(w.seen("dan", &format!("boss/{id}")).await, "own*", "in the Bin: {bin}");
        let boss = json!({"username": "boss", "name": "boss"});
        assert_eq!((&told["to"], &told["albums"], &told["album_pictures_left"]), (&boss, &json!(1), &json!(0)), "{told}");
        assert_eq!((&told["folder"], &told["folder_of"]), (&Value::Null, if bin { &Value::Null } else { &boss }), "{told}");
        assert!(!told.to_string().contains("Removed"), "{told}");
    }
}

/// The folder is with no owner any more: the rest goes to the one who puts it away, with the pictures that
/// owner may pass on. The others are counted, and nobody is told where they are.
#[tokio::test]
async fn a_folder_that_is_elsewhere_gives_away_nothing() {
    for (name, member) in [("lowered", false), ("drive", false), ("drive", true)] {
        let (w, id) = halfway(&format!("handed-{name}-{member}")).await;
        if name == "drive" {
            let drive = post(&w.app, "/api/drives", "boss", json!({"name": "Team"})).await.json["id"].as_str().unwrap().to_string();
            if member {
                let body = json!({"members": [["boss", "manager"], ["deb", "manager"]], "version": 1}).to_string();
                let g = send(&w.app, "PUT", &format!("/api/drives/{drive}/members"), Some("boss"), &[], &body).await;
                assert_eq!(g.status, 200, "{}", g.json);
            }
            let g = post(&w.app, &format!("/api/folders/move?path=boss/Removed%20%E2%80%93%20bob&to=%2B{drive}"), "boss", json!({})).await;
            assert_eq!(g.status, 200, "{}", g.json);
        } else {
            make_owner(&w, "boss", false);
        }
        let told = {
            let g = send(&w.app, "POST", "/api/users/removal?folder=bob", Some("deb"), &[], "").await;
            assert_eq!(g.status, 200, "{}", g.json);
            g.json
        };
        let files = if member { json!(w.files(&["own"])) } else { json!([]) };
        assert_eq!((w.kept().len(), w.kept()[0].0, &w.kept()[0].1["files"]), (1, "deb", &files), "{name} {member}: {id}");
        assert_eq!(told["album_pictures_left"], json!(usize::from(!member)), "{told}");
        let deb = json!({"username": "deb", "name": "deb"});
        assert_eq!((&told["to"], &told["folder"], &told["folder_of"]), (&deb, &Value::Null, &Value::Null), "{told}");
        assert!(!told.to_string().contains("Removed"), "{told}");
    }
}

/// A second bob, after the first one's folder came to boss: `own` is boss's now, and bob is given it.
/// His album holds it, and dan is in the album.
async fn second_bob(name: &str, role: Role, names: &[&str]) -> (World, String) {
    let w = world(name).await;
    assert_eq!(w.remove_bob().await.status, 200);
    auth::add(&w.app.store, "bob", "bob", "bobpassword").unwrap();
    w.look_again().await;
    w.share("boss/Removed – bob/Own", &[("bob", role), ("deb", role)], Role::None);
    let id = w.album("bob", names).await;
    w.invite(&format!("bob/{id}"), "bob", json!({"dan": "viewer", "deb": "editor"})).await;
    (w, id)
}

/// The new owner's own picture, that they could only view: it showed to nobody through them, and doesn't now.
#[tokio::test]
async fn a_folder_with_the_same_name_is_not_theirs() {
    let (w, id) = second_bob("handed-second", Role::View, &["own"]).await;
    assert_eq!(w.seen("dan", &format!("bob/{id}")).await, "");
    assert_eq!(w.preview().await, (json!(1), json!(1)));
    assert_eq!(w.remove_bob().await.status, 200);
    assert_eq!(w.seen("dan", &format!("boss/{id}")).await, "");
}

/// One that is deleted or in a Locked while they are removed doesn't show either when it comes back.
#[tokio::test]
async fn what_comes_back_later_shows_to_nobody_new() {
    for bin in [true, false] {
        let (w, id) = second_bob(&format!("handed-back-{bin}"), Role::View, &["own"]).await;
        let s = &w.app.store;
        let locked = s.meta().join("locked.json");
        let own = &w.ids["own"];
        if bin {
            let g = send(&w.app, "DELETE", &format!("/api/files/{own}"), Some("boss"), &[], "").await;
            assert_eq!(g.status, 200, "{}", g.json);
        } else {
            lockstat::as_request(|| s.save_json(&locked, &json!({"files": { own.as_str(): "boss" }}))).unwrap();
        }
        assert_eq!(w.preview().await, (json!(1), json!(1)), "it doesn't show now, but it goes out");
        let g = w.remove_bob().await;
        assert_eq!((g.status, &g.json["album_pictures_left"]), (200, &json!(1)), "Bin: {bin}: {}", g.json);
        if bin {
            post(&w.app, "/api/bin/restore?name=own.jpg", "boss", json!({})).await;
            w.look_again().await;
        } else {
            lockstat::as_request(|| s.save_json(&locked, &json!({"files": {}}))).unwrap();
        }
        let g = get(&w.app, &format!("/api/photos/thumb/{own}/256"), Some("boss"), &[]).await;
        assert!(g.status < 400, "it is back (Bin: {bin}): {} {}", g.status, g.json);
        assert_eq!(w.seen("dan", &format!("boss/{id}")).await, "", "Bin: {bin}");
    }
}

/// Their own picture in their Bin stays in the album, and shows again when the owner puts it back.
#[tokio::test]
async fn their_own_deleted_picture_comes_back_to_the_album() {
    let w = world("handed-own-bin").await;
    let id = w.album("bob", &["own"]).await;
    w.invite(&format!("bob/{id}"), "bob", json!({"dan": "viewer"})).await;
    let g = send(&w.app, "DELETE", &format!("/api/files/{}", w.ids["own"]), Some("bob"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(w.remove_bob().await.status, 200);
    assert_eq!(w.seen("dan", &format!("boss/{id}")).await, "");
    post(&w.app, "/api/bin/restore?name=own.jpg", "boss", json!({})).await;
    w.look_again().await;
    assert_eq!(w.seen("dan", &format!("boss/{id}")).await.replace('*', ""), "own");
}

/// Somebody put it in while they might change it; by now they may only view it.
#[tokio::test]
async fn a_picture_whose_adder_was_lowered_goes_out() {
    let (w, id) = second_bob("handed-lowered", Role::Edit, &[]).await;
    let (old, new) = (format!("bob/{id}"), format!("boss/{id}"));
    w.add(&old, "deb", &["own"]).await;
    assert_eq!(w.seen("dan", &old).await, "own*");
    w.share("boss/Removed – bob/Own", &[("bob", Role::View), ("deb", Role::View)], Role::None);
    assert_eq!(w.seen("dan", &old).await, "");
    assert_eq!(w.preview().await, (json!(1), json!(1)));
    assert_eq!(w.remove_bob().await.status, 200);
    assert_eq!(w.seen("dan", &new).await, "");
}

/// A picture that showed to nobody new was taken out just before: putting it back afterwards doesn't show it.
#[tokio::test]
async fn undo_brings_back_nothing_that_goes_out() {
    let (w, id) = second_bob("handed-undo", Role::View, &["own"]).await;
    let body = json!({"files": w.files(&["own"])});
    post(&w.app, &format!("/api/photos/albums/bob/{id}/remove"), "deb", body.clone()).await;
    assert_eq!(w.remove_bob().await.status, 200);
    let undo = json!({"files": w.files(&["own"]), "undo": true});
    let g = send(&w.app, "POST", &format!("/api/photos/albums/boss/{id}/add"), Some("deb"), &[], &undo.to_string()).await;
    assert_eq!((g.status, w.seen("dan", &format!("boss/{id}")).await), (409, String::new()), "{}", g.json);
}

/// A list that can't be read now waits; one that is damaged is put aside, and the rest goes on.
#[tokio::test]
async fn an_unreadable_album_list_waits_and_a_damaged_one_is_put_aside() {
    let w = world("handed-unread").await;
    let id = w.album("bob", &["own"]).await;
    let list = albums::path_for(&w.app.store, "bob");
    let good = std::fs::read(&list).unwrap();
    std::fs::remove_file(&list).unwrap();
    std::fs::create_dir(&list).unwrap();
    let g = w.remove_bob().await;
    assert!(g.status >= 400 && g.json.to_string().contains("albums can't be read"), "{}", g.json);
    assert_eq!(w.waiting().await, json!(["bob"]));
    std::fs::remove_dir(&list).unwrap();
    std::fs::write(&list, &good).unwrap();
    assert_eq!(w.put_away().await.status, 200);
    assert_eq!((w.kept().len(), &w.kept()[0].1["id"], w.waiting().await), (1, &json!(id), json!([])));

    for damage in ["{\"albums\": [{\"id", "{\"albums\": 5}"] {
        let w = world("handed-damaged").await;
        w.album("bob", &["own"]).await;
        let list = albums::path_for(&w.app.store, "bob");
        std::fs::write(&list, damage).unwrap();
        let g = get(&w.app, "/api/users/removal?username=bob", Some("boss"), &[]).await;
        assert_eq!((g.status, &g.json["albums"], &g.json["albums_damaged"]), (200, &json!(0), &json!(true)), "{}", g.json);
        let g = w.remove_bob().await;
        let said = g.json["message"].as_str().unwrap_or_default().to_string();
        assert_eq!((g.status, w.waiting().await), (200, json!([])), "{}", g.json);
        let name = said.trim_end_matches('.').rsplit(' ').next().unwrap();
        assert_eq!(std::fs::read_to_string(w.app.store.meta().join(name)).unwrap_or_default(), damage, "{said}");
        assert!(w.app.store.full("boss/Removed – bob/Own/own.jpg").is_file());
    }

    // Damaged by the time it is put away: said there too, apart from what stayed in the Bin.
    let w = world("handed-damaged").await;
    w.album("bob", &["own"]).await;
    let list = albums::path_for(&w.app.store, "bob");
    std::fs::remove_file(&list).unwrap();
    std::fs::create_dir(&list).unwrap();
    assert!(w.remove_bob().await.status >= 400);
    std::fs::remove_dir(&list).unwrap();
    std::fs::write(&list, "{").unwrap();
    let g = w.put_away().await;
    assert_eq!((g.status, &g.json["stayed"]), (200, &json!([])), "{}", g.json);
    assert!(g.json["albums_message"].is_string() && g.json["albums_message"] == g.json["message"], "{}", g.json);
}
