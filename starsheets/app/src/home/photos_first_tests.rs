//! Card 312 S5b: a Photos start asks `api/home-start` (the list's start fields, no tree) first and
//! opens Photos from it, so the first Photos request goes out before the whole file list answers.
//! The list still comes for Drive and changes nothing Photos already has. A Drive start is as before.
//! Answers are the real server's: `/api/home-start` for a person with no saved library choice is
//! `{"admin":false,"space":"ada"}` (home_start_tests.rs pins it equal to /api/files' fields).

use serde_json::json;

use super::View;
use super::driver::{Driver, FakeServer, Reply};
use crate::store::{Method, Store};

fn start() -> serde_json::Value {
    json!({"admin": false, "space": "ada"})
}

/// The file list the server gives ada (her own folder, one picture), with the same start fields.
fn list() -> serde_json::Value {
    json!({
        "files": [{"id": "p1", "name": "Beach.jpg", "folder": "ada", "size": 10, "modified": 1, "owner": "ada", "role": "owner", "version": "1-1"}],
        "folders": ["ada"], "folder_info": {}, "admin": false, "space": "ada",
        "shared": {"roles": {}, "folders": [], "files": []}, "people": [], "moving": {}, "extra_folders": [],
    })
}

/// A server where `app` is the app in the address, Photos was on in this tab, and the file list
/// is held until the test answers it.
fn server(app: &str) -> std::rc::Rc<FakeServer> {
    let s = FakeServer::new();
    s.with_photos(true);
    s.with_start_app(app);
    s.set_setting("starsheets_home_photos", "1");
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    s
}

fn photo_asks(s: &FakeServer) -> usize {
    s.sent(Method::Get, "api/photos*").len()
}

/// Card 312 S5b Done when: on a Photos start the first Photos request goes out before the file
/// list's reply arrives; the list, when it comes, starts nothing in Photos again.
#[test]
fn kittest_photos_start_asks_photos_before_the_file_list_answers() {
    let s = server("photos");
    // Answered after the first frame, as over a network (the harness's first frame has no fonts yet).
    s.on_fn(Method::Get, "api/home-start", |_| Reply::Hold);
    let mut d = Driver::new(&s);
    d.frames(1);
    assert_eq!(s.answer_held("api/home-start", |_| Reply::Json(200, start())), 1, "home-start was asked at start");
    d.frames(4);
    let paths: Vec<String> = s.requests().iter().map(|r| r.path().to_string()).collect();
    let at = |p: &str| paths.iter().position(|x| x == p);
    assert!(at("api/home-start").is_some_and(|i| at("api/files").is_some_and(|f| i < f)), "home-start asked first: {paths:?}");
    let asked = photo_asks(&s);
    assert!(asked >= 1, "Photos asked while the list is still held: {paths:?}");
    assert_eq!(d.home().space, "ada");
    assert_eq!(d.home().view, Some(View::Mine("ada".into())));
    assert!(d.home().open_app.is_none(), "the asked app was applied");
    assert!(d.home().files.is_empty(), "positive control: the list really is still held");

    assert_eq!(s.answer_held("api/files", |_| Reply::Json(200, list())), 1, "the list was held");
    d.frames(4);
    assert!(d.home().files.iter().any(|f| f.name == "Beach.jpg"), "Drive's list came");
    assert_eq!(photo_asks(&s), asked, "the list started nothing in Photos again");
    assert_eq!(d.home().view, Some(View::Mine("ada".into())));
}

/// A Drive start (or no app in the address) asks no `api/home-start`: nothing changes there.
#[test]
fn kittest_drive_start_asks_no_home_start() {
    for app in ["drive", ""] {
        let s = server(app);
        let mut d = Driver::new(&s);
        d.frames(4);
        assert!(!s.sent(Method::Get, "api/files").is_empty(), "{app:?}: positive control, the list was asked");
        assert!(s.sent(Method::Get, "api/home-start").is_empty(), "{app:?}");
    }
}

/// An answer that names no space (an older server's 404, no sign-in) changes nothing: Photos
/// waits for the file list as before, then starts from it.
#[test]
fn kittest_photos_start_without_an_answer_waits_for_the_list() {
    for answer in [Reply::Json(404, json!({"error": "not found"})), Reply::Json(200, json!({}))] {
        let s = server("photos");
        let a = std::cell::RefCell::new(Some(answer));
        s.on_fn(Method::Get, "api/home-start", move |_| a.borrow_mut().take().unwrap_or(Reply::Json(200, json!({}))));
        let mut d = Driver::new(&s);
        d.frames(4);
        assert_eq!(s.sent(Method::Get, "api/home-start").len(), 1, "positive control: it was asked");
        assert_eq!(photo_asks(&s), 0, "nothing in Photos before the list");
        assert!(d.home().view.is_none());
        assert_eq!(s.answer_held("api/files", |_| Reply::Json(200, list())), 1);
        d.frames(4);
        assert!(photo_asks(&s) >= 1, "Photos starts from the list");
        assert!(d.home().error.is_none(), "no red error for the start answer: {:?}", d.home().error);
    }
}

/// A start answer that comes after the list (a slow one) is dropped: the list's fields count.
#[test]
fn kittest_a_late_home_start_after_the_list_changes_nothing() {
    let s = server("photos");
    s.on_fn(Method::Get, "api/home-start", |_| Reply::Hold);
    let mut d = Driver::new(&s);
    d.frames(2);
    assert_eq!(s.answer_held("api/files", |_| Reply::Json(200, list())), 1);
    d.frames(3);
    assert_eq!(d.home().space, "ada", "positive control: the list's space");
    let asked = photo_asks(&s);
    assert!(asked >= 1);
    let zed = json!({"admin": true, "space": "zed", "photo_library": "zed/Pics"});
    assert_eq!(s.answer_held("api/home-start", move |_| Reply::Json(200, zed.clone())), 1);
    d.frames(3);
    assert_eq!((d.home().space.as_str(), d.home().admin, d.home().photo_library.clone()), ("ada", false, None));
    assert_eq!(photo_asks(&s), asked, "Photos was not started again");
}
