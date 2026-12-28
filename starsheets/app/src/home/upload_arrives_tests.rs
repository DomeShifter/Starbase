//! Card 675: every file of an upload to Drive arrives, or the person is told which didn't and why.
//! The home screen runs against the shared driver's fake server, which logs what was saved where.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::json;

use super::driver::{Driver, FakeServer, Reply};
use super::{DropTo, history};
use crate::store::{FileRead, GotRead, Method, PickedFile};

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
    let ctx = d.h.ctx.clone();
    d.home().upload_folder_to(&ctx, base);
    pick(d, files.iter().map(|(n, b)| here(n, b.clone())).collect());
    d.frames(8);
}

/// A file that is read at once (modified at 7).
fn here(name: &str, bytes: FileRead) -> PickedFile {
    PickedFile::here(name.into(), bytes, 7)
}

/// The person picks these files in the picker that is open.
fn pick(d: &mut Driver, files: Vec<PickedFile>) {
    d.server.picker.borrow().as_ref().expect("a file picker is open")(files);
    d.frames(8);
}

/// Files whose read gives no answer until the test does ([`Reads::answer`]).
#[derive(Clone, Default)]
struct Reads(Rc<RefCell<Vec<(String, GotRead)>>>);

impl Reads {
    fn file(&self, name: &str, size: u64) -> PickedFile {
        let (reads, n) = (self.0.clone(), name.to_string());
        PickedFile::new(name.into(), size, 7, Box::new(move |got| reads.borrow_mut().push((n, got))))
    }
    fn answer(&self, d: &mut Driver, name: &str, bytes: FileRead) {
        let i = self.0.borrow().iter().position(|(n, _)| n == name).unwrap_or_else(|| panic!("{name} is not being read"));
        let (_, got) = self.0.borrow_mut().remove(i);
        got(bytes);
        d.frames(8);
    }
}

fn dropped(d: &mut Driver, to: DropTo, name: &str, bytes: FileRead) {
    let ctx = d.h.ctx.clone();
    d.home_mut().take_files(&ctx, to, vec![here(name, bytes)]);
    d.frames(8);
}

/// New > Upload file.
fn upload_file(d: &mut Driver) {
    d.click("New");
    d.frames(1);
    d.click_last("Upload file");
}

// ---- 1: a file the browser can't read

#[test]
fn a_picked_file_that_cant_be_read_is_counted_and_named() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    upload_file(&mut d);
    pick(&mut d, vec![here("fine.txt", some(b"1")), here("busy.docx", None)]);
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
    d.home().photos.upload_pick(&ctx, &store, None);
    pick(&mut d, vec![here("cloud-only.jpg", None)]);
    let left: Vec<&str> = d.home().photos.up.batch.refused.iter().map(|l| l.name.as_str()).collect();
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
    let refusals: [(fn() -> Reply, &str); 3] = [
        (|| Reply::Json(403, json!({"error": "You can only view that."})), "You can only view that"),
        (|| Reply::Json(200, json!({"path": ""})), "gave no folder"),
        (|| Reply::Json(200, json!({})), "gave no folder"),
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

/// A refusal that may pass (a busy server, a proxy's own page) doesn't leave out all that is in the folder
/// at the first try. The third time it stands; the server's own word about the folder stands at once.
#[test]
fn a_folder_refused_in_passing_is_asked_for_again() {
    let busy: [(fn() -> Reply, &str); 5] = [
        (|| Reply::Json(500, json!({"error": "The disk is full.", "path": "Secret"})), "The disk is full"),
        (|| Reply::Json(429, json!({"error": "Not so fast."})), "Not so fast"),
        (|| Reply::Bytes(403, b"<html>Forbidden</html>".to_vec()), "the server answered 403"),
        (|| Reply::Bytes(404, b"<html>Not found</html>".to_vec()), "the server answered 404"),
        (|| Reply::Json(403, json!({"error": "You can only view that."})), "You can only view that"),
    ];
    for (n, (answer, words)) in busy.into_iter().enumerate() {
        for passes in [true, false] {
            let s = server();
            let asked = Rc::new(std::cell::Cell::new(0));
            let a = asked.clone();
            s.on_fn(Method::Post, "api/folders", move |r| {
                let (parent, name) = (r.query("path").unwrap_or_default().replace("%2F", "/"), r.query("name").unwrap_or_default());
                a.set(a.get() + u32::from(name == "Secret"));
                if name == "Secret" && !(passes && a.get() == 3) { answer() } else { Reply::Json(201, json!({"path": format!("{parent}/{name}")})) }
            });
            let mut d = Driver::at_folder(&s, "ada/A");
            upload_folder(&mut d, "ada/A", &[("P/Secret/a.txt", some(b"2")), ("P/Open/d.txt", some(b"5"))]);
            d.frames(900);
            if n == 4 {
                assert_eq!(asked.get(), 1, "the server's own word");
            } else {
                assert_eq!(asked.get(), 3, "{words}, passes {passes}");
            }
            if passes && n != 4 {
                assert_eq!(saved(&s), ["ada/A/P/Open/d.txt", "ada/A/P/Secret/a.txt"], "{words}");
                d.expect_text("Uploaded 2 of 2");
            } else {
                assert_eq!(saved(&s), ["ada/A/P/Open/d.txt"], "{words}");
                d.expect_text("Uploaded 1 of 2 · 1 left out");
                d.expect_text(words);
            }
        }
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

// ---- 1 (again): a file counts from the pick or the drop, not from when it is read

/// Three quick files beside one whose read takes long: nobody is told that everything is uploaded.
#[test]
fn a_file_still_being_read_is_counted_and_holds_the_page() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let slow = Reads::default();
    upload_file(&mut d);
    pick(&mut d, vec![here("a.txt", some(b"1")), slow.file("film.mkv", 5), here("b.txt", some(b"2")), here("c.txt", some(b"3"))]);
    assert_eq!(saved(&s), ["ada/A/a.txt", "ada/A/b.txt", "ada/A/c.txt"], "the others don't wait for it");
    d.expect_text("Uploading 3 of 4 · 1 still being read");
    d.expect_text("film.mkv");
    d.expect_no_text("Uploaded");
    assert!(d.home().holds_work(), "the page doesn't start itself again now");
    slow.answer(&mut d, "film.mkv", some(b"12345"));
    assert_eq!(saved(&s).len(), 4);
    d.expect_text("Uploaded 4 of 4");
    assert!(!d.home().holds_work());
}

#[test]
fn a_dropped_file_counts_from_the_drop() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let (slow, ctx) = (Reads::default(), d.h.ctx.clone());
    d.home_mut().take_files(&ctx, DropTo::Drive("ada/A".into()), vec![slow.file("film.mkv", 5)]);
    assert!(d.home().holds_work(), "at once, before another frame");
    d.frames(4);
    d.expect_text("Uploading 0 of 1 · 1 still being read");
    slow.answer(&mut d, "film.mkv", None);
    d.expect_text("Uploaded 0 of 1 · 1 left out");
    assert!(!d.home().holds_work());
}

/// The folder is listed again with the files that are there, also while another is still being read.
#[test]
fn a_held_read_does_not_keep_the_saved_files_out_of_the_list() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let slow = Reads::default();
    let before = s.sent(Method::Get, "api/files").len();
    upload_file(&mut d);
    pick(&mut d, vec![here("a.txt", some(b"1")), slow.file("film.mkv", 5)]);
    assert_eq!(saved(&s), ["ada/A/a.txt"]);
    assert!(s.sent(Method::Get, "api/files").len() > before, "listed again");
}

/// A read that never answers: Cancel ends it, the file is named, and a late answer changes nothing.
#[test]
fn cancel_ends_a_read_that_never_answers() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let slow = Reads::default();
    upload_file(&mut d);
    pick(&mut d, vec![here("a.txt", some(b"1")), slow.file("film.mkv", 5)]);
    d.click("Cancel");
    d.frames(4);
    d.expect_text("Uploaded 1 of 2 · 1 left out");
    d.expect_text("film.mkv");
    d.expect_text("you cancelled");
    assert!(!d.home().holds_work());
    slow.answer(&mut d, "film.mkv", some(b"12345"));
    assert_eq!(saved(&s), ["ada/A/a.txt"]);
    d.click("Clear");
    d.frames(4);
    d.expect_no_text("film.mkv");
}

/// Upload folder: one read that hangs keeps no other file back, and its own folder waits for it.
#[test]
fn a_held_read_in_a_folder_keeps_no_other_file_back() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let (slow, ctx) = (Reads::default(), d.h.ctx.clone());
    d.home().upload_folder_to(&ctx, "ada/A");
    pick(&mut d, vec![slow.file("P/Late/film.mkv", 5), here("P/a.txt", some(b"1")), here("P/Two/b.txt", some(b"2"))]);
    d.frames(8);
    assert_eq!(saved(&s), ["ada/A/P/Two/b.txt", "ada/A/P/a.txt"]);
    assert_eq!(made(&s), ["ada/A/P", "ada/A/P/Two"], "no folder yet for a file that may never come");
    d.expect_text("Uploading 2 of 3 · 1 still being read");
    assert!(d.home().holds_work());
    slow.answer(&mut d, "P/Late/film.mkv", some(b"12345"));
    d.frames(8);
    assert_eq!(saved(&s), ["ada/A/P/Late/film.mkv", "ada/A/P/Two/b.txt", "ada/A/P/a.txt"]);
    assert_eq!(made(&s), ["ada/A/P", "ada/A/P/Two", "ada/A/P/Late"], "each folder once");
    d.expect_text("Uploaded 3 of 3");
}

#[test]
fn cancel_ends_a_held_read_in_a_folder_and_names_it_by_its_path() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let (slow, ctx) = (Reads::default(), d.h.ctx.clone());
    d.home().upload_folder_to(&ctx, "ada/A");
    pick(&mut d, vec![slow.file("P/Late/film.mkv", 5), here("P/a.txt", some(b"1"))]);
    d.click("Cancel");
    d.frames(4);
    d.expect_text("Uploaded 1 of 2 · 1 left out");
    d.expect_text("P/Late/film.mkv");
    slow.answer(&mut d, "P/Late/film.mkv", some(b"12345"));
    assert_eq!(saved(&s), ["ada/A/P/a.txt"]);
    assert_eq!(made(&s), ["ada/A/P"], "no folder for it either");
}

/// A folder that is refused while one of its files is still being read: that file is named at once.
#[test]
fn a_refused_folder_names_its_files_that_are_still_being_read() {
    let s = secret(|| Reply::Json(403, json!({"error": "You can only view that."})));
    let mut d = Driver::at_folder(&s, "ada/A");
    let (slow, ctx) = (Reads::default(), d.h.ctx.clone());
    d.home().upload_folder_to(&ctx, "ada/A");
    pick(&mut d, vec![slow.file("P/Secret/film.mkv", 5), here("P/Secret/a.txt", some(b"1")), here("P/b.txt", some(b"2"))]);
    d.frames(8);
    assert_eq!(saved(&s), ["ada/A/P/b.txt"]);
    d.expect_text("Uploaded 1 of 3 · 2 left out");
    slow.answer(&mut d, "P/Secret/film.mkv", some(b"12345"));
    assert_eq!(saved(&s), ["ada/A/P/b.txt"]);
}

// ---- 2: Photos' picker

/// The folder open at the pick, not the one open when the bytes are there; and it counts at once.
#[test]
fn a_picked_photo_goes_to_the_folder_open_at_the_pick() {
    let s = server();
    let mut d = Driver::photos(&s);
    let (slow, ctx, store) = (Reads::default(), d.h.ctx.clone(), d.home().store.clone());
    d.home().photos.upload_pick(&ctx, &store, Some("ada/A".into()));
    pick(&mut d, vec![slow.file("hut.jpg", 5)]);
    assert_eq!(d.home().photos.up.batch.total(), 1);
    assert!(d.home().holds_work());
    slow.answer(&mut d, "hut.jpg", some(b"12345"));
    assert_eq!(saved(&s), ["ada/A/hut.jpg"]);
}

// ---- 3: Resume after a reload

/// The server holds a part of ada/A/big.bin (10 bytes, modified at 111) from before the reload; the
/// screen shows ada/B. Resume is clicked.
fn resuming(start: fn() -> Reply) -> (Rc<FakeServer>, Driver) {
    let s = server();
    let part = json!({"upload": "u1", "key": "ada/A/big.bin:10:111~old.1", "folder": "ada/A", "name": "big.bin", "size": 10, "offset": 4});
    s.on(Method::Get, "api/files/uploads", json!({"uploads": [part]}));
    s.on_fn(Method::Post, "api/files/uploads", move |_| start());
    let mut d = Driver::at_folder(&s, "ada/B");
    d.frames(4);
    d.expect_text("1 upload waiting to resume");
    d.click("Resume");
    d.frames(2);
    (s, d)
}

/// The folders asked for when an upload in pieces starts.
fn started(s: &FakeServer) -> Vec<String> {
    s.sent(Method::Post, "api/files/uploads").iter().map(|r| r.query("folder").unwrap_or_default().replace("%2F", "/")).collect()
}

fn big(modified: u64) -> PickedFile {
    PickedFile::here("big.bin".into(), some(b"0123456789"), modified)
}

#[test]
fn a_resumed_file_goes_on_in_its_own_folder() {
    let (s, mut d) = resuming(|| Reply::Json(200, json!({"upload": "u1", "offset": 4, "size": 10})));
    s.on(Method::Put, "api/files/uploads/*", json!({"id": "f1"}));
    pick(&mut d, vec![big(111)]);
    assert_eq!(started(&s), ["ada/A"]);
    assert!(saved(&s).is_empty(), "nothing in the folder that is open: {:?}", saved(&s));
    d.expect_text("Uploaded 1 of 1");
}

/// The file changed since: it starts again, still in the upload's own folder.
#[test]
fn a_changed_file_starts_again_in_the_uploads_own_folder() {
    let (s, mut d) = resuming(|| Reply::Hold);
    pick(&mut d, vec![big(222)]);
    let went: Vec<String> = started(&s).into_iter().chain(saved(&s)).collect();
    assert!(went == ["ada/A"] || went == ["ada/A/big.bin"], "{went:?}");
}

#[test]
fn a_resume_into_a_folder_that_is_gone_or_refused_says_so() {
    let cases: [(fn() -> Reply, &str); 2] = [
        (|| Reply::Json(404, json!({"error": "That folder is gone."})), "That folder is gone."),
        (|| Reply::Json(403, json!({"error": "You can only view that."})), "You can only view that."),
    ];
    for (answer, words) in cases {
        let (s, mut d) = resuming(answer);
        pick(&mut d, vec![big(111)]);
        assert_eq!(started(&s), ["ada/A"]);
        assert!(saved(&s).is_empty(), "nowhere else: {:?}", saved(&s));
        d.expect_text(words);
    }
}

/// The person was taken out of the shared drive it was going to: the server doesn't name the folder.
#[test]
fn a_resume_into_a_drive_i_was_taken_out_of_lands_nowhere() {
    let s = server();
    let part = json!({"upload": "u1", "key": "", "folder": "", "name": "big.bin", "size": 10, "offset": 4});
    s.on(Method::Get, "api/files/uploads", json!({"uploads": [part]}));
    let mut d = Driver::at_folder(&s, "ada/B");
    d.frames(4);
    d.click("Resume");
    d.frames(2);
    pick(&mut d, vec![big(111)]);
    assert!(saved(&s).is_empty() && started(&s).is_empty(), "{:?}", saved(&s));
    d.expect_text("the folder it was going to is no longer open to you");
    d.expect_no_text("Uploaded 1 of");
}

/// Another file than the ones that wait: it is not put anywhere, and that is said.
#[test]
fn a_file_picked_at_resume_that_none_waits_for_is_named() {
    let (s, mut d) = resuming(|| Reply::Hold);
    pick(&mut d, vec![here("other.bin", some(b"1"))]);
    assert!(saved(&s).is_empty() && started(&s).is_empty(), "{:?}", saved(&s));
    d.expect_text("other.bin");
    d.expect_text("1 left out");
    d.expect_text("1 upload waiting to resume");
}

// ---- 4: Upload new version

/// One file is one new version: the picker takes one, and of several handed over none is used.
#[test]
fn a_new_version_is_one_file() {
    let s = server();
    let mut d = Driver::at_folder(&s, "ada/A");
    let ctx = d.h.ctx.clone();
    d.home_mut().version_act(&ctx, "f9", history::Act::Upload);
    assert!(s.picks_one.get(), "the picker takes one file");
    pick(&mut d, vec![here("a.docx", some(b"1")), here("b.docx", some(b"2"))]);
    assert!(s.sent(Method::Put, "api/files/f9").is_empty(), "none of them");
    d.expect_text("Pick one file");
    d.home_mut().version_act(&ctx, "f9", history::Act::Upload);
    pick(&mut d, vec![here("a.docx", some(b"1"))]);
    assert_eq!(s.sent(Method::Put, "api/files/f9").len(), 1);
}
