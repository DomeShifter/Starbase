//! Card 585: a shared drive opened from Photos' side menu, for a member who doesn't own the
//! server. The answers are the real server's (photos/drive_view_tests.rs asks for the same ones),
//! in the order they come: the file list first, then the drives, then the pictures.

use serde_json::{Value, json};

use super::driver::{Driver, FakeServer, Reply, Req};
use crate::store::Method;

const TOP: &str = "+0d5e8a41c2b7";

/// `GET api/files` for bob, who is in the drive and owns nothing but his space.
fn files() -> Value {
    json!({
        "files": [{"id": "p1", "name": "own.jpg", "folder": "bob", "size": 10, "modified": 1, "owner": "bob", "role": "owner", "version": "1-1"}],
        "folders": ["bob", TOP, format!("{TOP}/Trip")], "folder_info": {}, "admin": false, "space": "bob",
        "shared": {"roles": {}, "folders": [], "files": []}, "people": [], "moving": {}, "extra_folders": [],
    })
}

/// `GET api/photos?folder=+…&sub=1` for an Editor.
fn listing(names: &[&str], waiting: u64, reading: bool) -> Value {
    let photos: Vec<Value> = names
        .iter()
        .map(|n| {
            json!({"id": format!("{TOP}/{n}"), "name": n, "folder": TOP, "size": 900, "modified": 1_700_000_000, "state": "ready",
                   "media": "image/jpeg", "v": "0011223344556677", "width": 60, "height": 40, "starred": false})
        })
        .collect();
    json!({"folder": TOP, "sub": true, "role": "edit", "enabled": true, "can_enable": false, "can_disable": false,
           "photos": photos, "waiting": waiting, "reading": reading, "repaired": null})
}

/// Photos with the drive in the side menu; every picture list is held until the test answers it.
fn photos() -> (std::rc::Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", files());
    s.on(Method::Get, "api/drives", json!({"drives": [{"id": &TOP[1..], "name": "Team", "role": "editor", "members": 3}], "notices": []}));
    s.on_fn(Method::Get, "api/photos", |r| {
        if drive_asked(r).is_some() { Reply::Hold } else { Reply::Json(200, json!({"enabled": true, "role": "owner", "photos": [], "waiting": 0})) }
    });
    s.on_fn(Method::Get, "api/photos/thumb/*", |_| Reply::Hold);
    let mut d = Driver::photos(&s);
    // As web.rs: the empty page draws a picture.
    egui_extras::install_image_loaders(&d.h.ctx);
    d.frames(4);
    (s, d)
}

/// The folder a picture list asks for, when it lies in a drive.
fn drive_asked(r: &Req) -> Option<String> {
    let folder = r.query("folder")?.replace("%2B", "+").replace("%2F", "/");
    folder.starts_with('+').then_some(folder)
}

/// The folders asked for so far that lie in a drive.
fn asked(s: &FakeServer) -> Vec<String> {
    s.sent(Method::Get, "api/photos").iter().filter_map(drive_asked).collect()
}

fn open_drive(s: &FakeServer, d: &mut Driver) {
    assert!(d.home().photos.ftree.node(&format!("d:{TOP}")).is_some(), "the drive has its row");
    assert_eq!(asked(s), Vec::<String>::new(), "control: nothing of the drive yet");
    let ctx = egui::Context::default();
    d.home_mut().photo_nav.tree_open = true;
    d.home_mut().photo_open_tree_folder(&ctx, TOP);
    d.frames(3);
}

/// `secs` go by on the page's own clock (egui's, moved by each frame; `Driver::at_time` moves only
/// the retrying store's).
fn pause(d: &mut Driver, secs: f64) {
    let until = d.h.ctx.input(|i| i.time) + secs;
    while d.h.ctx.input(|i| i.time) < until {
        d.frames(1);
    }
}

/// M1: the drive's row opens the drive, not My files; a folder inside it too.
#[test]
fn kittest_card585_a_drive_row_opens_the_drive() {
    let (s, mut d) = photos();
    open_drive(&s, &mut d);
    assert_eq!(asked(&s), [TOP], "asked for the drive");
    assert_eq!(d.home().photo_folder().as_deref(), Some(TOP));
    assert_eq!(d.home().photo_row_of(&format!("{TOP}/Trip")).map(|r| r.0), Some(format!("{TOP}/Trip")));
    // Taken out of the drive: its row goes and Photos is back at My files.
    s.on(Method::Get, "api/drives", json!({"drives": [], "notices": []}));
    d.home_mut().drv.drives = Some(Vec::new());
    d.frames(4);
    assert_eq!(d.home().photo_folder().as_deref(), Some("bob"));
}

/// M4: while the server still reads the drive the loading tiles stay up, never "No photos yet",
/// and the pictures come without a click.
#[test]
fn kittest_card585_the_first_opening_waits_for_the_pictures() {
    let (s, mut d) = photos();
    open_drive(&s, &mut d);
    s.answer_held("api/photos", |_| Reply::Json(200, listing(&[], 1, true)));
    d.frames(3);
    d.expect_no_text("No photos yet");
    assert!(d.home().photos.pics.is_empty());
    pause(&mut d, 4.0);
    assert_eq!(asked(&s).len(), 2, "asked again by itself");
    s.answer_held("api/photos", |_| Reply::Json(200, listing(&["a.jpg", "b.jpg"], 0, false)));
    d.frames(3);
    assert_eq!(d.home().photos.pics.len(), 2);
    // Known now: a drive that really is empty says so.
    let (s, mut d) = photos();
    open_drive(&s, &mut d);
    s.answer_held("api/photos", |_| Reply::Json(200, listing(&[], 0, false)));
    d.frames(3);
    d.expect_text("No photos yet");
}

/// A look that fails while the drive is being read. Server away (503): the tiles stay and it is
/// asked again by itself. An error: the line shows, the next look works and takes the line away.
#[test]
fn kittest_card585_a_failed_look_is_said_and_the_next_one_recovers() {
    let (s, mut d) = photos();
    open_drive(&s, &mut d);
    s.answer_held("api/photos", |_| Reply::Json(200, listing(&[], 1, true)));
    pause(&mut d, 4.0);
    s.answer_held("api/photos", |_| Reply::Json(503, json!({"error": "Photos aren't available on this server."})));
    d.frames(3);
    assert_eq!((d.home().photos.error.clone(), d.home().photos.loading), (None, true), "the server is away: still waiting");
    d.expect_no_text("No photos yet");
    let t = d.now() + 2.0;
    d.at_time(t);
    assert_eq!(asked(&s).len(), 3, "asked again when the server may be back");
    s.answer_held("api/photos", |_| Reply::Json(500, json!({"error": "server error"})));
    d.frames(3);
    assert!(d.home().photos.error.is_some() && !d.home().photos.loading, "said, and not stuck");
    d.expect_text("server error");
    pause(&mut d, 4.0);
    assert_eq!(asked(&s).len(), 4, "tried again by itself");
    s.answer_held("api/photos", |_| Reply::Json(200, listing(&["a.jpg"], 0, false)));
    d.frames(3);
    assert_eq!((d.home().photos.pics.len(), d.home().photos.error.clone()), (1, None));
}

/// The list never answers: opening another folder and the drive again asks anew, and the lost
/// answer, coming late, changes nothing.
#[test]
fn kittest_card585_an_answer_that_never_comes_blocks_nothing() {
    let (s, mut d) = photos();
    open_drive(&s, &mut d);
    pause(&mut d, 60.0);
    assert!(d.home().photos.loading, "control: still waiting");
    let ctx = egui::Context::default();
    d.home_mut().photo_open_tree_folder(&ctx, "bob");
    d.frames(3);
    assert_eq!(d.home().photo_folder().as_deref(), Some("bob"));
    assert!(!d.home().photos.loading, "My files is there");
    s.answer_held("api/photos", |_| Reply::Json(200, listing(&["late.jpg"], 0, false)));
    d.frames(3);
    assert!(d.home().photos.pics.is_empty(), "a drive's late answer is not My files' pictures");
    d.home_mut().photo_open_tree_folder(&ctx, TOP);
    d.frames(3);
    s.answer_held("api/photos", |_| Reply::Json(200, listing(&["a.jpg"], 0, false)));
    d.frames(3);
    assert_eq!(d.home().photos.pics.len(), 1);
}
