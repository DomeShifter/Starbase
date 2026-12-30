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

fn busy(d: &Driver) -> bool {
    d.home().photos.alb.share.dialog.as_ref().is_some_and(|x| x.busy)
}

/// Another Photos request that fails while the window saves is not the save's answer.
#[test]
fn kittest_only_its_own_request_ends_an_album_share_windows_save() {
    let (s, mut d) = world();
    s.on_fn(Method::Post, "api/photos/albums/ann/t1/members", |_| Reply::Hold);
    s.on_fn(Method::Post, "api/photos/albums/ann/t2/star", |_| Reply::Json(500, json!({"error": "the other one"})));
    d.home_mut().photos.alb.share.dialog.as_mut().unwrap().link = None;
    d.frames(2);
    d.click("Save");
    d.frames(4);
    assert!(busy(&d), "control: it is saving");
    let ctx = d.h.ctx.clone();
    let (store, inbox) = (d.home().store.clone(), d.home().photos.library_inbox.clone());
    super::super::albums::post(&ctx, &store, &inbox, "api/photos/albums/ann/t2/star", json!({}));
    d.frames(6);
    assert_eq!(d.home().photos.error.as_deref(), Some("the other one"), "control: that answer came");
    assert!(busy(&d), "still saving");
    assert_eq!(state(&d)["error"], Value::Null);
    s.answer_held("api/photos/albums/ann/t1/members", |_| Reply::Json(500, json!({"error": "couldn't save the album"})));
    d.frames(6);
    assert_eq!((busy(&d), &state(&d)["error"]), (false, &json!("couldn't save the album")));
}

/// The window was closed while it saved and opened again: the first save's answer, good or bad,
/// is not the second window's. One home screen a test (see page_keys_tests.rs `start`).
fn late_answer(code: u16, body: Value) -> Driver {
    let (s, mut d) = world();
    s.on_fn(Method::Post, "api/photos/albums/ann/t1/members", |_| Reply::Hold);
    d.home_mut().photos.alb.share.dialog.as_mut().unwrap().link = None;
    d.frames(2);
    d.click("Save");
    d.frames(4);
    let ctx = d.h.ctx.clone();
    let c = Card { id: "t1".into(), name: "Trip".into(), owner: "ann".into(), ..Card::default() };
    let (store, inbox) = (d.home().store.clone(), d.home().photos.library_inbox.clone());
    d.home_mut().photos.alb.share.close();
    d.home_mut().photos.alb.share.open(&ctx, &store, &inbox, &c);
    d.frames(6);
    assert_eq!(s.answer_held("api/photos/albums/ann/t1/members", |_| Reply::Json(code, body.clone())), 1);
    d.frames(6);
    assert_eq!((&state(&d)["open"], &state(&d)["error"]), (&json!(true), &Value::Null), "{code}");
    d
}

#[test]
fn kittest_an_album_share_windows_late_save_stays_out_of_the_next_window() {
    late_answer(200, json!({}));
}

#[test]
fn kittest_an_album_share_windows_late_failure_stays_out_of_the_next_window() {
    let d = late_answer(500, json!({"error": "couldn't save the album"}));
    assert_eq!(d.home().photos.error.as_deref(), Some("couldn't save the album"), "it is still said, on the page");
}

/// `url` was asked by an earlier opening and answers only now; the window open now couldn't get it.
fn late_load(url: &str, answer: Value) {
    let (s, mut d) = world();
    let c = || Card { id: "t1".into(), name: "Trip".into(), owner: "ann".into(), ..Card::default() };
    let open = |d: &mut Driver| {
        let ctx = d.h.ctx.clone();
        let (store, inbox) = (d.home().store.clone(), d.home().photos.library_inbox.clone());
        d.home_mut().photos.alb.share.open(&ctx, &store, &inbox, &c());
        d.frames(6);
    };
    s.on_fn(Method::Get, url, |_| Reply::Hold);
    open(&mut d);
    assert_eq!(state(&d)["loaded"], json!(false), "control: it waits");
    d.home_mut().photos.alb.share.close();
    s.on_fn(Method::Get, url, |_| Reply::Json(500, json!({"error": "couldn't read it"})));
    open(&mut d);
    assert_eq!(state(&d)["error"], json!("couldn't read it"), "control");
    assert!(s.answer_held(url, |_| Reply::Json(200, answer.clone())) >= 1, "control: the first one's answer");
    d.frames(6);
    assert_eq!(state(&d)["loaded"], json!(false), "an older answer never fills the window: {}", state(&d));
}

#[test]
fn kittest_an_album_share_windows_late_members_stay_out_of_the_next_window() {
    let members = json!([{"username": "ann", "name": "Ann", "role": "manager"}]);
    late_load("api/photos/albums/ann/t1", json!({"id": "t1", "owner": "ann", "name": "Trip", "role": "manager", "link": true, "members": members}));
}

#[test]
fn kittest_an_album_share_windows_late_accounts_stay_out_of_the_next_window() {
    late_load("api/users", json!([{"username": "ann", "name": "Ann", "colour": ""}]));
}

const NOTE: &str = "In this album, 2 pictures you added show only to some people.";

/// What the server says about the album's pictures comes with "saved", in Photos' own
/// note: no message without an end may lie over the next one.
#[test]
fn kittest_sharing_an_album_shows_what_the_server_says_about_its_pictures() {
    let (s, mut d) = world();
    s.on(Method::Post, "api/photos/albums/ann/t1/members", json!({"note": NOTE}));
    d.home_mut().photos.alb.share.dialog.as_mut().unwrap().add("cat");
    d.frames(2);
    d.click("Save");
    d.frames(6);
    assert_eq!(state(&d)["open"], json!(false));
    let ctx = d.h.ctx.clone();
    assert!(starbase_design::ui::message_bar::current(&ctx).is_none(), "nothing lies over Photos' note");
    let note = d.home().photos.pick.note.clone().expect("a note");
    let left = note.left(&ctx);
    assert!(note.text.ends_with(&format!(". {NOTE}")) && left > 8.0 && left < 20.0, "{left} {note:?}");
    d.home_mut().photos.say(&ctx, "Added 1 to Summer".into(), None);
    d.frames(2);
    d.expect_text("Added 1 to Summer");
    d.expect_no_text(NOTE);
}

/// The album's page has that line too, and none for whoever the server tells nothing.
#[test]
fn kittest_an_albums_page_shows_what_the_server_says_about_its_pictures() {
    let (s, mut d) = world();
    d.home_mut().photos.alb.share.close();
    let album =
        |note: Value| json!({"id": "t1", "owner": "ann", "name": "Trip", "role": "editor", "photos": [], "waiting": 0, "members": [], "note": note});
    let open = |d: &mut Driver| {
        let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
        let c = Card { id: "t1".into(), name: "Trip".into(), owner: "ann".into(), owner_name: "Ann".into(), ..Card::default() };
        d.home_mut().photos.alb.tab = super::super::albums::Tab::Albums;
        d.home_mut().photos.open_card(&ctx, &store, c);
        d.frames(6);
    };
    s.on(Method::Get, "api/photos/albums/ann/t1", album(json!(NOTE)));
    open(&mut d);
    d.expect_text(NOTE);
    s.on(Method::Get, "api/photos/albums/ann/t1", album(Value::Null));
    open(&mut d);
    d.expect_text("Shared by Ann");
    d.expect_no_text(NOTE);
}

/// What somebody picks in the window.
type Pick = fn(&mut starbase_design::ui::share_dialog::ShareDialog);

/// Card 349: a network's sign-in page answers the Save. Somebody taken out still has the album then: never "saved".
#[test]
fn s349j_an_album_share_a_page_answered_is_not_called_saved() {
    let picks: [(&str, Pick); 3] =
        [("removed", |x| x.set("bob", None)), ("another role", |x| x.set("bob", Some(Role::Editor))), ("link off", |x| x.link = None)];
    for (what, pick) in picks {
        // One home screen a thread: a second one in the same starts in the dark look Photos left, before its fonts.
        std::thread::spawn(move || {
            let (s, mut d) = world();
            s.on_fn(Method::Post, "api/photos/albums/ann/t1/members", |_| Reply::Bytes(200, b"<html>Sign in</html>".to_vec()));
            pick(d.home_mut().photos.alb.share.dialog.as_mut().unwrap());
            d.frames(2);
            d.click("Save");
            d.frames(6);
            assert_eq!(state(&d)["open"], json!(true), "{what}: the window stays");
            let e = state(&d)["error"].as_str().unwrap_or_default().to_string();
            assert!(e.starts_with("Not saved: something other than Starbase answered"), "{what}: {e}");
            d.expect_no_text("Sharing saved");
            // Signed in to the network: the same Save again.
            s.on(Method::Post, "api/photos/albums/ann/t1/members", json!({}));
            d.click("Save");
            d.frames(6);
            assert_eq!(state(&d)["open"], json!(false), "{what}");
            let sent = saves(&s);
            assert!(sent.len() == 2 && sent[0] == sent[1], "{what}: {sent:?}");
        })
        .join()
        .unwrap();
    }
}
