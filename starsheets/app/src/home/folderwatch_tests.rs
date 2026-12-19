//! Card 296 part 2: a folder open in this tab is read again, quietly, when the server says it
//! changed. The message is handled by the code the real socket uses (`folder_message`); the
//! socket itself (wasm only) is checked in the browser.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::json;

use super::Item;
use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

/// A Drive whose list follows `files` (id, name, folder), signed in as ada.
fn server() -> (Rc<FakeServer>, Rc<RefCell<Vec<(String, String, String)>>>) {
    let s = FakeServer::new();
    let files = Rc::new(RefCell::new(vec![("f1".to_string(), "Budget.xlsx".to_string(), "ada/X".to_string())]));
    let f = files.clone();
    s.on_fn(Method::Get, "api/files", move |_| {
        let rows: Vec<_> = f
            .borrow()
            .iter()
            .map(|(id, name, folder)| json!({"id": id, "name": name, "folder": folder, "size": 10, "modified": 1, "version": "1-1"}))
            .collect();
        Reply::Json(200, json!({"space": "ada", "files": rows, "folders": ["ada/X", "ada/Y"]}))
    });
    (s, files)
}

fn names(d: &Driver) -> Vec<String> {
    d.home().files.iter().filter(|f| f.folder == "ada/X").map(|f| f.name.clone()).collect()
}

#[test]
fn a_change_message_shows_the_new_file_quietly_and_keeps_the_selection() {
    let (s, files) = server();
    let mut d = Driver::at_folder(&s, "ada/X");
    d.frames(3);
    assert_eq!(names(&d), ["Budget.xlsx"]);
    assert_eq!(d.home().watched_folders().first().map(String::as_str), Some("ada/X"), "the folder shown is watched, as number 1");
    d.home_mut().selected = vec![Item::File("f1".into())];
    let usage = s.sent(Method::Get, "api/usage").len();
    let lists = s.sent(Method::Get, "api/files").len();

    // Someone else adds a file to X; the server says "folder 1 changed" (X was sent as number 1).
    files.borrow_mut().push(("f2".into(), "Plan.docx".into(), "ada/X".into()));
    let ctx = d.h.ctx.clone();
    d.home_mut().folder_message(&ctx, r#"{"changed":[1]}"#);
    assert!(!d.home().loading, "no Loading state for a quiet re-read");
    d.frames(4);
    assert_eq!(names(&d), ["Budget.xlsx", "Plan.docx"], "the new file shows without a reload");
    assert_eq!(d.home().selected, [Item::File("f1".into())], "the selection stays");
    assert!(!d.home().loading);
    assert_eq!(s.sent(Method::Get, "api/files").len(), lists + 1, "one re-read");
    assert_eq!(s.sent(Method::Get, "api/usage").len(), usage, "the storage bar was not asked again");
}

#[test]
fn numbers_that_are_not_this_tabs_watch_list_do_nothing() {
    let (s, files) = server();
    let mut d = Driver::at_folder(&s, "ada/X");
    d.frames(3);
    files.borrow_mut().push(("f2".into(), "Plan.docx".into(), "ada/X".into()));
    let lists = s.sent(Method::Get, "api/files").len();
    let ctx = d.h.ctx.clone();
    for m in [r#"{"changed":[99]}"#, r#"{"changed":[0]}"#, r#"{"changed":[]}"#, "not json", r#"{"live":[1]}"#] {
        d.home_mut().folder_message(&ctx, m);
    }
    d.frames(3);
    assert_eq!(s.sent(Method::Get, "api/files").len(), lists, "nothing was read again");
    assert_eq!(names(&d), ["Budget.xlsx"]);
    assert!(d.home().folderwatch.live.contains("ada/X"), "the live message marks the folder");
}

#[test]
fn a_changed_extra_folder_reads_only_that_folder() {
    let (s, _) = server();
    let mut d = Driver::drive(&s);
    let ctx = d.h.ctx.clone();
    let lists = s.sent(Method::Get, "api/files").len();
    d.home_mut().folder_changed(&ctx, "bob/starbase-mounts/Shared");
    d.frames(3);
    let asked: Vec<_> = s.sent(Method::Get, "api/files").iter().filter_map(|r| r.query("folder")).map(|f| f.replace("%2F", "/")).collect();
    assert_eq!(asked, ["bob/starbase-mounts/Shared"], "only that folder, through ?folder=");
    assert_eq!(s.sent(Method::Get, "api/files").len(), lists + 1);
}
