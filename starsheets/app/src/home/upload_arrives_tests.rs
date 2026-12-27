//! Card 675: every file of an upload to Drive arrives, or the person is told which didn't and why.
//! The home screen runs against the shared driver's fake server, which logs what was saved where.

use std::rc::Rc;

use serde_json::json;

use super::driver::{Driver, FakeServer, Reply};
use super::{DropTo, Dropped, folder_upload};
use crate::store::{FileRead, Method, PickedFolder};

/// A Drive with the folders ada/A, ada/B (mine) and team/Look (I may only view it). A made folder
/// gets the path asked for; a file sent is saved.
fn server() -> Rc<FakeServer> {
    let s = FakeServer::new();
    let folders = [("ada", "owner"), ("ada/A", "owner"), ("ada/B", "owner"), ("team/Look", "viewer")];
    let info: serde_json::Map<_, _> =
        folders.iter().map(|(p, role)| (p.to_string(), json!({"id": p, "owner": "ada", "role": role, "shared": false, "starred": false}))).collect();
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [], "folders": folders.map(|f| f.0), "folder_info": info, "admin": false, "space": "ada", "people": [], "moving": {},
            "extra_folders": [], "shared": {"roles": {}, "folders": [], "files": []}}),
    );
    s.on_fn(Method::Post, "api/folders", |r| {
        let (parent, name) = (r.query("path").unwrap_or_default().replace("%2F", "/"), r.query("name").unwrap_or_default());
        Reply::Json(201, json!({"path": if parent.is_empty() { name } else { format!("{parent}/{name}") }}))
    });
    s.on(Method::Post, "api/files", json!({"id": "f1"}));
    s
}

/// What was sent to be saved: "folder/name", sorted.
fn saved(s: &FakeServer) -> Vec<String> {
    let part = |r: &super::driver::Req, k: &str| r.query(k).unwrap_or_default().replace("%2F", "/");
    let mut v: Vec<String> = s.sent(Method::Post, "api/files").iter().map(|r| format!("{}/{}", part(r, "folder"), part(r, "name"))).collect();
    v.sort();
    v
}

fn made(s: &FakeServer) -> Vec<String> {
    let part = |r: &super::driver::Req, k: &str| r.query(k).unwrap_or_default().replace("%2F", "/");
    s.sent(Method::Post, "api/folders").iter().map(|r| format!("{}/{}", part(r, "path"), part(r, "name"))).collect()
}

fn some(b: &[u8]) -> FileRead {
    Some(b.to_vec())
}

fn upload_folder(d: &mut Driver, base: &str, files: &[(&str, FileRead)]) {
    let files: PickedFolder = files.iter().map(|(n, b)| (n.to_string(), b.clone(), 7)).collect();
    let (store, inbox, ctx) = (d.home().store.clone(), d.home().inbox.clone(), d.h.ctx.clone());
    folder_upload::start(store, inbox, ctx, base.into(), files);
    d.frames(12);
}

fn dropped(d: &mut Driver, to: DropTo, name: &str, bytes: FileRead) {
    let ctx = d.h.ctx.clone();
    d.home_mut().take_drop(&ctx, Dropped { to, name: name.into(), bytes, modified: 7 });
    d.frames(8);
}

// ---- 1: a file the browser can't read

#[test]
fn a_picked_file_that_cant_be_read_is_counted_and_named() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    d.click("New");
    d.frames(1);
    d.click_last("Upload file");
    {
        let picker = s.picker.borrow();
        let got = picker.as_ref().expect("the file picker opened");
        got("fine.txt".into(), some(b"1"), 7);
        got("busy.docx".into(), None, 7);
    }
    d.frames(8);
    assert_eq!(saved(&s), ["ada/A/fine.txt"]);
    d.expect_text("Uploaded 1 of 2 · 1 left out");
    d.expect_text("couldn't be read by your browser");
    d.expect_text("busy.docx");
}

#[test]
fn a_folder_names_its_unreadable_files_by_their_path() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    upload_folder(&mut d, "ada/A", &[("Trip/fine.txt", some(b"1")), ("Trip/deep/busy.docx", None)]);
    assert_eq!(saved(&s), ["ada/A/Trip/fine.txt"]);
    d.expect_text("Uploaded 1 of 2 · 1 left out");
    d.expect_text("Trip/deep/busy.docx");
}

/// Nothing at all could be read: that is said too, and no bar pretends anything went.
#[test]
fn a_dropped_file_that_cant_be_read_is_named() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    dropped(&mut d, DropTo::Drive("ada/A".into()), "busy.docx", None);
    assert!(saved(&s).is_empty());
    d.expect_text("Uploaded 0 of 1 · 1 left out");
    d.expect_text("busy.docx");
}

#[test]
fn a_photo_that_cant_be_read_is_named_on_the_photos_bar() {
    let s = server();
    let mut d = Driver::photos(&s);
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home().photos.upload_pick(&ctx, &store);
    s.picker.borrow().as_ref().expect("the photo picker opened")("cloud-only.jpg".into(), None, 7);
    d.frames(4);
    let left: Vec<&str> = d.home().photos.up.batch.refused.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(left, ["cloud-only.jpg"]);
}

// ---- 2: the same file in two places

#[test]
fn the_same_file_arrives_in_every_folder_and_under_every_name() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let same = || some(b"the same bytes");
    upload_folder(&mut d, "ada/A", &[("P/One/logo.png", same()), ("P/Two/logo.png", same()), ("P/One/logo copy.png", same())]);
    assert_eq!(saved(&s), ["ada/A/P/One/logo copy.png", "ada/A/P/One/logo.png", "ada/A/P/Two/logo.png"]);
    d.expect_text("Uploaded 3 of 3");
}

/// The very same file for the very same place, picked twice at once: one copy is enough.
#[test]
fn the_same_file_for_the_same_place_goes_once() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    upload_folder(&mut d, "ada/A", &[("P/logo.png", some(b"same")), ("P/logo.png", some(b"same")), ("P/logo.png", some(b"other"))]);
    assert_eq!(saved(&s), ["ada/A/P/logo.png", "ada/A/P/logo.png"], "the same bytes once, the other file too");
}

// ---- 3: a drop goes where it was dropped

#[test]
fn a_drop_goes_to_the_folder_that_was_open_when_it_was_dropped() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let to = d.home().drop_target();
    d.home_mut().go_folder("ada/B");
    d.frames(4);
    dropped(&mut d, to, "film.mp4", some(b"1"));
    assert_eq!(saved(&s), ["ada/A/film.mp4"]);
}

/// The folder can't take files any more by the time the bytes are there: the server's words, and
/// the file is not put anywhere else.
#[test]
fn a_drop_the_server_refuses_says_so_and_lands_nowhere_else() {
    let s = server();
    s.on_fn(Method::Post, "api/files", |r| {
        if r.url.contains("ada%2FA") { Reply::Json(403, json!({"error": "You can only view that."})) } else { Reply::Json(201, json!({"id": "f1"})) }
    });
    let mut d = Driver::at_folder(&s, "ada/A");
    let to = d.home().drop_target();
    d.home_mut().go_folder("ada/B");
    d.frames(4);
    dropped(&mut d, to, "film.mp4", some(b"1"));
    assert!(saved(&s).iter().all(|f| f == "ada/A/film.mp4") && !saved(&s).is_empty(), "{:?}", saved(&s));
    d.expect_text("You can only view that.");
}

/// A folder I may only view takes no drop, whatever is open when the bytes arrive; and a shared
/// folder whose rights are not known yet is asked for by name, never swapped for My files.
#[test]
fn a_drop_never_falls_back_to_my_files() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    d.home_mut().view = Some(super::View::Shared(Some("team/Look".into())));
    let to = d.home().drop_target();
    d.home_mut().go_folder("ada/B");
    d.frames(4);
    dropped(&mut d, to, "film.mp4", some(b"1"));
    assert!(saved(&s).is_empty(), "{:?}", saved(&s));
    d.expect_text("You can only view this folder.");
    d.home_mut().view = Some(super::View::Shared(Some("team/New".into())));
    assert_eq!(d.home().drop_target(), DropTo::Drive("team/New".into()));
    d.home_mut().view = Some(super::View::Drive("d1".into(), "+d1/Plans".into()));
    assert_eq!(d.home().drop_target(), DropTo::Drive("+d1/Plans".into()));
}

// ---- 5: Upload folder goes on only where the folder was made

/// `answer` for the sub-folder "Secret"; every other folder is made.
fn secret(answer: fn() -> Reply) -> Rc<FakeServer> {
    let s = server();
    s.on_fn(Method::Post, "api/folders", move |r| {
        let (parent, name) = (r.query("path").unwrap_or_default().replace("%2F", "/"), r.query("name").unwrap_or_default());
        if name == "Secret" { answer() } else { Reply::Json(201, json!({"path": format!("{parent}/{name}")})) }
    });
    s
}

#[test]
fn a_folder_that_cant_be_made_stops_its_branch_only_and_names_its_files() {
    let refusals: [(fn() -> Reply, &str); 5] = [
        (|| Reply::Json(403, json!({"error": "You can only view that."})), "You can only view that"),
        (|| Reply::Json(500, json!({"error": "The disk is full.", "path": "Secret"})), "The disk is full"),
        (|| Reply::Json(200, json!({"path": ""})), "gave no folder"),
        (|| Reply::Json(200, json!({})), "gave no folder"),
        (|| Reply::Fail("The server didn't answer.".into()), "The server didn't answer"),
    ];
    for (answer, words) in refusals {
        let s = secret(answer);
        let mut d = Driver::at_folder(&s, "ada/A");
        upload_folder(
            &mut d,
            "ada/A",
            &[
                ("P/top.txt", some(b"1")),
                ("P/Secret/a.txt", some(b"2")),
                ("P/Secret/deep/b.txt", some(b"3")),
                ("P/Secretary/c.txt", some(b"4")),
                ("P/Open/d.txt", some(b"5")),
            ],
        );
        assert_eq!(saved(&s), ["ada/A/P/Open/d.txt", "ada/A/P/Secretary/c.txt", "ada/A/P/top.txt"], "{words}");
        assert!(!made(&s).iter().any(|p| p.ends_with("/deep")), "nothing is made below it ({words}): {:?}", made(&s));
        d.expect_text("Uploaded 3 of 5 · 2 left out");
        d.expect_text("P/Secret/a.txt, P/Secret/deep/b.txt");
        d.expect_text("the folder P/Secret couldn't be made");
        d.expect_text(words);
    }
}

/// The first folder is refused: nothing at all is sent, least of all loose into the folder above.
#[test]
fn a_refused_top_folder_sends_nothing() {
    let s = server();
    s.on_fn(Method::Post, "api/folders", |_| Reply::Json(403, json!({"error": "You can only view that."})));
    let mut d = Driver::at_folder(&s, "ada/A");
    upload_folder(&mut d, "ada/A", &[("P/a.txt", some(b"1")), ("P/Q/b.txt", some(b"2"))]);
    assert!(saved(&s).is_empty(), "{:?}", saved(&s));
    assert_eq!(made(&s).len(), 1);
    d.expect_text("Uploaded 0 of 2 · 2 left out");
    d.expect_text("P/a.txt, P/Q/b.txt");
}
