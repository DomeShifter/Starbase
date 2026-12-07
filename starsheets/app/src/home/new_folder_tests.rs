//! Card 286: Drive > New > New folder, type a name, Enter (or click away): the folder is named
//! what was typed; Escape keeps "New folder". The whole home screen runs against the shared
//! driver's fake server, which keeps the folder list, so the rename request and the list shown
//! are both checked.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::json;

use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

/// A Drive whose folder list follows New folder and Rename; returns the list too.
fn server() -> (Rc<FakeServer>, Rc<RefCell<Vec<String>>>) {
    let s = FakeServer::new();
    let folders = Rc::new(RefCell::new(Vec::<String>::new()));
    let f = folders.clone();
    s.on_fn(Method::Get, "api/files", move |_| Reply::Json(200, json!({"files": [], "folders": *f.borrow()})));
    let f = folders.clone();
    s.on_fn(Method::Post, "api/folders", move |_| {
        f.borrow_mut().push("New folder".into());
        Reply::Json(200, json!({"path": "New folder"}))
    });
    let f = folders.clone();
    s.on_fn(Method::Post, "api/folders/rename", move |r| {
        let name = r.query("name").unwrap_or_default();
        let mut f = f.borrow_mut();
        f.retain(|p| p != "New folder");
        f.push(name.clone());
        Reply::Json(200, json!({"path": name}))
    });
    (s, folders)
}

/// New > New folder: the folder is made and its name box is open.
fn made(s: &Rc<FakeServer>) -> Driver {
    let mut d = Driver::drive(s);
    d.click("New");
    d.frames(1);
    // The empty page has its own "New folder" link: the menu's row is the one drawn last.
    d.click_last("New folder");
    d.frames(7);
    assert!(d.home().renaming.is_some(), "the name box is open on the new folder");
    d
}

fn renames(s: &FakeServer) -> Vec<String> {
    s.sent(Method::Post, "api/folders/rename").iter().map(|r| r.query("name").unwrap_or_default()).collect()
}

#[test]
fn typing_a_name_and_pressing_enter_names_the_folder() {
    let (s, folders) = server();
    let mut d = made(&s);
    d.type_text("Holiday");
    d.key(egui::Key::Enter);
    d.frames(7);
    assert_eq!(renames(&s), ["Holiday"], "the server is asked to name it Holiday");
    assert_eq!(*folders.borrow(), ["Holiday"]);
    assert!(d.home().folders.iter().any(|f| f.path == "Holiday"), "the list holds Holiday");
}

#[test]
fn typing_a_name_and_clicking_elsewhere_names_the_folder() {
    let (s, _) = server();
    let mut d = made(&s);
    d.type_text("Holiday");
    d.click_at(egui::pos2(1000.0, 700.0));
    d.frames(8);
    assert_eq!(renames(&s), ["Holiday"], "the server is asked to name it Holiday");
    assert!(d.home().folders.iter().any(|f| f.path == "Holiday"), "the list holds Holiday");
}

#[test]
fn escape_keeps_new_folder() {
    let (s, folders) = server();
    let mut d = made(&s);
    d.type_text("Holiday");
    d.key(egui::Key::Escape);
    d.frames(7);
    assert!(renames(&s).is_empty(), "no rename is sent");
    assert!(d.home().renaming.is_none(), "renaming: {:?}", d.home().renaming.as_ref().map(|r| (&r.1, r.2)));
    assert_eq!(*folders.borrow(), ["New folder"]);
    assert!(d.home().folders.iter().any(|f| f.path == "New folder"), "the list still holds New folder");
}
