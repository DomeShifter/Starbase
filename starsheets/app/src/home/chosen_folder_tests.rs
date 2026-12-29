//! Card 535: in Drive, what is done to a folder is done to the folder the person chose. The page
//! is driven with keys and clicks; the fake server answers as the real one does
//! (server: folder_ident_tests.rs).

use serde_json::{Value, json};

use super::driver::{Driver, FakeServer, Reply, Req};
use super::{Item, View};
use crate::store::Method;

const TRIP: &str = "ada/Trip";

/// Ada's list: her Trip and Other (with these ids) and a file.
fn list(folders: &[(&str, &str)]) -> Value {
    let mut info = serde_json::Map::new();
    let mut paths = vec!["ada".to_string()];
    info.insert("ada".into(), json!({"id": "home", "owner": "ada", "role": "owner"}));
    for (p, id) in folders {
        paths.push((*p).into());
        info.insert((*p).into(), json!({"id": id, "owner": "ada", "role": "owner", "shared": false, "starred": false}));
    }
    json!({"files": [{"id": "f1", "name": "a.txt", "folder": "ada", "size": 1, "modified": 1, "owner": "ada", "role": "owner", "version": "1-1"}],
        "folders": paths, "folder_info": info, "admin": false, "space": "ada", "people": [], "moving": {}, "extra_folders": [],
        "shared": {"roles": {}, "folders": [], "files": []}})
}

const FIRST: &[(&str, &str)] = &[(TRIP, "old"), ("ada/Other", "oth")];
/// Somebody renamed Trip to Mine and made another Trip.
const THEN: &[(&str, &str)] = &[(TRIP, "new"), ("ada/Mine", "old"), ("ada/Other", "oth")];

fn drive(folders: &[(&str, &str)]) -> (std::rc::Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", list(folders));
    let mut d = Driver::at_folder(&s, "ada");
    assert_eq!(d.home().view, Some(View::Mine("ada".into())));
    d.frames(2);
    (s, d)
}

/// A new list comes in.
fn relist(s: &FakeServer, d: &mut Driver, folders: &[(&str, &str)]) {
    s.on(Method::Get, "api/files", list(folders));
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.frames(4);
}

/// The item for `path` as the page shows it.
fn item(d: &Driver, path: &str) -> Item {
    let at = |i: &Item| d.home().item_path(i).as_deref() == Some(path);
    d.home().shown_order().iter().find(|i| at(i)).cloned().unwrap_or_else(|| panic!("{path} is not shown"))
}

fn choose(d: &mut Driver, path: &str) {
    let it = item(d, path);
    d.home_mut().selected = vec![it];
    d.frames(1);
}

/// The requests that change a folder, as (path, the folder's id).
fn folder_writes(s: &FakeServer) -> Vec<(String, Option<String>)> {
    s.writes().iter().filter(|r: &&Req| r.path().starts_with("api/folders")).map(|r| (r.path().to_string(), r.query("id"))).collect()
}

fn said(d: &Driver) -> String {
    d.home().error.clone().unwrap_or_default()
}

/// The page let go of Trip and says so.
fn let_go(s: &FakeServer, d: &Driver, what: &str) {
    assert!(said(d).contains("\u{201c}Trip\u{201d} has changed"), "{what}: names the folder: {:?}", said(d));
    assert_eq!(folder_writes(s), [], "{what}: nothing was sent");
}

#[test]
fn kittest_card535_delete_rename_move_and_copy_send_the_id_of_the_chosen_folder() {
    let old = |route: &str| vec![(route.to_string(), Some("old".to_string()))];
    // Delete with the key.
    let (s, mut d) = drive(FIRST);
    choose(&mut d, TRIP);
    d.key(egui::Key::Delete);
    d.frames(2);
    assert_eq!(folder_writes(&s), old("api/folders"));
    // Rename: F2, type, Enter.
    let (s, mut d) = drive(FIRST);
    choose(&mut d, TRIP);
    d.key(egui::Key::F2);
    d.frames(3);
    d.type_text("Trip 2");
    d.frames(1);
    d.key(egui::Key::Enter);
    d.frames(2);
    assert_eq!(folder_writes(&s), old("api/folders/rename"));
    // Cut or copy, then paste; the drop of a drag ends in the same `send_to`.
    for (cut, route) in [(true, "api/folders/move"), (false, "api/folders/copy")] {
        let (s, mut d) = drive(FIRST);
        let (it, ctx) = (item(&d, TRIP), d.h.ctx.clone());
        d.home_mut().set_clipboard(&ctx, vec![it], cut);
        d.home_mut().paste_into(&ctx, "ada/Other".into());
        d.frames(2);
        assert_eq!(folder_writes(&s), old(route));
    }
    // The side menu's name box.
    let (s, mut d) = drive(FIRST);
    tree_rename(&mut d);
    d.type_text("Trip 3");
    d.frames(1);
    d.key(egui::Key::Enter);
    d.frames(2);
    assert_eq!(folder_writes(&s), old("api/folders/rename"));
    assert_eq!(said(&d), "", "no message in normal use");
}

/// Trip's row in the side menu, once My files is open there.
fn tree_row(d: &mut Driver) -> egui::Pos2 {
    d.home_mut().ftree.expanded.insert("m:ada".into());
    d.frames(4);
    centre(d, &format!("drive:tree:row:m:{TRIP}"))
}

/// The middle of a control on screen.
fn centre(d: &Driver, name: &str) -> egui::Pos2 {
    let all = crate::house::targets(&d.h.ctx);
    let c = all.get(name).unwrap_or_else(|| panic!("{name} is not on screen: {all}"));
    egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32)
}

/// Right-click on Trip in the side menu, then Rename.
fn tree_rename(d: &mut Driver) {
    let at = tree_row(d);
    click(d, at, egui::PointerButton::Secondary);
    let row = d.home().menu_rects.iter().find(|(l, _)| l == "Rename").expect("Rename in the menu").1;
    click(d, row.center(), egui::PointerButton::Primary);
    assert!(d.home().ftree.renaming.is_some(), "control: the name box is open");
}

fn click(d: &mut Driver, at: egui::Pos2, button: egui::PointerButton) {
    d.h.event(egui::Event::PointerMoved(at));
    d.frames(2);
    for pressed in [true, false] {
        d.h.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE });
        d.frames(3);
    }
}

fn right_click(d: &mut Driver, at: egui::Pos2) {
    click(d, at, egui::PointerButton::Secondary);
    assert!(egui::Popup::is_any_open(&d.h.ctx), "control: the menu is open");
}

/// Everything that holds the folder lets go of it when another one has its name, also when there
/// was a list in between without the folder.
#[test]
fn kittest_card535_a_replaced_folder_is_let_go_of_and_named() {
    type Open = fn(&mut Driver);
    type Closed = fn(&Driver) -> bool;
    let held: [(&str, Open, Closed); 10] = [
        ("selection", |d| choose(d, TRIP), |d| d.home().selected.is_empty()),
        (
            "cut",
            |d| {
                let (it, ctx) = (item(d, TRIP), d.h.ctx.clone());
                d.home_mut().set_clipboard(&ctx, vec![it], true);
            },
            |d| d.home().clipboard.is_none(),
        ),
        ("drag", |d| d.home_mut().dragging = Some(vec![item(d, TRIP)]), |d| d.home().dragging.is_none()),
        (
            "name box",
            |d| {
                choose(d, TRIP);
                d.key(egui::Key::F2);
                d.frames(3);
                d.type_text("Typed");
            },
            |d| d.home().renaming.is_none(),
        ),
        ("name box in the side menu", tree_rename, |d| d.home().ftree.renaming.is_none()),
        (
            "Move to",
            |d| {
                let (it, ctx) = (item(d, TRIP), d.h.ctx.clone());
                d.home_mut().open_move_to(&ctx, &it, vec![it.clone()], true);
            },
            |d| d.home().moves.move_to.is_none(),
        ),
        (
            "the owner question",
            |d| {
                let it = item(d, TRIP);
                d.home_mut().moves.pending_move = Some(super::PendingMove { items: vec![it], to: "bob/x".into(), owner: "bob".into() });
            },
            |d| d.home().moves.pending_move.is_none(),
        ),
        (
            "the shared drive question",
            |d| {
                d.server.on_fn(Method::Get, "api/drives/*", |_| Reply::Hold);
                let (it, ctx) = (item(d, TRIP), d.h.ctx.clone());
                d.home_mut().really_send(&ctx, vec![it], "+0d5e8a41c2b7", true);
            },
            |d| d.home().moves.drive_move.is_none(),
        ),
        (
            "right-click menu",
            |d| {
                let at = centre(d, "item:Trip");
                right_click(d, at);
            },
            |d| !egui::Popup::is_any_open(&d.h.ctx),
        ),
        (
            "right-click menu in the side menu",
            |d| {
                let at = tree_row(d);
                right_click(d, at);
            },
            |d| !egui::Popup::is_any_open(&d.h.ctx),
        ),
    ];
    for (what, open, closed) in held {
        let (s, mut d) = drive(FIRST);
        open(&mut d);
        assert!(!closed(&d), "{what}: control: it is open");
        // The same list again, and one in which only another folder changed: nothing happens.
        relist(&s, &mut d, FIRST);
        relist(&s, &mut d, &[(TRIP, "old"), ("ada/Other", "oth2")]);
        assert!(!closed(&d) && said(&d).is_empty(), "{what}: stays, no message: {:?}", said(&d));
        relist(&s, &mut d, THEN);
        assert!(closed(&d), "{what}: let go");
        let_go(&s, &d, what);
        d.key(egui::Key::Delete);
        d.key(egui::Key::Enter);
        d.frames(2);
        assert_eq!(folder_writes(&s), [], "{what}: nothing is done to the other Trip");
    }
    let (s, mut d) = drive(FIRST);
    choose(&mut d, TRIP);
    relist(&s, &mut d, &[("ada/Mine", "old"), ("ada/Other", "oth")]);
    relist(&s, &mut d, THEN);
    assert!(d.home().selected.is_empty(), "also after a list without the folder");
    let_go(&s, &d, "a list in between");
}

/// Of several things chosen, only the replaced folder goes.
#[test]
fn kittest_card535_the_other_chosen_things_stay_chosen() {
    let (s, mut d) = drive(FIRST);
    let all = vec![item(&d, TRIP), item(&d, "ada/Other"), Item::File("f1".into())];
    d.home_mut().selected = all.clone();
    relist(&s, &mut d, THEN);
    assert_eq!(d.home().selected, all[1..]);
    let_go(&s, &d, "one of three");
}

/// The rows of one folder, asked for on their own, count as a new list too.
#[test]
fn kittest_card535_the_rows_of_one_folder_let_go_too() {
    let (s, mut d) = drive(FIRST);
    choose(&mut d, TRIP);
    let mut v = list(THEN);
    v["folders"].as_array_mut().expect("folders").remove(0);
    v["lazy"] = json!("ada");
    d.home_mut().inbox.borrow_mut().push(super::Reply::Lazy(0, v));
    d.frames(2);
    assert_eq!(d.home().selected, []);
    let_go(&s, &d, "one folder's rows");
}

/// The page has not noticed: the server refuses, and the page shows its words.
#[test]
fn kittest_card535_a_refusal_is_shown() {
    let (s, mut d) = drive(FIRST);
    s.on_fn(Method::Delete, "api/folders", |r| {
        if r.query("id").as_deref() == Some("new") {
            Reply::Json(200, json!({"bin": "Trip", "space": "ada"}))
        } else {
            Reply::Json(409, json!({"error": "\u{201c}Trip\u{201d} has been moved or renamed since, so it was left where it is."}))
        }
    });
    choose(&mut d, TRIP);
    d.key(egui::Key::Delete);
    d.frames(4);
    assert!(said(&d).contains("\u{201c}Trip\u{201d}"), "{:?}", said(&d));
}

/// Folders the server gives no id for (no accounts): as before, by path alone, and lists that
/// come in change nothing.
#[test]
fn kittest_card535_folders_without_an_id_work_by_path() {
    let bare: &[(&str, &str)] = &[(TRIP, ""), ("ada/Other", "")];
    let (s, mut d) = drive(bare);
    choose(&mut d, TRIP);
    relist(&s, &mut d, bare);
    d.key(egui::Key::Delete);
    d.frames(2);
    assert_eq!(folder_writes(&s), [("api/folders".to_string(), None)]);
    assert_eq!(said(&d), "");
}

/// A folder just made is named with the id the server gave it.
#[test]
fn kittest_card535_a_new_folder_is_named_by_its_own_id() {
    let (s, mut d) = drive(FIRST);
    s.on(Method::Post, "api/folders", json!({"path": "ada/New folder", "id": "made"}));
    s.on(Method::Get, "api/files", list(&[(TRIP, "old"), ("ada/New folder", "made"), ("ada/Other", "oth")]));
    let ctx = d.h.ctx.clone();
    d.home_mut().new_folder_in(&ctx, "ada", false);
    d.frames(6);
    assert!(d.home().renaming.is_some(), "control: its name box is open");
    d.type_text("Named");
    d.frames(1);
    d.key(egui::Key::Enter);
    d.frames(2);
    let w = folder_writes(&s);
    assert_eq!(w.last(), Some(&("api/folders/rename".to_string(), Some("made".to_string()))), "{w:?}");
}

/// A refused Copy, in Drive and in a Photos folder: the page shows the server's words and reads the list
/// again, because what it shows is not what is there. Several refused at once make no pile of reads, and
/// with no answer at all (offline) there is nothing to read.
#[test]
fn kittest_card535_a_refused_copy_reads_the_list_again() {
    let words = "\u{201c}Trip\u{201d} has been moved or renamed since, so it was left where it is.";
    for (photos, n) in [(false, 1), (false, 5), (true, 1)] {
        let (s, mut d) = drive(FIRST);
        s.on_fn(Method::Post, "api/folders/copy", move |_| Reply::Json(409, json!({"error": words})));
        let (it, ctx) = (item(&d, TRIP), d.h.ctx.clone());
        d.home_mut().set_clipboard(&ctx, vec![it; n], false);
        let before = s.sent(Method::Get, "api/files").len();
        // With no file in it a list being read looks like one that failed: the words must still come.
        let mut then = list(THEN);
        then["files"] = json!([]);
        d.home_mut().files.clear();
        s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
        if photos {
            d.home_mut().photo_paste_from = d.home().clipboard.clone();
            d.home_mut().photo_paste_own(&ctx, "ada/Other".into(), "mine");
        } else {
            d.home_mut().paste_into(&ctx, "ada/Other".into());
        }
        d.frames(3);
        assert_eq!(folder_writes(&s).len(), n, "control: the copy was asked for");
        assert!(d.home().load_failed.is_none(), "photos {photos}, {n} refused: no page saying the list failed while it is read");
        s.on(Method::Get, "api/files", then.clone());
        assert_eq!(s.answer_held("api/files", |_| Reply::Json(200, then.clone())), 1, "photos {photos}, {n} refused: one read is out");
        d.frames(3);
        let reads = s.sent(Method::Get, "api/files").len() - before;
        assert!((1..=2).contains(&reads), "photos {photos}, {n} refused: {reads} reads of the list");
        assert!(d.home().folder("ada/Mine").is_some(), "photos {photos}: the page shows what is there now");
        assert!(said(&d).contains("\u{201c}Trip\u{201d}"), "photos {photos}: and why nothing was copied: {:?}", said(&d));
    }
    let (s, mut d) = drive(FIRST);
    let (it, ctx) = (item(&d, TRIP), d.h.ctx.clone());
    d.home_mut().set_clipboard(&ctx, vec![it], false);
    let before = s.sent(Method::Get, "api/files").len();
    s.set_down();
    d.home_mut().paste_into(&ctx, "ada/Other".into());
    d.frames(6);
    assert_eq!(s.sent(Method::Get, "api/files").len(), before, "offline: no read");
    assert!(!said(&d).is_empty(), "offline: it says so");
}
