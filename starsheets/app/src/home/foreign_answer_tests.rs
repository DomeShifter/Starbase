//! Card 349: a sign-in page of a network (or a gateway) answers a change with 200 and a page of its own. Nothing was
//! done then: Drive says so, reads the list again, and an Undo stays there to be pressed again.

use std::cell::Cell;
use std::rc::Rc;

use serde_json::json;

use super::Item;
use super::driver::{Driver, FakeServer, Reply, Req};
use super::undo::Step;
use crate::store::Method;

const FOREIGN: &str = "something other than Starbase answered";

/// The server's own answer to a change.
fn done(r: &Req) -> Reply {
    let name = r.query("name").unwrap_or_default();
    Reply::Json(
        200,
        match (r.method, r.path()) {
            (Method::Delete, _) => json!({"bin": "A", "original": "ada/A", "space": "ada"}),
            (_, "api/folders/rename") => json!({"path": format!("ada/{name}"), "id": "id-ada/A"}),
            (_, "api/folders/move" | "api/folders/copy") => json!({"path": "ada/Other/A", "id": "id-ada/A"}),
            _ => json!({}),
        },
    )
}

/// Ada's Drive with the folders A and Other. While `page` is set, a page before the server answers every change.
fn drive() -> (Rc<Cell<bool>>, Rc<FakeServer>, Driver) {
    let (s, page) = (FakeServer::new(), Rc::new(Cell::new(false)));
    let mut info = serde_json::Map::new();
    let folders = ["ada", "ada/A", "ada/Other"];
    for p in folders {
        info.insert(p.into(), json!({"id": format!("id-{p}"), "owner": "ada", "role": "owner", "shared": false, "starred": false}));
    }
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [], "folders": folders, "folder_info": info, "admin": false, "space": "ada", "people": [], "moving": {},
            "extra_folders": [], "shared": {"roles": {}, "folders": [], "files": []}}),
    );
    for m in [Method::Post, Method::Put, Method::Delete] {
        let p = page.clone();
        s.on_fn(m, "api/*", move |r| if p.get() { Reply::Bytes(200, b"<html>Sign in</html>".to_vec()) } else { done(r) });
    }
    let d = Driver::at_folder(&s, "ada");
    (page, s, d)
}

fn folder_a(d: &Driver) -> Item {
    let at = |i: &Item| d.home().item_path(i).as_deref() == Some("ada/A");
    d.home().shown_order().iter().find(|i| at(i)).cloned().expect("A is shown")
}

const WHAT: [&str; 3] = ["move", "bin", "rename"];

fn act(d: &mut Driver, what: &str) {
    let (a, ctx) = (folder_a(d), d.h.ctx.clone());
    match what {
        "bin" => d.home_mut().delete(&ctx, vec![a]),
        "rename" => d.home_mut().commit_rename(&ctx, &a, "Plans", false),
        _ => {
            d.home_mut().set_clipboard(&ctx, vec![a], what == "move");
            d.home_mut().paste_into(&ctx, "ada/Other".into());
        }
    }
    d.frames(4);
}

fn note(d: &Driver) -> String {
    d.home().note_text().unwrap_or_default().to_string()
}

fn error(d: &Driver) -> String {
    d.home().error.clone().unwrap_or_default()
}

fn lists(s: &FakeServer) -> usize {
    s.sent(Method::Get, "api/files").len()
}

#[test]
fn s349j_a_change_a_page_answered_is_not_called_done() {
    for what in WHAT {
        let (page, s, mut d) = drive();
        page.set(true);
        let before = lists(&s);
        act(&mut d, what);
        assert!(error(&d).starts_with("That didn't work") && error(&d).contains(FOREIGN), "{what}: {:?}", error(&d));
        assert_eq!(note(&d), "", "{what}: nothing is called done");
        assert!(d.home().undo.done.is_empty(), "{what}: there is nothing to undo");
        assert!(lists(&s) > before, "{what}: the list is read again");
        folder_a(&d);
        // Through the page: the same again works.
        page.set(false);
        act(&mut d, what);
        assert_eq!(d.home().undo.done.len(), 1, "{what}: {}", error(&d));
    }
}

#[test]
fn s349j_a_copy_a_page_answered_is_not_called_made() {
    let (page, s, mut d) = drive();
    page.set(true);
    let before = lists(&s);
    act(&mut d, "copy");
    assert!(error(&d).starts_with("No copy made: something other"), "{:?}", error(&d));
    assert_eq!(note(&d), "");
    assert!(lists(&s) > before);
}

#[test]
fn s349j_an_undo_a_page_answered_is_offered_again() {
    for what in WHAT {
        let (page, s, mut d) = drive();
        act(&mut d, what);
        let (ctx, label) = (d.h.ctx.clone(), d.home().undo.done.last().expect(what).label.clone());
        page.set(true);
        let before = lists(&s);
        d.home_mut().undo(&ctx);
        d.frames(4);
        assert!(error(&d).contains(FOREIGN), "{what}: {:?}", error(&d));
        assert_eq!(note(&d), label, "{what}: never \"Undone\"");
        assert!(lists(&s) > before, "{what}: the list is read again");
        let first = s.writes().pop().expect("the undo");
        page.set(false);
        d.click("Undo");
        d.frames(4);
        let again = s.writes().pop().expect("the undo again");
        assert_eq!((again.method, &again.url), (first.method, &first.url), "{what}: the same request");
        assert_eq!(note(&d), format!("Undone: {label}"), "{what}");
        assert!(d.home().undo.done.is_empty(), "{what}");
    }
}

/// Of one action with several requests only what the page answered is asked for again. Photos' own steps too.
#[test]
fn s349j_an_undo_asks_again_only_for_what_was_not_undone() {
    let steps = || {
        vec![
            Step::Star { id: "p1".into(), on: true },
            Step::Rotate { id: "p2".into(), left: true },
            Step::AlbumRemove { album: "ann/t1".into(), ids: vec!["p3".into()] },
        ]
    };
    for n in 0..3 {
        let (_, s, mut d) = drive();
        let ctx = d.h.ctx.clone();
        let (_, wrong, _) = steps()[n].undo_request();
        let page = Rc::new(Cell::new(true));
        let (p, w) = (page.clone(), wrong.clone());
        s.on_fn(Method::Post, "api/*", move |r| if p.get() && r.url == w { Reply::Bytes(200, b"<html>".to_vec()) } else { done(r) });
        d.home_mut().undo.record("Three things".into(), steps());
        d.home_mut().undo(&ctx);
        d.frames(4);
        assert!(error(&d).contains(FOREIGN), "{n}: {:?}", error(&d));
        assert_eq!(d.home().undo.done.last().map(|a| a.steps.clone()), Some(vec![steps()[n].clone()]), "{n}");
        page.set(false);
        let sent = s.writes().len();
        d.home_mut().undo(&ctx);
        d.frames(4);
        let new: Vec<String> = s.writes()[sent..].iter().map(|r| r.url.clone()).collect();
        assert_eq!((new, note(&d).as_str()), (vec![wrong], "Undone: Three things"), "{n}");
    }
}
