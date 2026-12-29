//! `/api/here` (here.rs) over real sockets: what the server SENDS, not what a page makes of it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::time::Duration;

use serde_json::{Value, json};
use tokio::net::TcpStream;

use crate::access_sweep_tests::sweep_3b::{send_text, socket};
use crate::live_drives_tests::{account, upload};
use crate::sharing::{Item, Role, Share};
use crate::tests::{Got, app as an_app, owned, post, read_frame, send};
use crate::{Shared, store};

/// The longest a message may take on a busy machine.
const LONG: Duration = Duration::from_secs(20);

struct World {
    app: Shared,
    ip: String,
    boss: String,
    file: String,
}

/// ada, ben and dee may edit boss's file, cam comments, vic views; eve is a stranger to it.
async fn world() -> World {
    let (app, ip, boss) = owned().await;
    for name in ["ada", "ben", "dee", "cam", "vic", "eve"] {
        account(&app, &ip, &boss, name).await;
    }
    let file = upload(&app, &ip, &boss, "boss", "Plan.csv").await;
    let of = |n: &str, r| (n.to_string(), r);
    let people = vec![of("ada", Role::Edit), of("ben", Role::Edit), of("dee", Role::Edit), of("cam", Role::Comment), of("vic", Role::View)];
    crate::sharing::set(&app.store, Item::File(&file), &Share { people, ..Default::default() }).unwrap();
    World { app, ip, boss, file }
}

impl World {
    fn cookie(&self, who: &str) -> String {
        format!("starsheets_session={}", crate::auth::new_session(&self.app.store, who).unwrap())
    }

    async fn page(&self, who: &str, page: &str) -> Page {
        Page::open(&self.app, &self.cookie(who), json!({"here": 1, "file": self.file, "page": page, "as": who})).await
    }

    /// What the Sharing window sends.
    async fn share(&self, people: Value) {
        let r = post(&self.app, &self.ip, &format!("/api/files/{}/sharing", self.file), &self.boss, json!({"people": people})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
}

/// One open page, as the browser holds it.
struct Page(TcpStream);

impl Page {
    async fn open(app: &Shared, cookie: &str, hello: Value) -> Page {
        let (head, s) = socket(app, "/api/here", cookie, "").await;
        assert!(head.starts_with("HTTP/1.1 101"), "{head}");
        let mut p = Page(s);
        p.say(&hello).await;
        p
    }

    async fn say(&mut self, v: &Value) {
        send_text(&mut self.0, v.to_string().as_bytes()).await;
    }

    /// The next message that isn't a beat; answers pings, as a browser does by itself. `None`: nothing came in
    /// `wait`, or the line is closed.
    async fn next(&mut self, wait: Duration) -> Option<Value> {
        let end = tokio::time::Instant::now() + wait;
        loop {
            let (op, b) = tokio::time::timeout_at(end, read_frame(&mut self.0)).await.ok()??;
            match op {
                1 => {
                    let v: Value = serde_json::from_slice(&b).unwrap();
                    if v != json!({"beat": 1}) {
                        return Some(v);
                    }
                }
                8 => return None,
                9 => {
                    use tokio::io::AsyncWriteExt as _;
                    let _ = self.0.write_all(&[0x8a, 0x80, 0, 0, 0, 0]).await;
                }
                _ => {}
            }
        }
    }

    /// Reads until the people told are `want` ("name what", with "typing").
    async fn hears(&mut self, want: &[&str]) {
        let mut last = None;
        while let Some(v) = self.next(LONG).await {
            let now = words(&v);
            if now == want {
                return;
            }
            last = Some(v);
        }
        panic!("last told {last:?}, never {want:?}");
    }

    /// Whether the server closes the line, having said nothing more.
    async fn closed(&mut self) -> bool {
        let end = tokio::time::Instant::now() + LONG;
        loop {
            match tokio::time::timeout_at(end, read_frame(&mut self.0)).await {
                Err(_) => return false,
                Ok(None | Some((8, _))) => return true,
                Ok(Some((1, b))) if b != br#"{"beat":1}"# => panic!("told more: {}", String::from_utf8_lossy(&b)),
                Ok(Some(_)) => {}
            }
        }
    }
}

fn words(v: &Value) -> Vec<String> {
    let of = |p: &Value| {
        let s = |k: &str| p[k].as_str().unwrap().to_string();
        format!("{} {}{}", s("name"), s("can"), if p["typing"] == json!(true) { " typing" } else { "" })
    };
    v["people"].as_array().unwrap_or_else(|| panic!("not a list of people: {v}")).iter().map(of).collect()
}

fn no_access() -> Option<Value> {
    Some(json!({"no_access": true}))
}

#[tokio::test]
async fn everybody_else_is_told_once_sorted_by_name_and_what_they_may_do() {
    let w = world().await;
    let mut ben = w.page("ben", "b1").await;
    assert_eq!(ben.next(LONG).await, Some(json!({"people": []})), "alone");
    // (Not in the order of their names.)
    let mut vic = w.page("vic", "v1").await;
    vic.hears(&["ben edit"]).await;
    let mut ben_two = w.page("ben", "b2").await;
    ben_two.hears(&["vic view"]).await;
    let mut cam = w.page("cam", "c1").await;
    cam.hears(&["ben edit", "vic view"]).await;
    let mut ada = w.page("ada", "a1").await;
    let v = ada.next(LONG).await.unwrap();
    assert_eq!(words(&v), ["ben edit", "cam comment", "vic view"], "ben's two pages are one person");
    let ben_now = crate::live_drives_tests::user(&w.app, "ben");
    assert_eq!(v["people"][0], json!({"username": "ben", "name": "ben", "colour": ben_now.colour, "can": "edit", "typing": false}));
    ben.hears(&["ada edit", "cam comment", "vic view"]).await;
    // One of ben's pages goes: he is still here. Then the other.
    drop(ben_two);
    drop(vic);
    ada.hears(&["ben edit", "cam comment"]).await;
    drop(ben);
    ada.hears(&["cam comment"]).await;
}

#[tokio::test]
async fn typing_is_told_only_of_who_may_edit_and_ends_by_itself() {
    let w = world().await;
    let (mut ada, mut ben) = (w.page("ada", "a1").await, w.page("ben", "b1").await);
    let (mut cam, mut vic) = (w.page("cam", "c1").await, w.page("vic", "v1").await);
    vic.hears(&["ada edit", "ben edit", "cam comment"]).await;
    cam.say(&json!({"typing": true})).await;
    vic.say(&json!({"typing": true})).await;
    ben.say(&json!({"typing": true})).await;
    ada.hears(&["ben edit typing", "cam comment", "vic view"]).await;
    // Nothing more is said: it ends without a word from ben.
    ada.hears(&["ben edit", "cam comment", "vic view"]).await;
    // Not even an old "typing" stays when he may only view.
    ben.say(&json!({"typing": true})).await;
    ada.hears(&["ben edit typing", "cam comment", "vic view"]).await;
    w.share(json!({"ben": "view"})).await;
    ada.hears(&["ben view", "cam comment", "vic view"]).await;
    ben.say(&json!({"typing": true})).await;
    assert_eq!(ada.next(Duration::from_millis(500)).await, None, "a viewer's page isn't believed");
}

#[tokio::test]
async fn who_loses_access_is_told_so_and_nothing_more_and_is_gone_for_the_others() {
    let w = world().await;
    let (mut ada, mut ben) = (w.page("ada", "a1").await, w.page("ben", "b1").await);
    ada.hears(&["ben edit"]).await;
    ben.hears(&["ada edit"]).await;
    w.share(json!({"ben": "remove"})).await;
    // The request is answered: whatever happens from here on is not for ben.
    let mut dee = w.page("dee", "d1").await;
    dee.hears(&["ada edit"]).await;
    ada.say(&json!({"typing": true})).await;
    assert_eq!(ben.next(LONG).await, no_access());
    assert!(ben.closed().await);
    ada.hears(&["dee edit"]).await;
    // Signed out: closed, and gone.
    let cookie = w.cookie("dee");
    let mut other = Page::open(&w.app, &cookie, json!({"here": 1, "file": w.file, "page": "d2", "as": "dee"})).await;
    other.hears(&["ada edit typing"]).await;
    drop(dee);
    assert_eq!(post(&w.app, &w.ip, "/api/logout", &cookie, Value::Null).await.status, 200);
    assert!(other.closed().await);
    ada.hears(&[]).await;
    // The file in the Bin: there is nothing to be here for.
    let r = send(&w.app, &w.ip, "DELETE", &format!("/api/files/{}", w.file), &w.boss, &[], vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(ada.next(LONG).await, no_access());
    assert!(ada.closed().await);
}

#[tokio::test]
async fn a_file_taken_away_by_hand_ends_it_and_a_record_that_cannot_be_read_does_not() {
    let w = world().await;
    let (mut ada, mut ben) = (w.page("ada", "a1").await, w.page("ben", "b1").await);
    ben.hears(&["ada edit"]).await;
    ada.hears(&["ben edit"]).await;
    // Sharing may have changed, and its record can't be read: nobody can tell, so nothing is said to or of anybody.
    let record = w.app.store.meta().join("sharing.json");
    store::UNKEPT.lock().unwrap().insert(record.clone());
    store::fail_read_anywhere(&record, usize::MAX);
    w.app.rooms.recheck_access();
    ben.say(&json!({"typing": true})).await;
    assert_eq!(ada.next(Duration::from_millis(1000)).await, None);
    assert!(!store::end_fail_anywhere(&record), "unreadable until here");
    ada.hears(&["ben edit typing"]).await;
    store::UNKEPT.lock().unwrap().remove(&record);
    let path = w.app.store.index().get(&w.file).cloned().unwrap();
    std::fs::remove_file(w.app.store.full(&path)).unwrap();
    while let Some(v) = ada.next(LONG).await {
        if Some(&v) == no_access().as_ref() {
            return;
        }
    }
    panic!("never told that the file is gone");
}

#[tokio::test]
async fn a_stranger_hears_the_same_for_a_real_file_and_a_made_up_one() {
    let w = world().await;
    let mut ada = w.page("ada", "a1").await;
    ada.hears(&[]).await;
    let ask = |file: &str, who: &str| {
        let hello = json!({"here": 1, "file": file, "page": "x", "as": who});
        let (w, cookie) = (&w, w.cookie(who));
        async move {
            let mut p = Page::open(&w.app, &cookie, hello).await;
            let said = p.next(LONG).await;
            (said, p.closed().await)
        }
    };
    let made_up: String = w.file.chars().rev().collect();
    assert_eq!(ask(&w.file, "eve").await, (no_access(), true));
    assert_eq!(ask(&made_up, "eve").await, (no_access(), true));
    assert_eq!(ask(&made_up, "boss").await, (no_access(), true), "nothing to be here for, for the server's owner too");
    // A page of somebody else, and one of another version.
    let mut p = Page::open(&w.app, &w.cookie("ben"), json!({"here": 1, "file": w.file, "page": "x", "as": "ada"})).await;
    assert_eq!(p.next(LONG).await, Some(json!({"other_person": true})));
    let mut p = Page::open(&w.app, &w.cookie("ben"), json!({"here": 2, "file": w.file, "page": "x", "as": "ben"})).await;
    assert_eq!(p.next(LONG).await, Some(json!({"old": true})));
    assert_eq!(ada.next(Duration::from_millis(500)).await, None, "nobody came");
}

/// Somebody with the public link: not on the line, whoever they say they are, and what they do is not told either.
#[tokio::test]
async fn a_visitor_with_a_public_link_is_told_nothing_and_of_nobody() {
    let w = world().await;
    let r = post(&w.app, &w.ip, &format!("/api/files/{}/sharing", w.file), &w.boss, json!({"public": {"on": true}})).await;
    let token = r.json["public"]["token"].as_str().unwrap().to_string();
    let (mut ada, mut ben) = (w.page("ada", "a1").await, w.page("ben", "b1").await);
    ada.hears(&["ben edit"]).await;
    ben.hears(&["ada edit"]).await;
    let gets = async |what: &str| send(&w.app, &w.ip, "GET", &format!("/api/public/{token}{what}"), "", &[], vec![]).await;
    let shape = |g: Got| (g.status, g.bytes);
    let before = (shape(gets("").await), shape(gets("/view").await));
    ben.say(&json!({"typing": true})).await;
    ada.hears(&["ben edit typing"]).await;
    assert_eq!((shape(gets("").await), shape(gets("/view").await)), before, "the same as while nobody typed");
    for bytes in [&before.0.1, &before.1.1] {
        let said = String::from_utf8_lossy(bytes);
        assert!(!said.contains("\"ada\"") && !said.contains("\"ben\"") && !said.contains("typing"), "{said}");
    }
    for cookie in [String::new(), format!("starsheets_session={token}"), format!("token={token}")] {
        let (head, _) = socket(&w.app, "/api/here", &cookie, "").await;
        assert!(head.starts_with("HTTP/1.1 401"), "{head}");
    }
    // Signed in, but the file is theirs only by the public link: a stranger.
    let mut eve = w.page("eve", "e1").await;
    assert_eq!(eve.next(LONG).await, no_access());
    assert!(eve.closed().await);
    ada.hears(&["ben edit"]).await;
    assert_eq!(ada.next(Duration::from_millis(500)).await, None, "the visitor is told to nobody");
}

/// The same page back on another connection takes its place: nobody sees it twice, or as somebody else.
#[tokio::test]
async fn a_page_that_comes_back_is_the_same_one_also_without_sign_in() {
    let app = an_app(false);
    let r = send(&app, "10.0.0.1", "POST", "/api/files?name=Plan.csv&as_is=1", "", &[], b"a,1\n".to_vec()).await;
    let file = r.json["id"].as_str().unwrap().to_string();
    let page = |page: &'static str| Page::open(&app, "", json!({"here": 1, "file": file, "page": page, "as": ""}));
    let mut one = page("p1").await;
    one.hears(&[]).await;
    let mut two = page("p2").await;
    two.hears(&["Guest 1 edit"]).await;
    one.hears(&["Guest 2 edit"]).await;
    let mut again = page("p1").await;
    again.hears(&["Guest 2 edit"]).await;
    assert!(one.closed().await, "the old connection of that page is over");
    assert_eq!(two.next(Duration::from_millis(500)).await, None, "nothing changed for the others");
    let mut three = page("p3").await;
    three.hears(&["Guest 1 edit", "Guest 2 edit"]).await;
}

#[tokio::test]
async fn a_page_that_answers_nothing_any_more_is_gone() {
    let w = world().await;
    let mut ada = w.page("ada", "a1").await;
    ada.hears(&[]).await;
    // ben's laptop is closed: the connection stands, and answers no ping.
    let _ben = w.page("ben", "b1").await;
    ada.hears(&["ben edit"]).await;
    ada.hears(&[]).await;
}

/// A network folder that hangs holds up nobody: not the store, and not who is here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_that_hangs_holds_up_nothing() {
    let w = world().await;
    let mut ada = w.page("ada", "a1").await;
    ada.hears(&[]).await;
    let root = w.app.store.root.clone();
    // (Without the time limit, so that whoever waits for it waits for good.)
    store::GIVE_UP_WHEN_TOLD.lock().unwrap().insert(root.clone());
    store::HANGING.lock().unwrap().insert(root.clone());
    let end = tokio::time::Instant::now() + LONG;
    while !store::HANG_ENTERED.lock().unwrap().contains(&root) {
        assert!(tokio::time::Instant::now() < end, "nobody looked whether the file is there");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let lock = w.app.lock;
    assert!(tokio::task::spawn_blocking(move || store::lock_comes(lock)).await.unwrap(), "the store is held while the share hangs");
    let mut ben = w.page("ben", "b1").await;
    ben.hears(&["ada edit"]).await;
    ada.hears(&["ben edit"]).await;
    w.share(json!({"ben": "remove"})).await;
    assert_eq!(ben.next(LONG).await, no_access());
    ada.hears(&[]).await;
    store::GIVE_UP_WHEN_TOLD.lock().unwrap().remove(&root);
    store::HANGING.lock().unwrap().remove(&root);
}
