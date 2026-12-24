//! Card 607: a person's page has the normal photo actions. The whole home screen against a server
//! that keeps what was binned, put back and starred; its answers have the fields of the real
//! `GET /api/photos/people`, `people/ID`, `people/ID/faces`, `DELETE /api/files/ID` and `api/bin/restore`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::super::batch::BatchAsk;
use super::super::driver::{Driver, FakeServer, Reply, Req};
use super::albums::Tab;
use crate::house;
use crate::store::Method;

/// The person's pictures, newest first, with the faces in them: two of the faces are in `a`.
const PICS: [(&str, &[i64]); 4] = [("a", &[11, 12]), ("b", &[13]), ("c", &[14]), ("d", &[15])];

struct World {
    /// The page's key: a named person ("p1") or a group ("g7").
    key: &'static str,
    binned: RefCell<BTreeSet<String>>,
    starred: RefCell<BTreeSet<String>>,
    /// Pictures put back that the server hasn't indexed yet, and the reads until it has.
    late: RefCell<BTreeSet<String>>,
    late_reads: Cell<u32>,
    /// A picture the person's answer leaves out though a face in it is listed.
    unlisted: Cell<&'static str>,
    refuse_bin: Cell<bool>,
    hold: Cell<bool>,
    /// The bin of picture `a` waits for its answer.
    hold_bin: Cell<bool>,
    server: Rc<FakeServer>,
}

impl World {
    fn name(&self) -> &'static str {
        if self.key.starts_with('p') { "Ann" } else { "" }
    }

    fn here(&self) -> Vec<(&'static str, &'static [i64])> {
        PICS.into_iter().filter(|(id, _)| !self.binned.borrow().contains(*id) && !self.late.borrow().contains(*id)).collect()
    }

    fn faces(&self) -> Vec<Value> {
        let face = |id: &str, f: i64| json!({"face": f, "id": id, "v": format!("v{id}"), "box": [0.1, 0.1, 0.2, 0.2], "suggest": null, "grp": null});
        self.here().into_iter().flat_map(|(id, fs)| fs.iter().map(move |f| face(id, *f))).collect()
    }

    /// `GET people/ID`.
    fn person(&self) -> Reply {
        if self.late_reads.get() > 0 {
            self.late_reads.set(self.late_reads.get() - 1);
        } else {
            self.late.borrow_mut().clear();
        }
        let here = self.here();
        if here.is_empty() {
            return Reply::Json(404, json!({"error": "No such person or group."}));
        }
        let photos: Vec<Value> = here
            .iter()
            .filter(|(id, _)| *id != self.unlisted.get())
            .map(|(id, _)| {
                json!({"id": id, "name": format!("{id}.jpg"), "folder": "ada/Trips", "media": "image/jpeg", "size": 9, "modified": 5, "state": "ready",
                    "v": format!("v{id}"), "taken": "2024-05-01T10:00:00", "width": 300, "height": 200, "starred": self.starred.borrow().contains(*id)})
            })
            .collect();
        let faces = self.faces();
        Reply::Json(
            200,
            json!({"id": self.key, "name": self.name(), "waiting": 0, "faces_total": faces.len(), "photos_total": photos.len(), "to_check": 0,
                "sure_line": 60, "version": format!("{:?}", here), "cover": faces[0], "faces": faces, "photos": photos}),
        )
    }

    fn people(&self) -> Value {
        let n = self.here().len();
        let card = json!([{"id": self.key, "name": self.name(), "count": n, "cover": self.faces().first()}]);
        let (people, groups) = if self.key.starts_with('p') { (card, json!([])) } else { (json!([]), card) };
        json!({"on": true, "can_toggle": true, "missing": [], "progress": {"done": 4, "all": 4, "faces": 5}, "people": people, "groups": groups,
            "groups_total": 1, "questions": [], "questions_total": 0, "ignored": [], "notfaces": []})
    }

    fn reads(&self) -> usize {
        self.server.sent(Method::Get, &format!("api/photos/people/{}", self.key)).len()
    }
}

fn body(r: &Req) -> Value {
    serde_json::from_slice(r.body.as_deref().unwrap_or_default()).unwrap_or_default()
}

/// Ada looking at the page of `key` (the list first, then a click on the card).
fn page_of(key: &'static str) -> (Rc<World>, Driver) {
    let server = FakeServer::new();
    let w = Rc::new(World {
        key,
        binned: Default::default(),
        starred: Default::default(),
        late: Default::default(),
        late_reads: Default::default(),
        unlisted: Default::default(),
        refuse_bin: Default::default(),
        hold: Default::default(),
        hold_bin: Default::default(),
        server: server.clone(),
    });
    server.on(
        Method::Get,
        "api/files",
        json!({"admin": true, "extra_folders": [], "files": [],
            "folder_info": {"ada": {"id": "62d0cbcfad5e9b4f", "owner": "ada", "role": "owner", "shared": false}},
            "folders": ["ada", "ada/Trips"], "people": [{"name": "Ada", "username": "ada"}],
            "shared": {"files": [], "folders": [], "roles": {}}, "space": "ada"}),
    );
    server.on(Method::Get, "api/photos", json!({"enabled": true, "photos": [], "waiting": 0, "months": []}));
    server.on(Method::Get, "api/photos/albums", json!({"albums": []}));
    let x = w.clone();
    server.on_fn(Method::Get, "api/photos/people", move |_| Reply::Json(200, x.people()));
    let x = w.clone();
    server.on_fn(Method::Get, &format!("api/photos/people/{key}"), move |_| if x.hold.get() { Reply::Hold } else { x.person() });
    let x = w.clone();
    server.on_fn(Method::Get, &format!("api/photos/people/{key}/faces"), move |_| {
        let f = x.faces();
        Reply::Json(200, json!({"total": f.len(), "from": 0, "sort": "sure", "version": "f", "faces": f}))
    });
    for (id, _) in PICS {
        let x = w.clone();
        server.on_fn(Method::Delete, &format!("api/files/{id}"), move |_| {
            if x.hold_bin.get() {
                return Reply::Hold;
            }
            if x.refuse_bin.get() {
                return Reply::Json(403, json!({"error": "You can only look at this file."}));
            }
            x.binned.borrow_mut().insert(id.into());
            Reply::Json(200, json!({"ok": true, "bin": id, "original": format!("ada/Trips/{id}.jpg"), "space": "ada"}))
        });
        let x = w.clone();
        server.on_fn(Method::Post, &format!("api/files/{id}/star"), move |r| {
            let mut s = x.starred.borrow_mut();
            if body(r)["on"] == true {
                s.insert(id.into())
            } else {
                s.remove(id)
            };
            Reply::Json(200, json!({"ok": true}))
        });
    }
    let x = w.clone();
    server.on_fn(Method::Post, "api/bin/restore", move |r| {
        let id = r.query("name").unwrap();
        x.binned.borrow_mut().remove(&id);
        x.late.borrow_mut().insert(id);
        x.late_reads.set(3);
        Reply::Json(200, json!({"ok": true}))
    });
    let mut d = Driver::photos(&server);
    d.home_mut().photos.go(Tab::People);
    d.frames(4);
    press(&mut d, "person:0");
    d.frames(4);
    assert_eq!(listed(&d), ["a", "b", "c", "d"], "the page is open");
    (w, d)
}

fn press(d: &mut Driver, name: &str) {
    let t = house::targets(&d.h.ctx);
    let c = t.get(name).unwrap_or_else(|| panic!("no {name} on screen; there are {:?}", t.as_object().unwrap().keys().collect::<Vec<_>>()));
    let at = egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32);
    d.click_at(at);
    d.frames(3);
}

fn on_screen(d: &Driver, name: &str) -> bool {
    house::targets(&d.h.ctx).get(name).is_some()
}

/// Exactly `label` is on screen (the side menu may have it too, or a longer one).
fn says(d: &Driver, label: &str) {
    assert!(d.count_text(label) > 0, "expected {label:?} on screen");
}

/// The pictures of the page's Photos tab.
fn listed(d: &Driver) -> Vec<String> {
    d.home().photos.pics.iter().map(|p| p.id.clone()).collect()
}

fn starred(d: &Driver) -> Vec<String> {
    d.home().photos.pics.iter().filter(|p| p.starred).map(|p| p.id.clone()).collect()
}

/// (Photos N, Faces N) of the page.
fn counts(d: &Driver) -> (usize, usize) {
    let p = &d.home().photos.alb.ppl.test_state()["page"];
    (p["photos_total"].as_u64().unwrap() as usize, p["faces_total"].as_u64().unwrap() as usize)
}

/// Ticks pictures by place, the first with its round box.
fn tick(d: &mut Driver, places: &[usize]) {
    for (n, i) in places.iter().enumerate() {
        if n > 0 {
            press(d, &format!("photos:tile:{i}"));
            continue;
        }
        // Nothing is ticked yet: Ctrl+A, then the others off, as a plain click would open the picture.
        d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        d.frames(2);
        for k in (0..listed(d).len()).filter(|k| *k != *i) {
            press(d, &format!("photos:tile:{k}"));
        }
    }
    assert_eq!(d.home().photos.alb.selected.len(), places.len());
}

fn binned(w: &World) -> Vec<String> {
    let mut v: Vec<String> = w.server.requests().iter().filter(|r| r.method == Method::Delete).map(|r| r.url.clone()).collect();
    v.sort();
    v
}

#[test]
fn the_photos_tab_has_all_photos_own_bar_with_not_in_these_under_more() {
    the_photos_tab_has_all_photos_own_bar_with_not_in_these_under_more_on("p1", "Ann isn't in these…");
}

#[test]
fn the_photos_tab_has_all_photos_own_bar_with_not_in_these_under_more_without_a_name() {
    the_photos_tab_has_all_photos_own_bar_with_not_in_these_under_more_on("g7", "this person isn't in these…");
}

fn the_photos_tab_has_all_photos_own_bar_with_not_in_these_under_more_on(key: &'static str, words: &str) {
    let (_, mut d) = page_of(key);
    tick(&mut d, &[0, 1]);
    says(&d, "2 selected");
    for label in ["Select all", "Add to album", "Favourite", "Download", "Move to bin"] {
        says(&d, label);
    }
    d.expect_no_text(words);
    press(&mut d, "photos:sel:more");
    for label in ["Share", "Info", words] {
        says(&d, label);
    }
    press(&mut d, "people:photos-not");
    assert_eq!(d.home().photos.alb.ppl.test_state()["fix"]["dialog_photos"], json!(["a", "b"]), "it asks about the ticked pictures");
    assert!(on_screen(&d, "people:remove-yes"));
}

#[test]
fn bin_takes_exactly_the_ticked_ones_and_undo_brings_exactly_those_back() {
    bin_takes_exactly_the_ticked_ones_and_undo_brings_exactly_those_back_on("p1");
}

#[test]
fn bin_takes_exactly_the_ticked_ones_and_undo_brings_exactly_those_back_without_a_name() {
    bin_takes_exactly_the_ticked_ones_and_undo_brings_exactly_those_back_on("g7");
}

fn bin_takes_exactly_the_ticked_ones_and_undo_brings_exactly_those_back_on(key: &'static str) {
    let (w, mut d) = page_of(key);
    tick(&mut d, &[0, 1]);
    press(&mut d, "photos:sel:move-to-bin");
    assert_eq!(binned(&w), ["api/files/a", "api/files/b"]);
    assert_eq!((listed(&d), counts(&d)), (vec!["c".into(), "d".into()], (2, 2)), "tiles and counts say so");
    d.frames(20); // 5 s: the message with Undo stays 8
    assert_eq!((listed(&d), counts(&d)), (vec!["c".into(), "d".into()], (2, 2)), "and go on saying so");
    press(&mut d, "message-bar:action");
    let mut back: Vec<_> = w.server.sent(Method::Post, "api/bin/restore").iter().map(|r| r.query("name").unwrap()).collect();
    back.sort();
    assert_eq!(back, ["a", "b"]);
    // The server lists them a few seconds after it answered; the open page follows by itself.
    d.frames(80);
    assert_eq!((listed(&d), counts(&d)), (vec!["a".into(), "b".into(), "c".into(), "d".into()], (4, 5)));
    let reads = w.reads();
    d.frames(80);
    assert_eq!(w.reads(), reads, "and then it stops asking");
}

#[test]
fn a_bin_the_server_refuses_puts_the_picture_back_on_the_page() {
    let (w, mut d) = page_of("p1");
    w.refuse_bin.set(true);
    tick(&mut d, &[1]);
    press(&mut d, "photos:sel:move-to-bin");
    assert_eq!(binned(&w), ["api/files/b"]);
    d.frames(6);
    assert_eq!((listed(&d).len(), counts(&d)), (4, (4, 5)));
}

#[test]
fn with_their_last_picture_in_the_bin_the_page_stays_for_undo() {
    let (_, mut d) = page_of("p1");
    tick(&mut d, &[0, 1, 2, 3]);
    press(&mut d, "photos:sel:move-to-bin");
    d.frames(6);
    assert_eq!((listed(&d).len(), counts(&d)), (0, (0, 0)));
    d.expect_text("No pictures of Ann yet");
    d.expect_no_text("No such person or group.");
    press(&mut d, "message-bar:action");
    d.frames(80);
    assert_eq!((listed(&d).len(), counts(&d)), (4, (4, 5)));
}

#[test]
fn an_answer_from_before_the_last_bin_never_brings_a_picture_back() {
    let (w, mut d) = page_of("p1");
    w.hold.set(true);
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:move-to-bin");
    let Reply::Json(_, old) = w.person() else { unreachable!() };
    assert_eq!(old["photos"].as_array().unwrap().len(), 3, "a read that still has b");
    w.hold.set(false);
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:move-to-bin");
    d.frames(4);
    assert_eq!(binned(&w), ["api/files/a", "api/files/b"]);
    assert!(w.server.answer_held("api/photos/people/p1", |_| Reply::Json(200, old.clone())) >= 1, "the late answer lands now");
    d.frames(4);
    assert_eq!((listed(&d), counts(&d)), (vec!["c".into(), "d".into()], (2, 2)));
}

#[test]
fn a_read_that_fails_leaves_the_page_as_it_was() {
    let (w, mut d) = page_of("p1");
    w.hold.set(true);
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:move-to-bin");
    assert_eq!(w.server.answer_held("api/photos/people/p1", |_| Reply::Json(500, json!({"error": "couldn't read the faces"}))), 1);
    d.frames(4);
    assert_eq!((listed(&d), counts(&d)), (vec!["b".into(), "c".into(), "d".into()], (3, 3)));
}

#[test]
fn favourite_stars_the_ticked_ones_and_undo_after_a_new_read_still_knows_them() {
    let (w, mut d) = page_of("p1");
    tick(&mut d, &[1, 2]);
    press(&mut d, "photos:sel:favourite");
    assert_eq!(starred(&d), ["b", "c"]);
    assert_eq!(w.starred.borrow().iter().cloned().collect::<Vec<_>>(), ["b", "c"]);
    press(&mut d, "message-bar:action");
    d.frames(20);
    assert!(w.starred.borrow().is_empty());
    assert_eq!(starred(&d), [""; 0], "the page shows what the server has");
}

#[test]
fn share_of_several_opens_the_share_dialog_on_this_page() {
    let (w, mut d) = page_of("p1");
    w.server.on(Method::Post, "api/photos/albums", json!({"id": "al1", "name": "Shared 2 photos", "count": 2, "added": 2}));
    tick(&mut d, &[0, 3]);
    press(&mut d, "photos:sel:more");
    d.click("Share");
    d.frames(6);
    let made = w.server.sent(Method::Post, "api/photos/albums");
    assert_eq!(made.iter().map(|r| body(r)["files"].clone()).collect::<Vec<_>>(), [json!(["a", "d"])]);
    assert!(d.home().photos.alb.share.is_open());
    assert!(d.h.query_by_label_contains("Shared 2 photos").is_some(), "the dialog is drawn");
}

/// The Faces tab with the faces at `places` ticked.
fn faces_ticked(d: &mut Driver, places: &[usize]) {
    let n = counts(d).1;
    press(d, &format!("tab:Faces {n}"));
    d.frames(4);
    press(d, "people:select-faces");
    for i in places {
        press(d, &format!("people:face-select:{i}"));
    }
    assert_eq!(d.home().photos.alb.ppl.selected.len(), places.len());
}

#[test]
fn ticked_faces_offer_the_actions_for_their_pictures_once_each_and_no_bin() {
    ticked_faces_offer_the_actions_for_their_pictures_once_each_and_no_bin_on("p1");
}

#[test]
fn ticked_faces_offer_the_actions_for_their_pictures_once_each_and_no_bin_without_a_name() {
    ticked_faces_offer_the_actions_for_their_pictures_once_each_and_no_bin_on("g7");
}

fn ticked_faces_offer_the_actions_for_their_pictures_once_each_and_no_bin_on(key: &'static str) {
    let (w, mut d) = page_of(key);
    faces_ticked(&mut d, &[0, 1, 2]); // two in a, one in b
    let x = |n: &str| house::targets(&d.h.ctx)[n][0].as_f64().unwrap();
    assert!(x("people:hide-selected") < x("people:faces-pictures"), "the face actions come first");
    let rect = |label: &str| d.h.get_by_label(label).rect();
    let not = if key == "p1" { "Not Ann…" } else { "Not this person…" };
    assert!(!rect("3 faces selected").intersects(rect(not)), "the count is not under the buttons");
    press(&mut d, "people:faces-pictures");
    says(&d, "2 PICTURES");
    for label in ["Add to album", "Favourite", "Download", "Share"] {
        says(&d, label);
    }
    d.expect_no_text("Move to bin");
    press(&mut d, "people:pics-download");
    let zip = w.server.sent(Method::Post, "api/zip");
    assert_eq!(zip.iter().map(|r| String::from_utf8(r.body.clone().unwrap()).unwrap()).collect::<Vec<_>>(), ["files=a%2Cb&check=1"]);
    press(&mut d, "people:faces-pictures");
    press(&mut d, "people:pics-favourite");
    assert_eq!(starred(&d), ["a", "b"]);
    press(&mut d, "people:faces-pictures");
    press(&mut d, "people:pics-add-to-album");
    let dialog = |d: &Driver| d.home().photos.pick.test_state()["dialog"]["ids"].clone();
    assert_eq!(dialog(&d), json!(["a", "b"]));
    d.key(egui::Key::Escape);
    d.key(egui::Key::Escape);
    assert_eq!(dialog(&d), Value::Null, "Esc closes the dialog");
    assert_eq!(d.home().photos.alb.ppl.selected.len(), 3, "and only the dialog: the faces stay ticked");
    d.key(egui::Key::Escape);
    assert!(d.home().photos.alb.ppl.selected.is_empty(), "the next Esc is the faces' own");
    assert!(binned(&w).is_empty());
}

#[test]
fn faces_with_a_picture_that_is_not_listed_offer_nothing_rather_than_a_part() {
    let (w, mut d) = page_of("p1");
    w.unlisted.set("b");
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(4);
    assert_eq!(listed(&d), ["a", "c", "d"]);
    faces_ticked(&mut d, &[0, 2]); // a and b
    press(&mut d, "people:faces-pictures");
    assert!(on_screen(&d, "people:faces-pictures"));
    d.expect_no_text("Download");
    d.expect_no_text("Add to album");
}

#[test]
fn one_message_at_a_time_and_the_newest_one_shows() {
    let (w, mut d) = page_of("p1");
    w.server.on(Method::Post, "api/photos/people/p1/remove", json!({"id": "p1", "faces": [13]}));
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:favourite");
    assert!(d.home().photos.pick.note.is_some(), "Photos' own message with Undo is up");
    // "Ann isn't in these…" about what is still ticked (or c): its message is the newest, so Photos' older one goes.
    if d.home().photos.alb.selected.is_empty() {
        tick(&mut d, &[2]);
    }
    press(&mut d, "photos:sel:more");
    press(&mut d, "people:photos-not");
    assert!(d.home().photos.pick.note.is_some(), "Photos' message is still up when the fix is sent");
    press(&mut d, "people:remove-yes");
    assert!(d.home().photos.pick.note.is_none(), "the older message is gone");
    let state = || d.home().photos.alb.ppl.test_state()["fix"].clone();
    assert!(d.h.query_by_label_contains("Took Ann out of 1 picture.").is_some(), "first: {}", state());
    // A new Photos message now comes first, and the fix's one waits behind it, then comes back.
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:favourite");
    assert!(d.home().photos.pick.note.is_some());
    d.expect_no_text("Took Ann out of 1 picture.");
    press(&mut d, "message-bar:close");
    d.frames(10);
    assert!(d.home().photos.pick.note.is_none());
    assert!(d.h.query_by_label_contains("Took Ann out of 1 picture.").is_some(), "second: {}", d.home().photos.alb.ppl.test_state()["fix"]);
}

#[test]
fn a_bin_job_that_cannot_start_reads_the_page_again() {
    let (w, mut d) = page_of("p1");
    let before = w.reads();
    let ctx = d.h.ctx.clone();
    d.home_mut().batch_reply(&ctx, BatchAsk::Started, Err("No room.".into()));
    d.frames(4);
    assert_eq!(w.reads(), before + 1, "the page asks again, as nothing was binned");
    assert_eq!(listed(&d), ["a", "b", "c", "d"]);
}

/// The server's answer to the bin of `a`, now.
fn bin_answered(w: &World) -> usize {
    w.server.answer_held("api/files/a", |_| {
        w.binned.borrow_mut().insert("a".into());
        Reply::Json(200, json!({"ok": true, "bin": "a", "original": "ada/Trips/a.jpg", "space": "ada"}))
    })
}

#[test]
fn a_read_that_was_out_when_the_bin_was_clicked_never_brings_the_picture_back() {
    let (w, mut d) = page_of("p1");
    w.hold.set(true);
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(2);
    let Reply::Json(_, old) = w.person() else { unreachable!() };
    assert_eq!(old["photos"].as_array().unwrap().len(), 4, "the read out has a");
    w.hold_bin.set(true);
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:move-to-bin");
    assert_eq!(listed(&d), ["b", "c", "d"]);
    assert!(w.server.answer_held("api/photos/people/p1", |_| Reply::Json(200, old.clone())) >= 1, "it lands now, before the bin is answered");
    d.frames(4);
    assert_eq!(listed(&d), ["b", "c", "d"], "and changes nothing");
}

#[test]
fn a_read_sent_after_the_click_but_before_the_bin_was_answered_never_brings_the_picture_back() {
    let (w, mut d) = page_of("p1");
    let Reply::Json(_, old) = w.person() else { unreachable!() };
    w.hold_bin.set(true);
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:move-to-bin");
    w.hold.set(true);
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(2);
    assert_eq!(bin_answered(&w), 1);
    d.frames(4);
    // The read from before the answer is the first held one; the one the answer sent is the second.
    let n = Cell::new(0);
    w.hold.set(false);
    let held = w.server.answer_held("api/photos/people/p1", |_| {
        n.set(n.get() + 1);
        if n.get() == 1 { Reply::Json(200, old.clone()) } else { w.person() }
    });
    assert!(held >= 2, "two reads are out: {held}");
    d.frames(4);
    assert_eq!(listed(&d), ["b", "c", "d"]);
}

#[test]
fn a_read_from_before_undo_never_takes_the_put_back_picture_off_again() {
    let (w, mut d) = page_of("p1");
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:move-to-bin");
    d.frames(2);
    // A read goes out now (the server has the picture in the bin) and its answer is late.
    w.hold.set(true);
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(2);
    let Reply::Json(_, stale) = w.person() else { unreachable!() };
    assert_eq!(stale["photos"].as_array().unwrap().len(), 3, "it has no a");
    w.hold.set(false);
    press(&mut d, "message-bar:action");
    d.frames(80);
    assert_eq!(listed(&d), ["a", "b", "c", "d"], "Undo brought a back");
    assert!(w.server.answer_held("api/photos/people/p1", |_| Reply::Json(200, stale.clone())) >= 1, "the late answer lands now");
    d.frames(4);
    assert_eq!(listed(&d), ["a", "b", "c", "d"], "and changes nothing");
}
