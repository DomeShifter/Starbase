//! Card 550: an album's Share window says "saved" only for what the server kept. Its people and its
//! link go in one request; a failure keeps the window open with the choices in it.

use std::rc::Rc;

use serde_json::{Value, json};
use starbase_design::Role;

use super::super::albums::Card;
use crate::home::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

fn world() -> (Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    let person = |u: &str, n: &str| json!({"username": u, "name": n, "colour": ""});
    s.on(Method::Get, "api/photos", json!({"enabled": true, "role": "owner", "photos": [], "waiting": 0}));
    s.on(Method::Get, "api/users", json!([person("ann", "Ann"), person("bob", "Bob"), person("cat", "Cat")]));
    s.on(
        Method::Get,
        "api/photos/albums/ann/t1",
        json!({"id": "t1", "owner": "ann", "name": "Trip", "role": "manager", "link": true, "photos": [], "waiting": 0, "members": [
            {"username": "ann", "name": "Ann", "role": "manager"}, {"username": "bob", "name": "Bob", "role": "viewer"}]}),
    );
    let mut d = Driver::photos(&s);
    let ctx = d.h.ctx.clone();
    let home = d.home_mut();
    let c = Card { id: "t1".into(), name: "Trip".into(), owner: "ann".into(), ..Card::default() };
    let (store, inbox) = (home.store.clone(), home.photos.library_inbox.clone());
    home.photos.alb.share.open(&ctx, &store, &inbox, &c);
    d.frames(6);
    assert_eq!(state(&d)["loaded"], json!(true), "control: the window has the album");
    (s, d)
}

fn state(d: &Driver) -> Value {
    d.home().photos.alb.share.test_state()
}

fn saves(s: &FakeServer) -> Vec<Value> {
    s.writes()
        .into_iter()
        .filter(|r| r.url.contains("/albums/ann/t1/"))
        .map(|r| serde_json::from_slice(&r.body.unwrap_or_default()).unwrap())
        .collect()
}

#[test]
fn kittest_an_album_link_that_didnt_go_off_is_never_called_saved() {
    let (s, mut d) = world();
    // The server can't keep the link's change, whichever address it comes to.
    s.on_fn(Method::Post, "api/photos/albums/ann/t1/*", |r| {
        let link = r.body.as_ref().is_some_and(|b| String::from_utf8_lossy(b).contains("\"link\""));
        if link { Reply::Json(500, json!({"error": "couldn't save the album"})) } else { Reply::Json(200, json!({})) }
    });
    d.home_mut().photos.alb.share.dialog.as_mut().unwrap().link = None;
    d.frames(2);
    d.click("Save");
    d.frames(6);
    assert_eq!((&state(&d)["open"], &state(&d)["error"]), (&json!(true), &json!("couldn't save the album")), "{}", state(&d));
    d.expect_no_text("Sharing saved");
    // Tried again, with the choice still in the window: now it is kept.
    s.on(Method::Post, "api/photos/albums/ann/t1/members", json!({}));
    d.click("Save");
    d.frames(6);
    assert_eq!(state(&d)["open"], json!(false));
    assert_eq!(saves(&s), [json!({"people": {}, "link": false}), json!({"people": {}, "link": false})]);
}

/// Only what was changed here is sent: somebody another Manager added or removed since the window
/// opened is not touched, nor is the link.
#[test]
fn kittest_an_albums_share_window_sends_only_what_was_changed_in_it() {
    let (s, mut d) = world();
    s.on(Method::Post, "api/photos/albums/ann/t1/members", json!({}));
    let share = d.home_mut().photos.alb.share.dialog.as_mut().unwrap();
    share.add("cat");
    share.set("cat", Some(Role::Editor));
    d.frames(2);
    d.click("Save");
    d.frames(6);
    assert_eq!(saves(&s), [json!({"people": {"cat": "editor"}})]);
    assert_eq!(state(&d)["open"], json!(false));
}
