//! Card 585: a shared drive opened from Photos' side menu, for a member who doesn't own the
//! server. The answers are the real server's (photos/drive_view_tests.rs asks for the same ones),
//! in the order they come: the file list first, then the drives, then the pictures.

use serde_json::{Value, json};

use super::Home;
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
}

/// Known: a drive that really is empty says so.
#[test]
fn kittest_card585_an_empty_drive_says_so() {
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
    assert!(d.home().photos.error.is_some(), "said");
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

/// Photos for ada, who owns the server and is in the drive as `role`: her own two pictures in the
/// library, three in the drive (two in its Trip folder), and bob's space, which she may open.
fn owners_photos(role: &str, counts: Value) -> (std::rc::Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    let folders = json!(["ada", "bob", "bob/Pics", TOP, format!("{TOP}/Trip"), format!("{TOP}/Trip/Day 1")]);
    let files = json!({
        "files": [], "folders": folders, "folder_info": {}, "admin": true, "space": "ada",
        "shared": {"roles": {}, "folders": [], "files": []}, "people": [], "moving": {}, "extra_folders": [],
    });
    s.on(Method::Get, "api/files", files);
    s.on(Method::Get, "api/drives", json!({"drives": [{"id": &TOP[1..], "name": "Team", "role": role, "members": 3}], "notices": []}));
    let list_role = if starbase_design::Role::parse(role).is_some_and(|r| r.can_edit()) { "edit" } else { "view" };
    s.on_fn(Method::Get, "api/photos", move |r| {
        if r.query("counts").is_some() {
            return Reply::Json(200, counts.clone());
        }
        if drive_asked(r).is_some() {
            let mut v = listing(&["a.jpg", "b.jpg"], 0, false);
            v["role"] = json!(list_role);
            return Reply::Json(200, v);
        }
        Reply::Json(200, json!({"enabled": true, "role": "owner", "photos": [], "waiting": 0}))
    });
    s.on_fn(Method::Get, "api/photos/thumb/*", |_| Reply::Hold);
    // Move to bin asks first (photo_bin.rs): both may go, to the drive's Bin.
    s.on_fn(Method::Post, "api/files/batch", |r| match String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()).contains("ask_bin") {
        true => Reply::Json(200, json!({"may": {format!("{TOP}/a.jpg"): TOP, format!("{TOP}/b.jpg"): TOP}})),
        false => Reply::Json(202, json!({"job": "j1", "total": 2})),
    });
    let mut d = Driver::photos(&s);
    d.frames(4);
    (s, d)
}

/// `GET api/photos?counts=1` as the server says it.
fn numbers(drives: Value) -> Value {
    json!({"folders": {"ada": 2}, "favourites": 0, "total": 2, "gen": "1.1.1", "waiting": 0, "shared_folders": {}, "drive_folders": drives})
}

fn count_of(d: &Driver, row: &str) -> Option<u64> {
    d.home().photos.ftree.node(row).unwrap_or_else(|| panic!("no row {row}")).count
}

/// The one row drawn as open.
fn chosen(d: &Driver) -> Option<String> {
    d.home().photos.ftree.selected.clone()
}

/// Opens a folder as a click on its row does.
fn open_folder(d: &mut Driver, path: &str) {
    let ctx = egui::Context::default();
    d.home_mut().photo_nav.tree_open = true;
    d.home_mut().photo_open_tree_folder(&ctx, path);
    d.frames(4);
}

/// Card 585b: the drive's rows have their numbers, folders inside included; All photos and My files
/// don't count them; the drive is one row, not another one under Everyone's files; and an account's
/// row, whose pictures the library no longer holds (card 548), says no number, never 0.
#[test]
fn kittest_card585_a_drives_row_has_its_number() {
    let trip = format!("{TOP}/Trip");
    let (_s, d) = owners_photos("manager", numbers(json!({ TOP: 1, (trip.as_str()): 2 })));
    assert_eq!((count_of(&d, &format!("d:{TOP}")), count_of(&d, &format!("d:{trip}"))), (Some(3), Some(2)));
    assert_eq!(count_of(&d, "ada"), Some(2), "My files counts its own only");
    assert_eq!(d.home().photos.counts.iter().flatten().map(|(_, n)| n).sum::<u64>(), 2, "All photos too");
    let everyones: Vec<&str> = d.home().photos.ftree.nodes.iter().map(|n| n.id.as_str()).filter(|id| id.starts_with("e:")).collect();
    assert_eq!(everyones, ["e:", "e:bob", "e:bob/Pics"], "no second row for the drive");
    assert_eq!((count_of(&d, "e:bob"), count_of(&d, "e:")), (None, None));
}

/// A server that doesn't say (or hasn't yet): no number on the drive's row, never 0.
#[test]
fn kittest_card585_an_unknown_number_is_not_zero() {
    let mut v = numbers(json!({}));
    v.as_object_mut().unwrap().remove("drive_folders");
    let (_s, d) = owners_photos("manager", v);
    assert_eq!(count_of(&d, "ada"), Some(2), "control: the numbers are here");
    assert_eq!(count_of(&d, &format!("d:{TOP}")), None);
}

#[test]
fn kittest_card585_a_drive_known_to_be_empty_says_zero() {
    let (_s, d) = owners_photos("manager", numbers(json!({})));
    assert_eq!(count_of(&d, &format!("d:{TOP}")), Some(0), "known to be empty");
}

/// The open folder is the chosen row, in a drive and under Everyone's files too, and the choice
/// moves along to the next folder and back to My files.
#[test]
fn kittest_card585_the_open_drive_is_the_chosen_row() {
    let trip = format!("{TOP}/Trip");
    let (_s, mut d) = owners_photos("manager", numbers(json!({ TOP: 1, (trip.as_str()): 2 })));
    for (path, row) in [(TOP, format!("d:{TOP}")), (trip.as_str(), format!("d:{trip}")), ("bob/Pics", "e:bob/Pics".into()), ("ada", "ada".into())] {
        open_folder(&mut d, path);
        assert_eq!(chosen(&d), Some(row), "{path} is open");
    }
}

/// "Include subfolders" works in a drive that has folders with pictures, and in somebody else's
/// folder; in a drive's folder without any it stays off and says why.
#[test]
fn kittest_card585_include_subfolders_works_in_a_drive() {
    let trip = format!("{TOP}/Trip");
    let (_s, mut d) = owners_photos("manager", numbers(json!({ TOP: 1, (trip.as_str()): 2 })));
    for (path, works) in [(TOP, true), (trip.as_str(), false), ("bob", true), ("bob/Pics", false)] {
        open_folder(&mut d, path);
        assert_eq!(d.home().head_shown["switch"]["enabled"], json!(works), "{path}: {}", d.home().head_shown);
    }
    open_folder(&mut d, TOP);
    d.expect_text("3 pictures");
}

/// S3: somebody who can only view a drive is offered nothing the server would refuse: no Move to
/// bin, Move, Share or turning, by the bar, the menu or a key. Looking and downloading stay. An
/// Editor has them all, and so does the Viewer again in a folder of their own.
fn changes_offered(role: &str, may: bool) {
    let (s, mut d) = owners_photos(role, numbers(json!({ TOP: 2 })));
    open_folder(&mut d, TOP);
    assert_eq!(d.home().photos.pics.len(), 2, "control");
    select_all(&mut d);
    let offered = d.home().head_shown["selection"].clone();
    assert_eq!(offered["count"], json!(2), "{role}: {offered}");
    for a in offered["actions"].as_array().expect("actions") {
        let want = may || matches!(a["name"].as_str(), Some("download" | "Download" | "copy-to-mine"));
        assert_eq!(a["enabled"], json!(want), "{role}: {a}");
    }
    d.key(egui::Key::Delete);
    d.frames(3);
    assert_eq!(d.home().photos.pics.len(), 2, "{role}: Delete alone moves nothing");
    let yes = crate::house::targets(&d.h.ctx).get("photos-bin:ok").cloned();
    assert_eq!(yes.is_some(), may, "{role}: the question");
    if let Some(r) = yes {
        d.click_at(egui::pos2(r[0].as_f64().unwrap() as f32, r[1].as_f64().unwrap() as f32));
        d.frames(3);
        assert_eq!(d.home().photos.pics.len(), 0, "{role}: after the yes");
    }
    assert_eq!(!s.writes().is_empty(), may, "{role}: what was sent");
}

#[test]
fn kittest_card585_a_viewer_of_a_drive_is_offered_no_changes() {
    changes_offered("viewer", false);
}

/// The control: an Editor has them all.
#[test]
fn kittest_card585_an_editor_of_a_drive_is_offered_the_changes() {
    changes_offered("editor", true);
}

/// The open picture too: a Viewer's bar has no Edit, Share or bin and its menu no turning, and the
/// keys for them do nothing. Download stays.
fn changes_in_the_open_picture(role: &str, may: bool) {
    let (s, mut d) = owners_photos(role, numbers(json!({ TOP: 2 })));
    open_folder(&mut d, TOP);
    let ctx = d.h.ctx.clone();
    let Home { photos, store, .. } = d.home_mut();
    photos.act(&ctx, store, crate::home::photos::Act::Open, vec!["a.jpg".into()], Some(0));
    d.frames(3);
    let drawn = |d: &Driver, name: &str| crate::house::targets(&d.h.ctx).get(name).is_some();
    // Share is drawn in a browser only (the drive's real-click script reads it there).
    for key in ["viewer:edit", "viewer:bin"] {
        assert_eq!(drawn(&d, key), may, "{role}: {key}");
    }
    d.home_mut().photos.viewer.as_mut().expect("the picture is open").menu = true;
    d.frames(3);
    assert!(drawn(&d, "viewer:more:slideshow"), "{role}: control: the menu is open");
    for key in ["viewer:more:rotate-left", "viewer:more:rotate-right"] {
        assert_eq!(drawn(&d, key), may, "{role}: {key}");
    }
    d.home_mut().photos.viewer.as_mut().expect("the picture is open").menu = false;
    d.frames(2);
    d.key(egui::Key::R);
    d.key(egui::Key::Delete);
    d.frames(3);
    assert_eq!(!s.writes().is_empty(), may, "{role}: what the keys sent");
}

#[test]
fn kittest_card585_a_viewers_open_picture_has_no_changes() {
    changes_in_the_open_picture("viewer", false);
}

/// The control: an Editor has them all.
#[test]
fn kittest_card585_an_editors_open_picture_has_the_changes() {
    changes_in_the_open_picture("editor", true);
}

fn select_all(d: &mut Driver) {
    let ctx = egui::Context::default();
    let Home { photos, store, .. } = d.home_mut();
    photos.act(&ctx, store, crate::home::photos::Act::SelectAll, Vec::new(), None);
    d.frames(2);
}
