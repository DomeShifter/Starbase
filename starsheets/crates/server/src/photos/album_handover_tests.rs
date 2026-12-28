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

/// The new owner's list can't be saved: the album waits with their name, and comes with the next try.
#[tokio::test]
async fn an_album_that_cant_be_saved_waits() {
    let w = world("handed-later").await;
    let id = w.album("bob", &["own"]).await;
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
    std::fs::remove_dir_all(blocked).unwrap();
    let g = w.put_away().await;
    assert_eq!((g.status, &g.json["albums"], &g.json["album_pictures_left"]), (200, &json!(1), &json!(0)), "{}", g.json);
    assert_eq!((w.seen("dan", &format!("boss/{id}")).await, w.waiting().await), ("own*".into(), json!([])));
    assert_eq!(w.kept().len(), 1);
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
}

/// A picture in their Locked shows to nobody afterwards, and nothing says that there is one.
#[tokio::test]
async fn a_locked_picture_in_an_album_stays_hidden() {
    let w = world("handed-locked").await;
    let id = w.album("bob", &["own", "work", "link"]).await;
    w.invite(&format!("bob/{id}"), "bob", json!({"dan": "viewer"})).await;
    let s = &w.app.store;
    let list = json!({"files": { w.ids["own"].as_str(): "bob", w.ids["work"].as_str(): "ann" }});
    lockstat::as_request(|| s.save_json(&s.meta().join("locked.json"), &list)).unwrap();
    assert_eq!(w.preview().await, (json!(1), json!(1)), "only the third one is counted");
    assert_eq!(w.remove_bob().await.status, 200);
    assert_eq!(w.kept()[0].1["files"], json!(w.files(&["own", "work"])), "they come back when they are unlocked");
    for who in ["boss", "dan"] {
        let g = get(&w.app, &format!("/api/photos/albums/boss/{id}"), Some(who), &[]).await;
        assert_eq!((g.status, &g.json["photos"]), (200, &json!([])), "{who}: {}", g.json);
        assert!(!["own", "work"].iter().any(|n| g.json.to_string().contains(w.ids[*n].as_str())), "{who}: {}", g.json);
    }
}
