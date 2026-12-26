//! Card 612: Drive's keys belong to the list on the screen. On Photos' own pages (People, a person,
//! Albums, Places, Moments, Duplicates, Shared with me) Drive's list lies behind the page: Ctrl+A and
//! Delete there put the Drive folder in the Bin. In a window over a list neither Drive's keys nor the
//! photo grid's reach what is behind it. The answers are the real server's.

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::{Value as Json, json};

use super::driver::{Driver, FakeServer};
use super::photos::albums::{Card, Tab};
use super::viewer::Viewer;
use super::{Item, View};
use crate::store::Method;

fn file(id: &str, folder: &str, name: &str) -> Json {
    json!({"changed_by": "bob", "folder": folder, "id": id, "modified": 1798131487, "name": name, "owner": "bob", "role": "owner",
        "shared": false, "size": 5, "starred": false, "version": "18f43f0f933c6e3d-5"})
}

fn folder(id: &str) -> Json {
    json!({"colour": "", "id": id, "owner": "bob", "role": "owner", "shared": false, "sharing": null, "starred": false})
}

fn pic(id: &str, name: &str) -> Json {
    json!({"camera": null, "duration": null, "edited": false, "error": null, "folder": "bob/Judge", "gps": null, "height": 200, "id": id,
        "labels": [], "media": "image/jpeg", "modified": 1798131487, "name": name, "orientation": 1, "pid": 15, "size": 29945, "starred": true,
        "state": "ready", "taken": null, "th": null, "v": "a1372b2c9a85d6ca", "width": 300})
}

/// Bob's server: a letter and a folder at the top of My files, two pictures in the folder, both starred.
fn server() -> std::rc::Rc<FakeServer> {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({
            "admin": false, "extra_folders": [], "folders": ["bob", "bob/Judge"], "moving": {}, "space": "bob",
            "files": [file("f1", "bob", "letter.txt"), file("p1", "bob/Judge", "pic1.jpg"), file("p2", "bob/Judge", "pic2.jpg")],
            "folder_info": {"bob": folder("dda0"), "bob/Judge": folder("e3a1")},
            "people": [{"colour": "#C2185B", "name": "Bob", "username": "bob"}],
            "shared": {"files": [], "folders": [], "roles": {}},
        }),
    );
    s.on(
        Method::Get,
        "api/photos",
        json!({"folder": "", "sub": true, "all": true, "full": true, "gen": "c6.230.210", "role": "view", "enabled": true, "can_enable": false,
            "can_disable": false, "photos": [pic("p2", "pic2.jpg"), pic("p1", "pic1.jpg")], "waiting": 0, "repaired": null, "shared_folders": {}}),
    );
    s.on(
        Method::Get,
        "api/photos/people",
        json!({"can_download": false, "can_toggle": false, "download": null, "forced": false, "groups": [], "groups_total": 0, "ignored": [],
            "ignored_count": 0, "missing": [], "model": "auraface", "models": null, "note": "Off.", "notfaces": [], "notfaces_count": 0,
            "on": false, "people": [], "progress": {"all": 2, "done": 0, "eta": null, "faces": 0, "recheck": {"all": 0, "done": 0}},
            "questions": [], "questions_total": 0, "restoring": false}),
    );
    s.on(Method::Get, "api/photos/albums", json!({"albums": [], "shared": [], "shared_by_me": []}));
    s.on(Method::Get, "api/photos/places", json!({"photos": [], "tiles": null, "waiting": 0}));
    s.on(Method::Get, "api/photos/shared", json!({"albums": [], "folders": [], "next": null, "photos": []}));
    s.on(
        Method::Get,
        "api/photos/duplicates",
        json!({"enabled": true, "groups": [], "hidden": [], "hidden_offset": 0, "hidden_total": 0, "offset": 0, "restoring": false,
            "total": 0, "wasted": 0}),
    );
    s.on(Method::Delete, "api/files/*", json!({"bin": "letter.txt", "ok": true, "original": "bob/letter.txt", "space": "bob"}));
    s.with_photos(true);
    s
}

/// Drive with its list, the icons readable as in web.rs. One home screen a test: a second one in the same thread
/// starts in the dark look Photos left behind, before its fonts are there.
fn start(s: &std::rc::Rc<FakeServer>) -> Driver {
    let mut d = Driver::new(s);
    egui_extras::install_image_loaders(&d.h.ctx);
    d.frames(6);
    d
}

fn command(d: &mut Driver, key: Key) {
    d.h.key_press_modifiers(Modifiers::COMMAND, key);
    d.frames(2);
}

fn press(d: &mut Driver, key: Key) {
    d.key(key);
    d.frames(2);
}

/// What was sent to the Bin, as the addresses asked.
fn binned(s: &FakeServer) -> Vec<String> {
    s.writes().into_iter().filter(|r| r.method == Method::Delete).map(|r| r.url).collect()
}

/// From Drive to one of Photos' pages, as the app switcher and the side menu do it.
fn to_photos(d: &mut Driver, tab: Tab, person: bool) {
    let store = d.home().store.clone();
    d.home_mut().photos.set_on(&store, true);
    d.frames(2);
    d.home_mut().photos.go(tab);
    if person {
        d.home_mut().photos.alb.open = Some(Card { id: "p7".into(), name: "Sam".into(), count: 2, ..Default::default() });
    }
    d.frames(4);
    assert!(d.home().photo_folder().is_some(), "Photos is on the screen");
}

const PAGES: [(Tab, bool); 8] = [
    (Tab::People, false),
    (Tab::People, true),
    (Tab::Albums, false),
    (Tab::Places, false),
    (Tab::Events, false),
    (Tab::Duplicates, false),
    (Tab::Shared, false),
    (Tab::Drives, false),
];

/// The control: in Drive itself the same keys, read the same way, do put the list in the Bin.
#[test]
fn kittest_card612_in_drive_ctrl_a_and_delete_bin_the_list_shown() {
    let s = server();
    let mut d = start(&s);
    command(&mut d, Key::A);
    assert_eq!(d.home().selected.len(), 2, "the folder and the letter");
    press(&mut d, Key::Delete);
    assert_eq!(binned(&s), ["api/folders?path=bob%2FJudge&id=e3a1", "api/files/f1"]);
}

#[test]
fn kittest_card612_ctrl_a_and_delete_on_photos_pages_leave_drive_alone() {
    let s = server();
    let mut d = start(&s);
    for (tab, person) in PAGES {
        to_photos(&mut d, tab, person);
        command(&mut d, Key::A);
        assert_eq!(d.home().selected, [], "{tab:?} person {person}: Ctrl+A picks nothing of Drive");
        press(&mut d, Key::Delete);
        assert_eq!(binned(&s), Vec::<String>::new(), "{tab:?} person {person}");
    }
}

/// A file picked in Drive before going to Photos: no key there opens, renames, cuts, bins or leaves it.
#[test]
fn kittest_card612_a_file_picked_in_drive_is_out_of_reach_on_photos_pages() {
    let s = server();
    let mut d = start(&s);
    d.home_mut().go_folder("bob/Judge");
    d.frames(4);
    for (tab, person) in PAGES {
        d.home_mut().selected = vec![Item::File("p1".into())];
        to_photos(&mut d, tab, person);
        let writes = s.writes().len();
        for key in [Key::Delete, Key::F2, Key::Enter, Key::Backspace] {
            press(&mut d, key);
            let h = d.home();
            assert_eq!(binned(&s), Vec::<String>::new(), "{tab:?} person {person} {key:?}");
            assert!(h.renaming.is_none(), "{tab:?} person {person} {key:?}: no rename box");
            assert_eq!(h.view, Some(View::Mine("bob/Judge".into())), "{tab:?} person {person} {key:?}: Drive stays where it was");
            assert!(!h.photos.drive_viewer && h.photos.viewer.is_none(), "{tab:?} person {person} {key:?}: nothing opens");
        }
        for key in [Key::X, Key::C, Key::V] {
            command(&mut d, key);
            assert!(d.home().clipboard.is_none(), "{tab:?} person {person} {key:?}");
        }
        assert_eq!(s.writes().len(), writes, "{tab:?} person {person}: nothing was sent");
    }
}

/// Undo is for the whole app: Ctrl+Z on one of Photos' pages still brings back what was just binned.
#[test]
fn kittest_card612_ctrl_z_still_undoes_on_photos_pages() {
    let s = server();
    let mut d = start(&s);
    d.home_mut().selected = vec![Item::File("f1".into())];
    press(&mut d, Key::Delete);
    assert_eq!(binned(&s), ["api/files/f1"]);
    to_photos(&mut d, Tab::Albums, false);
    let before = s.writes().len();
    command(&mut d, Key::Z);
    let sent: Vec<String> = s.writes()[before..].iter().map(|r| r.url.clone()).collect();
    assert!(sent.iter().any(|u| u.starts_with("api/bin/restore")), "the letter is asked back: {sent:?}");
}

/// A window over Drive's list (a shared drive's Activity): Delete, F2 and Ctrl+A are not for the file behind it.
#[test]
fn kittest_card612_a_window_over_drives_list_keeps_the_keys_off_it() {
    let s = server();
    s.on(Method::Get, "api/drives/tp01/activity", json!({"activity": [], "more": false}));
    let mut d = start(&s);
    d.home_mut().selected = vec![Item::File("f1".into())];
    let team = super::drives::DriveInfo { id: "tp01".into(), name: "Team plans".into(), role: "owner".into(), members: 2, changed: 0 };
    let ctx = d.h.ctx.clone();
    d.home_mut().open_drive_activity(&ctx, &team);
    d.frames(3);
    d.expect_text("Activity in Team plans");
    press(&mut d, Key::Delete);
    press(&mut d, Key::F2);
    command(&mut d, Key::A);
    assert_eq!(binned(&s), Vec::<String>::new());
    assert!(d.home().renaming.is_none());
    assert_eq!(d.home().selected, [Item::File("f1".into())], "the choice stays as it was");
    // The control: the window closed, the same key counts again (Esc in Drive also lets go of what was picked).
    press(&mut d, Key::Escape);
    d.expect_no_text("Activity in Team plans");
    d.home_mut().selected = vec![Item::File("f1".into())];
    press(&mut d, Key::Delete);
    assert_eq!(binned(&s), ["api/files/f1"]);
}

/// A question over the photo grid (Move to Locked folder?): Delete bins nothing behind it and Esc closes
/// the question, not the ticks.
#[test]
fn kittest_card612_a_question_over_the_photo_grid_keeps_the_keys_off_it() {
    let s = server();
    let mut d = start(&s);
    to_photos(&mut d, Tab::Favourites, false);
    command(&mut d, Key::A);
    assert_eq!(d.home().photos.alb.selected.len(), 2, "Ctrl+A in the grid ticks its pictures");
    assert_eq!(d.home().selected, [], "and nothing of Drive");
    let at = super::house::targets(&d.h.ctx)["photos:tile:0"].clone();
    let at = |i: usize| at[i].as_f64().expect("a picture is drawn") as f32;
    let tile = egui::pos2(at(0), at(1));
    d.h.event(egui::Event::PointerMoved(tile));
    d.h.step();
    for pressed in [true, false] {
        d.h.event(egui::Event::PointerButton { pos: tile, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        d.h.step();
    }
    d.frames(3);
    d.click("Move to Locked folder…");
    d.frames(3);
    d.expect_text("Move to Locked folder?");
    press(&mut d, Key::Delete);
    assert_eq!(binned(&s), Vec::<String>::new());
    press(&mut d, Key::Escape);
    d.expect_no_text("Move to Locked folder?");
    assert_eq!(d.home().photos.alb.selected.len(), 2, "Esc was for the question");
    // The control: the question gone, the grid's Delete bins what is ticked.
    press(&mut d, Key::Delete);
    d.frames(3);
    assert_eq!(binned(&s).len(), 2, "{:?}", binned(&s));
}

/// A window over an opened picture: Delete, R, L and Esc are the window's, not the picture's behind it.
#[test]
fn kittest_card612_a_window_over_an_opened_picture_keeps_the_keys_off_it() {
    let s = server();
    s.on(Method::Get, "api/drives/tp01/activity", json!({"activity": [], "more": false}));
    let mut d = start(&s);
    to_photos(&mut d, Tab::Favourites, false);
    d.home_mut().photos.viewer = Some(Viewer::new(0, 2));
    d.frames(3);
    let team = super::drives::DriveInfo { id: "tp01".into(), name: "Team plans".into(), role: "owner".into(), members: 2, changed: 0 };
    let ctx = d.h.ctx.clone();
    d.home_mut().open_drive_activity(&ctx, &team);
    d.frames(3);
    d.expect_text("Activity in Team plans");
    let before = s.writes().len();
    for key in [Key::Delete, Key::R, Key::L] {
        press(&mut d, key);
        let sent: Vec<String> = s.writes()[before..].iter().map(|r| r.url.clone()).collect();
        assert_eq!(sent, Vec::<String>::new(), "{key:?}: nothing binned, nothing turned");
        assert!(!d.home().photos.pick_busy(), "{key:?}: no album picker");
        assert!(d.home().photos.viewer.is_some(), "{key:?}: the picture stays open");
    }
    press(&mut d, Key::Escape);
    d.expect_no_text("Activity in Team plans");
    assert!(d.home().photos.viewer.is_some(), "Esc closed the window, not the picture");
    // The controls: the window closed, the same keys are the picture's again (and none was kept for later).
    d.frames(3);
    assert_eq!(s.writes().len(), before, "no key pressed in the window comes after it");
    press(&mut d, Key::R);
    assert_eq!(s.writes().len(), before + 1, "R turns it: {:?}", s.writes().last().map(|r| r.url.clone()));
    press(&mut d, Key::Delete);
    d.frames(3);
    assert_eq!(binned(&s), ["api/files/p2"]);
}
