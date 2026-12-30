//! Card 547: when the server leaves files out of the list because its disk is full, Drive says so.

use std::cell::Cell;
use std::rc::Rc;

use serde_json::{Value, json};

use super::View;
use super::driver::{Driver, FakeServer, Reply};
use super::items::DISK_FULL;
use crate::store::Method;

const MUSIC: &str = "bob/starbase-mounts/Music";

/// The whole list, and Music's own one, each with or without `disk_full`.
fn server(whole: &Rc<Cell<bool>>, music: &Rc<Cell<bool>>) -> Rc<FakeServer> {
    let s = FakeServer::new();
    let (whole, music) = (whole.clone(), music.clone());
    s.on_fn(Method::Get, "api/files", move |r| {
        let said = |mut v: Value, full: bool| {
            if full {
                v["disk_full"] = json!(true);
            }
            Reply::Json(200, v)
        };
        if let Some(folder) = r.query("folder").map(|f| f.replace("%2F", "/")) {
            return said(json!({"lazy": folder, "q": "", "capped": false, "files": [], "folders": [folder]}), music.get());
        }
        let list = json!({"admin": false, "extra_folders": [MUSIC], "files": [], "folder_info": {}, "folders": ["bob"], "moving": {}, "people": [],
            "shared": {"files": [], "folders": [], "roles": {}}, "space": "bob"});
        said(list, whole.get())
    });
    s
}

fn again(d: &mut Driver) {
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.frames(4);
}

#[test]
fn drive_says_that_the_disk_is_full_until_there_is_room() {
    let (whole, music) = (Rc::new(Cell::new(true)), Rc::new(Cell::new(false)));
    let mut d = Driver::at_folder(&server(&whole, &music), "bob");
    d.expect_text(DISK_FULL);
    d.home_mut().view = Some(View::Recent);
    d.frames(2);
    d.expect_text(DISK_FULL);
    d.home_mut().view = Some(View::Bin);
    d.frames(2);
    d.expect_no_text(DISK_FULL);
    d.home_mut().view = Some(View::Mine("bob".into()));
    d.frames(2);
    d.expect_text(DISK_FULL);
    whole.set(false);
    again(&mut d);
    d.expect_no_text(DISK_FULL);
}

/// A server folder has a list of its own.
#[test]
fn a_server_folder_says_it_for_itself() {
    let (whole, music) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(true)));
    let mut d = Driver::at_folder(&server(&whole, &music), "bob");
    d.expect_no_text(DISK_FULL);
    d.home_mut().go_folder(MUSIC);
    d.frames(4);
    d.expect_text(DISK_FULL);
    music.set(false);
    again(&mut d);
    d.expect_no_text(DISK_FULL);
}
