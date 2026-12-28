//! Card 701: a whole folder goes up over a connection that breaks. Every file is there once, every
//! folder is made once, and the bar says what it waits for.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::json;

use super::driver::{Driver, FakeServer, Reply, Req};
use crate::store::{Method, PickedFile};

/// What a server that knows its tokens made: (token, "folder/name").
type Made = Rc<RefCell<Vec<(String, String)>>>;

/// Makes the thing asked for, once per token and path (as the real server). `lose` says, by the number of the request, whether its
/// answer is lost (the thing is made all the same).
fn making(s: &FakeServer, path: &str, parent: &'static str, lose: impl Fn(usize) -> bool + 'static) -> Made {
    let made = Made::default();
    let (m, n) = (made.clone(), Cell::new(0));
    s.on_fn(Method::Post, path, move |r: &Req| {
        n.set(n.get() + 1);
        let q = |k: &str| r.query(k).unwrap_or_default().replace("%2F", "/");
        let (token, path) = (q("once"), format!("{}/{}", q(parent), q("name")));
        if token.is_empty() || !m.borrow().contains(&(token.clone(), path.clone())) {
            m.borrow_mut().push((token, path.clone()));
        }
        if lose(n.get()) { Reply::Fail("no connection".into()) } else { Reply::Json(201, json!({"id": "f1", "path": path})) }
    });
    made
}

fn server() -> Rc<FakeServer> {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [], "folders": ["ada"], "folder_info": {"ada": {"id": "ada", "owner": "ada", "role": "owner", "shared": false, "starred": false}},
            "admin": false, "space": "ada", "people": [], "moving": {}, "extra_folders": [], "shared": {"roles": {}, "folders": [], "files": []}}),
    );
    s.on(Method::Get, "api/files/uploads", json!({"uploads": []}));
    s
}

/// 100 files in the folders P, P/0 .. P/3.
fn pick_100(d: &mut Driver) {
    let ctx = d.h.ctx.clone();
    d.home().upload_folder_to(&ctx, "ada");
    let files = (0..100u8).map(|i| {
        let dir = if i % 5 == 4 { "P".to_string() } else { format!("P/{}", i % 5) };
        PickedFile::here(format!("{dir}/f{i:02}.txt"), Some(vec![i; 9]), 7)
    });
    d.server.picker.borrow().as_ref().expect("a file picker is open")(files.collect());
    d.frames(4);
}

fn paths(m: &Made) -> Vec<String> {
    let mut v: Vec<String> = m.borrow().iter().map(|(_, p)| p.clone()).collect();
    v.sort();
    v
}

fn all_there_once(files: &Made, folders: &Made) {
    let mut want: Vec<String> =
        (0..100).map(|i| if i % 5 == 4 { format!("ada/P/f{i:02}.txt") } else { format!("ada/P/{}/f{i:02}.txt", i % 5) }).collect();
    want.sort();
    assert_eq!(paths(files), want);
    assert_eq!(paths(folders), ["ada/P", "ada/P/0", "ada/P/1", "ada/P/2", "ada/P/3"]);
}

#[test]
fn a_hundred_files_wait_out_an_outage() {
    let s = server();
    let (files, folders) = (making(&s, "api/files", "folder", |_| false), making(&s, "api/folders", "path", |_| false));
    let mut d = Driver::at_folder(&s, "ada");
    s.set_down();
    pick_100(&mut d);
    for t in 1..10 {
        d.at_time(f64::from(t) * 20.0);
    }
    d.expect_text("Uploading 0 of 100 · waiting for the connection, goes on by itself");
    assert!(d.home().holds_work());
    assert!(s.writes().len() < 5, "nothing is sent into the void: {}", s.writes().len());
    s.set_up();
    d.clock_to(400.0);
    d.frames(300);
    d.idle("everything is up");
    all_there_once(&files, &folders);
    d.expect_text("Uploaded 100 of 100");
}

/// Every seventh answer is lost, though the server did what was asked.
#[test]
fn a_hundred_files_over_a_bad_connection_are_there_once() {
    let s = server();
    let files = making(&s, "api/files", "folder", |n| n % 7 == 3);
    let folders = making(&s, "api/folders", "path", |n| n % 2 == 1);
    let mut d = Driver::at_folder(&s, "ada");
    pick_100(&mut d);
    d.frames(1500);
    d.expect_text("Uploaded 100 of 100");
    all_there_once(&files, &folders);
}

#[test]
fn an_ended_sign_in_is_said_and_no_folder_is_given_up() {
    let s = server();
    s.on_fn(Method::Post, "api/folders", |_| Reply::Json(401, json!({"error": "sign in"})));
    let mut d = Driver::at_folder(&s, "ada");
    pick_100(&mut d);
    d.frames(100);
    d.expect_text("Uploading 0 of 100 · sign in to go on");
    let (files, folders) = (making(&s, "api/files", "folder", |_| false), making(&s, "api/folders", "path", |_| false));
    d.home_mut().uploads.signed_in(1);
    d.frames(200);
    all_there_once(&files, &folders);
    d.expect_text("Uploaded 100 of 100");
}

/// Only the request for one folder never gets an answer: its files are named, the others go up.
#[test]
fn a_folder_whose_answer_never_comes_is_named_in_the_end() {
    let s = server();
    let files = making(&s, "api/files", "folder", |_| false);
    s.on_fn(Method::Post, "api/folders", |r| {
        let name = r.query("name").unwrap_or_default();
        if name == "0" {
            Reply::Json(502, json!({}))
        } else {
            Reply::Json(201, json!({"path": if name == "P" { "ada/P".into() } else { format!("ada/P/{name}") }}))
        }
    });
    let mut d = Driver::at_folder(&s, "ada");
    pick_100(&mut d);
    d.frames(1500);
    d.expect_text("Uploaded 80 of 100 · 20 left out");
    d.expect_text("the folder P/0 couldn't be made: the server answered 502");
    assert_eq!(files.borrow().len(), 80);
}

/// The answer about P/b is lost, and before it is asked for again a file of P/a is read, whose turn is
/// first. Each folder keeps the token it was first asked for with: a second "b" would hold b's files.
#[test]
fn a_folder_asked_for_again_after_another_one_is_made_once() {
    let s = server();
    let (files, folders) = (making(&s, "api/files", "folder", |_| false), making(&s, "api/folders", "path", |n| n == 2));
    let mut d = Driver::at_folder(&s, "ada");
    let ctx = d.h.ctx.clone();
    d.home().upload_folder_to(&ctx, "ada");
    let late: Rc<RefCell<Option<crate::store::GotRead>>> = Rc::default();
    let l = late.clone();
    let slow = PickedFile::new("P/a/slow.txt".into(), 4, 7, Box::new(move |got| *l.borrow_mut() = Some(got)));
    d.server.picker.borrow().as_ref().expect("a file picker is open")(vec![slow, PickedFile::here("P/b/quick.txt".into(), Some(vec![1; 4]), 7)]);
    for _ in 0..200 {
        if folders.borrow().len() < 2 {
            d.frames(1);
        }
    }
    assert_eq!(paths(&folders), ["ada/P", "ada/P/b"]);
    late.borrow_mut().take().expect("the slow file is being read")(Some(vec![2; 4]));
    d.frames(600);
    assert_eq!(paths(&folders), ["ada/P", "ada/P/a", "ada/P/b"]);
    assert_eq!(paths(&files), ["ada/P/a/slow.txt", "ada/P/b/quick.txt"]);
    d.expect_text("Uploaded 2 of 2");
}

/// A Wi-Fi sign-in page answers everything: no folder is given up and nothing is called saved.
#[test]
fn a_sign_in_page_of_the_wifi_leaves_no_folder_out() {
    let s = server();
    let page = |s: &FakeServer| {
        for (m, path) in [(Method::Get, "api/files/uploads"), (Method::Post, "api/folders"), (Method::Post, "api/files")] {
            s.on_fn(m, path, |_| Reply::Bytes(200, b"<html>Welcome to our hotel</html>".to_vec()));
        }
    };
    page(&s);
    let mut d = Driver::at_folder(&s, "ada");
    pick_100(&mut d);
    d.frames(600);
    d.expect_text("Uploading 0 of 100 · waiting for the connection, goes on by itself");
    s.on(Method::Get, "api/files/uploads", json!({"uploads": []}));
    let (files, folders) = (making(&s, "api/files", "folder", |_| false), making(&s, "api/folders", "path", |_| false));
    d.frames(1500);
    all_there_once(&files, &folders);
    d.expect_text("Uploaded 100 of 100");
}
