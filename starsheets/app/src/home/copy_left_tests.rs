//! Card 518: a copy says how many of the person's locked pictures it left out (`locked_left` in the
//! server's answers: locked_copy_tests.rs there), and a refused zip says why. The page is driven with
//! the real Paste and Download; the fake server answers as the real one does.

use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::Item;
use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

const COPY: &str = "api/folders/copy";
const ONE: &str = "1 locked picture was left out. It stays in Locked.";
const THREE: &str = "3 locked pictures were left out. They stay in Locked.";

/// Ada's Drive with the folders A, B, C and Other. `answer` is what copying a folder answers (by its path).
fn drive(answer: impl Fn(&str) -> Reply + 'static) -> (std::rc::Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    let mut info = serde_json::Map::new();
    let folders = ["ada", "ada/A", "ada/B", "ada/C", "ada/Other"];
    for p in folders {
        info.insert(p.into(), json!({"id": format!("id-{p}"), "owner": "ada", "role": "owner", "shared": false, "starred": false}));
    }
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [], "folders": folders, "folder_info": info, "admin": false, "space": "ada", "people": [], "moving": {},
            "extra_folders": [], "shared": {"roles": {}, "folders": [], "files": []}}),
    );
    s.on_fn(Method::Post, COPY, move |r| answer(&r.query("path").unwrap_or_default().replace("%2F", "/")));
    let d = Driver::at_folder(&s, "ada");
    (s, d)
}

fn item(d: &Driver, path: &str) -> Item {
    let at = |i: &Item| d.home().item_path(i).as_deref() == Some(path);
    d.home().shown_order().iter().find(|i| at(i)).cloned().unwrap_or_else(|| panic!("{path} is not shown"))
}

/// Copy, then Paste into Other.
fn copy(d: &mut Driver, paths: &[&str]) {
    let (items, ctx) = (paths.iter().map(|p| item(d, p)).collect(), d.h.ctx.clone());
    d.home_mut().set_clipboard(&ctx, items, false);
    d.home_mut().paste_into(&ctx, "ada/Other".into());
    d.frames(3);
}

/// The answer to a copy made at once.
fn made(left: u64) -> Reply {
    Reply::Json(200, if left == 0 { json!({"path": "ada/Other/A"}) } else { json!({"path": "ada/Other/A", "locked_left": left}) })
}

/// The answer to a copy that runs as a job.
fn job(id: &str) -> Reply {
    Reply::Json(200, json!({"path": format!("ada/Other/{id}"), "moving": true, "job": id}))
}

fn status(id: &str, kind: &str, state: &str, left: u64) -> Value {
    let mut v = json!({"job": id, "kind": kind, "name": id, "from": "ada", "path": format!("ada/Other/{id}"), "to": "ada/Other",
        "state": state, "bytes": 10, "done": 10, "files": 3, "message": ""});
    if left > 0 {
        v["locked_left"] = json!(left);
    }
    v
}

fn note(d: &Driver) -> String {
    d.home().note_text().unwrap_or_default().to_string()
}

fn job_says(s: &FakeServer, d: &mut Driver, v: Value) {
    s.on(Method::Get, &format!("api/transfers/{}", v["job"].as_str().unwrap()), v);
    d.frames(12);
}

#[test]
fn kittest_card518_a_copy_made_at_once_says_what_it_left_out() {
    for (left, words) in [(1, ONE), (3, THREE)] {
        let (_, mut d) = drive(move |_| made(left));
        copy(&mut d, &["ada/A"]);
        d.expect_text(words);
    }
    let (s, mut d) = drive(|_| made(0));
    copy(&mut d, &["ada/A"]);
    assert_eq!(s.sent(Method::Post, COPY).len(), 1, "control: it was copied");
    d.expect_no_text("ocked");
}

/// Together, whatever order the answers come in, and beside one that was refused.
#[test]
fn kittest_card518_several_folders_together_are_added_up() {
    let left = |p: &str| match p {
        "ada/A" => made(2),
        "ada/B" => made(1),
        _ => Reply::Json(409, json!({"error": "C has been moved."})),
    };
    let (_, mut d) = drive(left);
    copy(&mut d, &["ada/A", "ada/B", "ada/C"]);
    d.expect_text(THREE);
    assert_eq!(d.home().error.as_deref(), Some("C has been moved."));
    // One answer late, after the first was read.
    let (s, mut d) = drive(|p| if p == "ada/A" { Reply::Hold } else { made(1) });
    copy(&mut d, &["ada/A", "ada/B"]);
    d.expect_text(ONE);
    assert_eq!(s.answer_held(COPY, |_| made(2)), 1);
    d.frames(3);
    d.expect_text(THREE);
}

/// It stays until it is closed, and the next copy counts from nothing.
#[test]
fn kittest_card518_the_words_stay_until_they_are_closed() {
    let (_, mut d) = drive(|_| made(3));
    copy(&mut d, &["ada/A"]);
    let at = d.h.ctx.input(|i| i.time) + 600.0;
    d.h.input_mut().time = Some(at);
    d.frames(1);
    assert!(d.h.ctx.input(|i| i.time) >= at, "control: ten minutes later");
    d.expect_text(THREE);
    d.click("\u{00D7}");
    d.frames(2);
    d.expect_no_text("ocked");
    copy(&mut d, &["ada/A"]);
    d.expect_text(THREE);
}

/// A big copy: its own card says it, and the message that stays.
#[test]
fn kittest_card518_a_copy_that_runs_as_a_job_says_it_too() {
    let (s, mut d) = drive(|_| job("A"));
    s.on(Method::Get, "api/transfers/A", status("A", "copy", "copying", 0));
    copy(&mut d, &["ada/A"]);
    d.frames(12);
    d.expect_text("Copying A to Other");
    d.expect_no_text("ocked");
    job_says(&s, &mut d, status("A", "copy", "done", 3));
    d.expect_text("A copied to Other");
    assert_eq!(d.count_text(THREE), 2, "on its card and in the message");
    assert!(d.h.query_by_label("Undo").is_none(), "a copy has no Undo");
    // Nothing left out: nothing said.
    let (s, mut d) = drive(|_| job("A"));
    s.on(Method::Get, "api/transfers/A", status("A", "copy", "done", 0));
    copy(&mut d, &["ada/A"]);
    d.frames(12);
    d.expect_text("A copied to Other");
    d.expect_no_text("ocked");
}

/// Two big ones that end apart and a small one: the first card is gone by the end, its count is not.
#[test]
fn kittest_card518_big_and_small_ones_together_are_added_up() {
    let (s, mut d) = drive(|p| match p {
        "ada/A" => job("A"),
        "ada/B" => job("B"),
        _ => made(1),
    });
    s.on(Method::Get, "api/transfers/A", status("A", "copy", "copying", 0));
    s.on(Method::Get, "api/transfers/B", status("B", "copy", "copying", 0));
    copy(&mut d, &["ada/A", "ada/B", "ada/C"]);
    assert_eq!(note(&d), ONE);
    job_says(&s, &mut d, status("A", "copy", "done", 1));
    assert_eq!(note(&d), "2 locked pictures were left out. They stay in Locked.");
    job_says(&s, &mut d, status("B", "copy", "done", 1));
    assert_eq!(note(&d), THREE);
}

/// The page was loaded again while it ran.
#[test]
fn kittest_card518_a_copy_from_before_a_reload_says_it() {
    let s = FakeServer::new();
    s.on(Method::Get, "api/transfers", json!([status("A", "copy", "copying", 0)]));
    s.on(Method::Get, "api/transfers/A", status("A", "copy", "done", 1));
    let mut d = Driver::drive(&s);
    d.frames(12);
    assert_eq!(note(&d), ONE);
}

/// Cancelled or failed: nothing was copied, so nothing was left out. "Try again" sends a move, so a
/// failed copy doesn't offer it.
#[test]
fn kittest_card518_a_copy_that_did_not_happen_says_no_count() {
    for state in ["cancelled", "failed"] {
        let (s, mut d) = drive(|_| job("A"));
        let mut v = status("A", "copy", state, 2);
        if state == "failed" {
            v["message"] = json!("A keeps changing, so it wasn't copied.");
        }
        s.on(Method::Get, "api/transfers/A", v);
        copy(&mut d, &["ada/A"]);
        d.frames(12);
        d.expect_text("Nothing was copied.");
        d.expect_no_text("ocked");
        assert!(d.h.query_by_label("Try again").is_none(), "{state}");
    }
}

/// The count of an earlier copy stays until it is closed; a big copy that then fails has the same
/// place for its reason.
#[test]
fn kittest_card518_why_a_copy_failed_is_not_covered_by_an_earlier_count() {
    let (s, mut d) = drive(|p| if p == "ada/A" { made(3) } else { job("B") });
    copy(&mut d, &["ada/A"]);
    d.frames(6);
    d.expect_text(THREE);
    let mut v = status("B", "copy", "failed", 0);
    v["message"] = json!("Pictures can't be shown right now.");
    s.on(Method::Get, "api/transfers/B", v);
    copy(&mut d, &["ada/B"]);
    d.frames(12);
    d.expect_text("Pictures can't be shown right now.");
    d.expect_no_text(THREE);
    // Its x closes the reason only.
    d.click("\u{00D7}");
    d.frames(3);
    d.expect_no_text("Pictures can't be shown right now.");
    d.expect_text(THREE);
}

/// Pasted in a Photos folder: said there, and the folder is listed again as before. One home screen
/// a test: a second one in the same thread starts in the dark look Photos left, before its fonts are there.
fn pasted_in_photos(big: bool) {
    let (s, mut d) = drive(move |_| if big { job("A") } else { made(3) });
    s.on(Method::Get, "api/transfers/A", status("A", "copy", "done", 3));
    let (it, ctx, store) = (item(&d, "ada/A"), d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().set_clipboard(&ctx, vec![it], false);
    d.home_mut().photo_paste_from = d.home().clipboard.clone();
    s.with_photos(true);
    // As web.rs does.
    egui_extras::install_image_loaders(&ctx);
    d.home_mut().photos.set_on(&store, true);
    d.home_mut().photo_paste_own(&ctx, "ada/Other".into(), "mine");
    d.frames(14);
    assert_eq!(s.sent(Method::Post, COPY).len(), 1, "control: the copy was asked for");
    assert!(d.home().photos.relist_until > 0.0, "big {big}: the folder is listed again");
    assert_eq!(d.count_text(THREE), if big { 2 } else { 1 }, "in the message, and on the card of a big one");
}

#[test]
fn kittest_card518_a_folder_pasted_in_photos_says_it() {
    pasted_in_photos(false);
}

#[test]
fn kittest_card518_a_big_folder_pasted_in_photos_says_it() {
    pasted_in_photos(true);
}

/// A folder's zip is asked about first: the browser saves it from a hidden frame, where a refusal is not seen.
#[test]
fn kittest_card518_a_refused_zip_says_why() {
    let why = "This folder can't be downloaded right now: Starbase couldn't read which pictures are locked. Try again in a moment.";
    let (s, mut d) = drive(|_| made(0));
    s.on_fn(Method::Post, "api/zip", move |_| Reply::Json(503, json!({"error": why})));
    let (it, ctx) = (item(&d, "ada/A"), d.h.ctx.clone());
    d.home_mut().download_items(&ctx, std::slice::from_ref(&it));
    d.frames(3);
    let sent = s.sent(Method::Post, "api/zip");
    assert_eq!(sent.len(), 1);
    let body = String::from_utf8(sent[0].body.clone().unwrap()).unwrap().replace("%2F", "/");
    assert!(body.contains("folders=ada/A") && body.contains("check=1"), "{body}");
    assert_eq!(d.home().error.as_deref(), Some(why));
    s.on(Method::Post, "api/zip", json!({"ok": true}));
    d.home_mut().error = None;
    d.home_mut().download_items(&ctx, &[it]);
    d.frames(3);
    assert_eq!(d.home().error, None, "allowed: nothing to say");
}
