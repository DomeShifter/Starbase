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
const PICS: [Pic; 4] = [("a", &[11, 12]), ("b", &[13]), ("c", &[14]), ("d", &[15])];

/// A picture's id and the faces of one person in it.
type Pic = (&'static str, &'static [i64]);

/// The second person of [`two_people`]: `a` is a picture of both.
const BOB: [Pic; 2] = [("a", &[21]), ("x", &[22])];

struct World {
    /// The page's key: a named person ("p1") or a group ("g7").
    key: &'static str,
    /// The pictures of the page's person, and of Bob ("p2"; none: he isn't there).
    pics: Vec<Pic>,
    bob: Vec<Pic>,
    /// Faces of the page's person still to check.
    to_check: Cell<usize>,
    /// The server knows no such person now, whatever is in the bin.
    lost: Cell<bool>,
    /// The many-file job: what it does, which ids it takes, and the one picture it refuses.
    job: RefCell<(String, Vec<String>)>,
    refuse_one: Cell<&'static str>,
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
    /// Faces that are one face in copies of one photo (card 654): one tile for who asks with `copies=1`.
    same: RefCell<Vec<Vec<i64>>>,
    server: Rc<FakeServer>,
}

impl World {
    fn name(&self, key: &str) -> &'static str {
        match key {
            "p2" => "Bob",
            k if k.starts_with('p') => "Ann",
            _ => "",
        }
    }

    fn here(&self, key: &str) -> Vec<Pic> {
        let all = if key == self.key { &self.pics } else { &self.bob };
        all.iter().copied().filter(|(id, _)| !self.binned.borrow().contains(*id) && !self.late.borrow().contains(*id)).collect()
    }

    fn faces(&self, key: &str) -> Vec<Value> {
        let face = |id: &str, f: i64| json!({"face": f, "id": id, "v": format!("v{id}"), "box": [0.1, 0.1, 0.2, 0.2], "suggest": null, "grp": null});
        self.here(key).into_iter().flat_map(|(id, fs)| fs.iter().map(move |f| face(id, *f))).collect()
    }

    /// The Faces tab's list: each photo once.
    fn tiles(&self, key: &str) -> Vec<Value> {
        let mut faces = self.faces(key);
        for t in self.same.borrow().iter() {
            let (mine, mut rest): (Vec<Value>, Vec<Value>) = faces.into_iter().partition(|f| t.contains(&f["face"].as_i64().unwrap()));
            if let Some(mut shown) = mine.first().cloned() {
                let copies: Vec<Value> = mine
                    .into_iter()
                    .map(|mut f| {
                        f["files"] = json!([f["id"]]);
                        f
                    })
                    .collect();
                if copies.len() > 1 {
                    shown["copies"] = json!(copies);
                }
                rest.push(shown);
            }
            faces = rest;
        }
        faces
    }

    /// `GET people/ID` of the page's person.
    fn person(&self) -> Reply {
        self.person_of(self.key)
    }

    fn person_of(&self, key: &str) -> Reply {
        if self.late_reads.get() > 0 {
            self.late_reads.set(self.late_reads.get() - 1);
        } else {
            self.late.borrow_mut().clear();
        }
        let here = self.here(key);
        if here.is_empty() || self.lost.get() {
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
        let (faces, tiles) = (self.faces(key), self.tiles(key));
        Reply::Json(
            200,
            json!({"id": key, "name": self.name(key), "waiting": 0, "faces_total": tiles.len(), "photos_total": photos.len(), "to_check": self.to_check.get(),
                "sure_line": 60, "version": format!("{:?}", here), "cover": faces[0], "faces": faces, "photos": photos}),
        )
    }

    /// The server works through a many-file job at once: `GET api/files/batch/j1` when it is done.
    fn job_done(&self) -> Value {
        let (op, ids) = self.job.borrow().clone();
        let (no, yes): (Vec<String>, Vec<String>) = ids.into_iter().partition(|id| op == "bin" && id == self.refuse_one.get());
        let results: Vec<Value> = yes
            .iter()
            .map(|id| {
                if op == "bin" { json!({"id": id, "bin": id, "original": format!("ada/Trips/{id}.jpg"), "space": "ada"}) } else { json!({"bin": id}) }
            })
            .collect();
        for id in yes {
            if op == "bin" {
                self.binned.borrow_mut().insert(id);
            } else if self.binned.borrow_mut().remove(&id) {
                self.late.borrow_mut().insert(id);
                self.late_reads.set(3);
            }
        }
        let failed: Vec<Value> = no.iter().map(|id| json!({"id": id, "why": "You can only look at this file."})).collect();
        json!({"job": "j1", "op": op, "state": "done", "total": results.len() + failed.len(), "done": results.len() + failed.len(), "results": results, "failed": failed})
    }

    fn people(&self) -> Value {
        let card = |key: &str| json!({"id": key, "name": self.name(key), "count": self.here(key).len(), "cover": self.faces(key).first()});
        let card = if self.bob.is_empty() { json!([card(self.key)]) } else { json!([card(self.key), card("p2")]) };
        let (people, groups) = if self.key.starts_with('p') { (card, json!([])) } else { (json!([]), card) };
        json!({"on": true, "can_toggle": true, "missing": [], "progress": {"done": 4, "all": 4, "faces": 5}, "people": people, "groups": groups,
            "groups_total": 1, "questions": [], "questions_total": 0, "ignored": [], "notfaces": []})
    }

    fn reads(&self) -> usize {
        self.server.sent(Method::Get, &format!("api/photos/people/{}", self.key)).len()
    }
}

#[path = "person_copies_tests.rs"]
mod copies;

fn body(r: &Req) -> Value {
    serde_json::from_slice(r.body.as_deref().unwrap_or_default()).unwrap_or_default()
}

/// Ada looking at the page of `key` (the list first, then a click on the card).
fn page_of(key: &'static str) -> (Rc<World>, Driver) {
    page_with(key, PICS.to_vec(), Vec::new())
}

/// Ann's page, and Bob, who is with her in picture `a`.
fn two_people() -> (Rc<World>, Driver) {
    page_with("p1", PICS.to_vec(), BOB.to_vec())
}

fn page_with(key: &'static str, pics: Vec<Pic>, bob: Vec<Pic>) -> (Rc<World>, Driver) {
    page_same(key, pics, bob, Vec::new())
}

fn page_same(key: &'static str, pics: Vec<Pic>, bob: Vec<Pic>, same: Vec<Vec<i64>>) -> (Rc<World>, Driver) {
    let server = FakeServer::new();
    let w = Rc::new(World {
        key,
        pics,
        bob,
        to_check: Default::default(),
        lost: Default::default(),
        job: Default::default(),
        refuse_one: Default::default(),
        binned: Default::default(),
        starred: Default::default(),
        late: Default::default(),
        late_reads: Default::default(),
        unlisted: Default::default(),
        refuse_bin: Default::default(),
        hold: Default::default(),
        hold_bin: Default::default(),
        same: RefCell::new(same),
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
    for key in [key, "p2"] {
        let x = w.clone();
        server.on_fn(Method::Get, &format!("api/photos/people/{key}"), move |_| if x.hold.get() { Reply::Hold } else { x.person_of(key) });
        let x = w.clone();
        server.on_fn(Method::Get, &format!("api/photos/people/{key}/faces"), move |_| {
            let f = x.tiles(key);
            Reply::Json(200, json!({"total": f.len(), "from": 0, "sort": "sure", "version": "f", "faces": f}))
        });
    }
    server.on(Method::Get, "api/files/batch", json!([]));
    let x = w.clone();
    server.on_fn(Method::Post, "api/files/batch", move |r| {
        let v = body(r);
        let ids = if v["op"] == "bin" {
            v["ids"].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_string()).collect()
        } else {
            v["items"].as_array().unwrap().iter().map(|i| i["bin"].as_str().unwrap().to_string()).collect()
        };
        *x.job.borrow_mut() = (v["op"].as_str().unwrap().to_string(), ids);
        let total = x.job.borrow().1.len();
        Reply::Json(200, json!({"job": "j1", "op": v["op"], "state": "running", "total": total, "done": 0}))
    });
    let x = w.clone();
    server.on_fn(Method::Get, "api/files/batch/j1", move |_| Reply::Json(200, x.job_done()));
    let all: BTreeSet<&'static str> = w.pics.iter().chain(&w.bob).map(|p| p.0).collect();
    for id in all {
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
    assert_eq!(listed(&d), w.pics.iter().map(|p| p.0).collect::<Vec<_>>(), "the page is open");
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

/// `text` is painted. Two message bars in one frame are the same widget to the label search, which
/// then finds only the last one, while both are painted over each other.
fn painted(d: &Driver, text: &str) -> bool {
    fn has(s: &egui::Shape, text: &str) -> bool {
        match s {
            egui::Shape::Vec(v) => v.iter().any(|s| has(s, text)),
            egui::Shape::Text(t) => t.galley.job.text.contains(text),
            _ => false,
        }
    }
    d.h.output().shapes.iter().any(|c| has(&c.shape, text))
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

/// Ann's page with `n` faces, 1000 and up, one in each picture.
fn many_faces(n: usize) -> (Rc<World>, Driver) {
    let pic = |i: usize| -> Pic { (&*format!("m{i:03}").leak(), vec![1000 + i as i64].leak()) };
    page_with("p1", (0..n).map(pic).collect(), Vec::new())
}

/// The ticked faces.
fn picked_faces(d: &Driver) -> Vec<i64> {
    d.home().photos.alb.ppl.selected.iter().copied().collect()
}

/// A row of the bar's three-dots menu.
fn more(d: &mut Driver, row: &str) {
    if on_screen(d, "people:select-more") {
        press(d, "people:select-more");
    }
    press(d, row);
}

/// The faces of [`many_faces`] at least half on screen (only those are a place to click).
fn faces_in_view(d: &Driver) -> Vec<i64> {
    let t = house::targets(&d.h.ctx);
    let mut v: Vec<i64> = t.as_object().unwrap().keys().filter_map(|k| k.strip_prefix("face:")?.parse::<i64>().ok()).map(|i| 1000 + i).collect();
    v.sort();
    v
}

fn wheel(d: &mut Driver, name: &str, dy: f32) {
    let c = house::targets(&d.h.ctx)[name].clone();
    d.h.event(egui::Event::PointerMoved(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32)));
    d.h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, dy),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    d.frames(30);
}

#[test]
fn select_all_on_screen_takes_only_the_faces_you_can_see() {
    let (_, mut d) = many_faces(150);
    faces_ticked(&mut d, &[0]);
    let seen = faces_in_view(&d);
    assert!(seen.len() > 10 && seen.len() < 100, "set-up: a part of them is on screen: {}", seen.len());
    more(&mut d, "people:select-shown");
    assert_eq!(picked_faces(&d), seen, "no face below the screen");
    // Scrolled down by a part of a row: what is on screen now comes with it, nothing in between that was never seen.
    press(&mut d, "people:select-cancel");
    press(&mut d, "people:select-faces");
    wheel(&mut d, "people:faces-grid", -470.0);
    let seen = faces_in_view(&d);
    assert!(seen[0] > 1000 && *seen.last().unwrap() < 1149, "set-up: in the middle: {seen:?}");
    more(&mut d, "people:select-shown");
    assert_eq!(picked_faces(&d), seen, "no face above or below the screen");
}

/// The bar on the page of `key`, with `not` and `yes` as its first buttons. (One home screen a test, see page_keys_tests.rs.)
fn bar_is_focused(key: &'static str, not: &str, yes: &str) {
    let (_, mut d) = page_of(key);
    faces_ticked(&mut d, &[0]);
    says(&d, "1 face selected");
    let x = |n: &str| house::targets(&d.h.ctx)[n][0].as_f64().unwrap();
    let places = BAR.map(x);
    assert!(places.is_sorted(), "{places:?}");
    says(&d, not);
    says(&d, yes);
    for gone in ["Their pictures", "Next 100", "Hide", "Not a face", "Select all shown"] {
        assert_eq!(d.count_text(gone), 0, "{gone} is not on the bar");
    }
}

#[test]
fn the_faces_bar_is_only_about_whose_faces_they_are() {
    bar_is_focused("p1", "Not Ann…", "Yes, this is Ann");
}

#[test]
fn the_faces_bar_of_a_group_without_a_name() {
    bar_is_focused("g7", "Not this person…", "Yes, this is this person");
}

/// The pointer rests on `name` until its tooltip shows.
fn hover(d: &mut Driver, name: &str) {
    let c = house::targets(&d.h.ctx)[name].clone();
    d.h.event(egui::Event::PointerMoved(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32)));
    d.frames(60);
}

const BAR: [&str; 4] = ["people:remove-selected", "people:confirm-selected", "people:select-more", "people:select-cancel"];
const DOTS: [&str; 3] = ["people:notface-selected", "people:hide-selected", "people:select-shown"];

/// Every button and row says `want` (bar, then menu) when the pointer rests on it.
fn tips_are(d: &mut Driver, want: [&str; 7]) {
    for (name, tip) in BAR.iter().zip(want) {
        // Off the button before: two greyed buttons say the same.
        d.h.event(egui::Event::PointerMoved(egui::pos2(2.0, 2.0)));
        d.frames(60);
        assert!(!painted(d, tip), "{name}: not before the pointer is on it");
        hover(d, name);
        assert!(painted(d, tip), "{name} should say {tip:?}");
    }
    press(d, "people:select-more");
    for (name, tip) in DOTS.iter().zip(&want[4..]) {
        hover(d, name);
        assert!(painted(d, tip), "{name} should say {tip:?}");
    }
    d.key(egui::Key::Escape);
    d.frames(3);
}

#[test]
fn every_button_says_what_it_will_do() {
    let (_, mut d) = page_of("p1");
    faces_ticked(&mut d, &[]);
    let none = "Select one or more faces first.";
    let dots = "More choices: not a face, hide, select all on screen.";
    tips_are(&mut d, [none, none, dots, "Stops selecting. Nothing changes.", none, none, "Selects all the faces you can see now."]);
    press(&mut d, "people:face-select:0");
    tips_are(
        &mut d,
        [
            "Takes this face off Ann. You can say who it is.",
            "Confirms that this is Ann. Starbase stops asking about this face.",
            dots,
            "Clears the selection. Nothing changes.",
            "For a pattern, an object or a bad crop. Takes it off Ann, and Starbase won't treat it as a face again.",
            "Takes this face off Ann and puts it in Hidden people, at the bottom of People. Starbase won't suggest who it is. The photo stays.",
            "Also selects the other faces you can see now.",
        ],
    );
    press(&mut d, "people:face-select:1");
    tips_are(
        &mut d,
        [
            "Takes these faces off Ann. You can say who they are.",
            "Confirms that these are all Ann. Starbase stops asking about these faces.",
            dots,
            "Clears the selection. Nothing changes.",
            "For patterns, objects or bad crops. Takes them off Ann, and Starbase won't treat them as faces again.",
            "Takes these faces off Ann and puts them in Hidden people, at the bottom of People. Starbase won't suggest who they are. The photos stay.",
            "Also selects the other faces you can see now.",
        ],
    );
}

/// The labels in the open menu, from the top (a row's name is its label and its explanation).
fn rows(d: &Driver, labels: &[&str]) -> Vec<String> {
    let mut v: Vec<(i64, String)> =
        labels.iter().flat_map(|l| d.h.query_all_by_label_contains(l).map(|n| (n.rect().top() as i64, l.to_string())).collect::<Vec<_>>()).collect();
    v.sort();
    v.dedup_by(|a, b| a.1 == b.1);
    v.into_iter().map(|r| r.1).collect()
}

#[test]
fn the_dots_and_a_right_click_say_the_same_in_the_same_order() {
    let (_, mut d) = page_of("p1");
    faces_ticked(&mut d, &[0]);
    let both = ["Not a face", "Hide this person (a stranger)"];
    let notes = ["A pattern, an object or a bad crop.", "Goes to Hidden people."];
    press(&mut d, "people:select-more");
    assert_eq!(rows(&d, &[both[0], both[1], "Select all on screen"]), [both[0], both[1], "Select all on screen"]);
    // Without a mouse there is no tooltip: the menu itself explains each row.
    for n in [notes[0], notes[1], "Only what you can see now."] {
        assert!(painted(&d, n), "{n}");
    }
    d.key(egui::Key::Escape);
    d.frames(3);
    let c = house::targets(&d.h.ctx)["face:3"].clone();
    let at = egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32);
    d.h.event(egui::Event::PointerMoved(at));
    d.h.step();
    for pressed in [true, false] {
        d.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        d.h.step();
    }
    d.frames(3);
    assert_eq!(rows(&d, &both), both);
    for n in notes {
        assert!(painted(&d, n), "{n}");
    }
}

/// The faces a fix was asked for at `act`.
fn fixed(w: &World, act: &str) -> Vec<Value> {
    w.server.sent(Method::Post, &format!("api/photos/people/p1/{act}")).iter().map(|r| body(r)["faces"].clone()).collect()
}

/// The row `row` asks for `act` with exactly the ticked faces.
fn acts_on_the_ticked(row: &str, act: &str) {
    let (w, mut d) = page_of("p1");
    w.server.on(Method::Post, &format!("api/photos/people/p1/{act}"), json!({"id": "p1", "changed": 2}));
    faces_ticked(&mut d, &[1, 3]);
    more(&mut d, row);
    assert_eq!(fixed(&w, act), [json!([12, 14])]);
    assert!(picked_faces(&d).is_empty());
    // Nothing ticked: the row is off.
    press(&mut d, "people:select-faces");
    more(&mut d, row);
    assert_eq!(fixed(&w, act).len(), 1);
}

#[test]
fn not_a_face_acts_on_exactly_the_ticked_faces() {
    acts_on_the_ticked("people:notface-selected", "notface");
}

#[test]
fn hide_acts_on_exactly_the_ticked_faces() {
    acts_on_the_ticked("people:hide-selected", "ignore");
}

#[test]
fn escape_closes_the_dots_then_the_selection_and_leaves_the_faces_to_check() {
    let (w, mut d) = page_of("p1");
    w.to_check.set(2);
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(4);
    press(&mut d, "people:to-check");
    d.frames(4);
    press(&mut d, "people:face-select:0");
    let check = |d: &Driver| d.home().photos.alb.ppl.pages.check;
    press(&mut d, "people:select-more");
    d.key(egui::Key::Escape);
    d.frames(3);
    assert!(!on_screen(&d, "people:hide-selected"), "the menu is closed");
    assert_eq!(picked_faces(&d).len(), 1, "and only the menu");
    d.key(egui::Key::Escape);
    d.frames(3);
    assert!(picked_faces(&d).is_empty());
    assert!(check(&d), "still the faces to check");
    d.key(egui::Key::Escape);
    d.frames(3);
    assert!(!check(&d), "the third one shows all faces");
}

#[test]
fn the_dots_open_from_the_keyboard() {
    let (_, mut d) = page_of("p1");
    faces_ticked(&mut d, &[0]);
    d.h.get_by_label("More choices").focus();
    d.frames(2);
    d.key(egui::Key::Enter);
    d.frames(3);
    assert!(on_screen(&d, "people:hide-selected"));
    assert_eq!(picked_faces(&d).len(), 1);
}

#[test]
fn faces_nobody_looked_at_cannot_be_confirmed_in_one_press() {
    let mut d = with_faces_to_check();
    press(&mut d, "people:to-check");
    d.frames(4);
    assert!(on_screen(&d, "people:check-all"), "Show all is there");
    assert!(!on_screen(&d, "people:confirm-all"));
    d.expect_no_text("Confirm all");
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
    let stars = w.starred.borrow().clone();
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:favourite");
    assert!(d.home().photos.pick.note.is_some());
    d.expect_no_text("Took Ann out of 1 picture.");
    press(&mut d, "message-bar:action");
    // "Undone: …" is the newest now, alone; then the fix's one comes back.
    d.frames(4);
    assert!(d.home().photos.pick.note.is_none());
    assert!(painted(&d, "Undone: Favourite"));
    assert!(!painted(&d, "Took Ann out of 1 picture."), "not painted under it");
    assert_eq!(*w.starred.borrow(), stars, "the second Favourite is undone");
    // The mouse still rests on the bar, which keeps a message up: it goes once the mouse has left.
    d.h.event(egui::Event::PointerMoved(egui::pos2(5.0, 5.0)));
    d.frames(30);
    assert!(!painted(&d, "Undone: Favourite") && painted(&d, "Took Ann out of 1 picture."));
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

fn ticked(d: &Driver) -> Vec<String> {
    let mut v: Vec<String> = d.home().photos.alb.selected.iter().cloned().collect();
    v.sort();
    v
}

/// Bob is open and nothing is ticked: no selection bar, and Delete bins nothing.
fn nothing_ticked_on_bobs_page(w: &World, d: &mut Driver) {
    d.frames(4);
    assert_eq!(listed(d), ["a", "x"], "Bob's page is open");
    assert_eq!(ticked(d), [""; 0], "nothing is ticked on it");
    assert!(!on_screen(d, "photos:sel:move-to-bin"));
    d.key(egui::Key::Delete);
    d.frames(4);
    assert_eq!(binned(w), [""; 0], "Delete takes nothing");
    assert_eq!(listed(d), ["a", "x"]);
}

fn bobs_card() -> super::albums::Card {
    super::albums::Card { id: "p2".into(), name: "Bob".into(), ..Default::default() }
}

#[test]
fn a_picture_ticked_on_anns_page_is_not_ticked_on_bobs() {
    let (w, mut d) = two_people();
    tick(&mut d, &[0]); // a: both are in it
    assert_eq!(ticked(&d), ["a"]);
    press(&mut d, "people:back");
    press(&mut d, "person:1");
    nothing_ticked_on_bobs_page(&w, &mut d);
    // The same key does bin what is ticked here.
    tick(&mut d, &[1]);
    d.key(egui::Key::Delete);
    d.frames(4);
    assert_eq!(binned(&w), ["api/files/x"]);
}

#[test]
fn back_to_the_list_leaves_nothing_ticked() {
    let (_, mut d) = two_people();
    tick(&mut d, &[0, 1]);
    press(&mut d, "people:back");
    assert_eq!(ticked(&d), [""; 0]);
}

#[test]
fn going_from_anns_page_straight_to_bobs_leaves_nothing_ticked() {
    let (w, mut d) = two_people();
    tick(&mut d, &[0]);
    // As the photo viewer does it: a click on Bob's face there.
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_open(&ctx, &store, bobs_card());
    nothing_ticked_on_bobs_page(&w, &mut d);
}

#[test]
fn a_merge_that_makes_the_page_another_person_leaves_nothing_ticked() {
    let (w, mut d) = two_people();
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    tick(&mut d, &[0]);
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(4);
    assert_eq!(ticked(&d), ["a"], "the same person read again keeps the ticks");
    d.home_mut().photos.people_changed(&ctx, &store, Some("p2".into()));
    nothing_ticked_on_bobs_page(&w, &mut d);
}

#[test]
fn a_merge_shown_before_its_answer_leaves_nothing_ticked() {
    let (w, mut d) = two_people();
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    w.server.on(Method::Post, "api/photos/people/merge", json!({"merge": 7, "person": "p2", "pictures": 5}));
    tick(&mut d, &[0]);
    // "This is also Bob" on Ann's page: it is Bob's at once, before the server answers.
    let ann = d.home().photos.alb.open.clone().unwrap();
    d.home_mut().photos.join(&ctx, &store, &ann, &bobs_card());
    nothing_ticked_on_bobs_page(&w, &mut d);
}

/// A name for Ann is still being saved, and is refused once `then` has been done.
fn refused_after(d: &mut Driver, w: &World, then: impl FnOnce(&mut Driver)) {
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    w.server.on_fn(Method::Post, "api/photos/people/p1/name", |_| Reply::Hold);
    d.home_mut().photos.people_send(&ctx, &store, "api/photos/people/p1/name", json!({"name": "Anna"}), Some("save that name"));
    d.frames(2);
    then(d);
    assert_eq!(w.server.answer_held("api/photos/people/p1/name", |_| Reply::Json(403, json!({"error": "Not allowed."}))), 1);
    d.frames(4);
}

#[test]
fn a_refused_change_that_puts_ann_back_leaves_nothing_of_bob_ticked() {
    let (w, mut d) = two_people();
    refused_after(&mut d, &w, |d| {
        press(d, "people:back");
        press(d, "person:1");
        d.home_mut().photos.alb.selected = ["a".to_string()].into(); // both are in it
        d.home_mut().photos.alb.ppl.confirm = Some(vec![21]);
    });
    assert_eq!(d.home().photos.alb.open.as_ref().map(|c| c.id.as_str()), Some("p1"), "Ann's page is back");
    assert_eq!((ticked(&d), &d.home().photos.alb.ppl.confirm), (vec![], &None));
    d.key(egui::Key::Delete);
    d.frames(4);
    assert_eq!(binned(&w), [""; 0]);
}

#[test]
fn a_refused_change_that_puts_the_list_back_leaves_nothing_to_bin() {
    let (w, mut d) = two_people();
    press(&mut d, "people:back");
    refused_after(&mut d, &w, |d| {
        press(d, "person:1");
        d.home_mut().photos.alb.selected = ["x".to_string()].into();
    });
    assert!(d.home().photos.alb.open.is_none(), "the list is back");
    assert_eq!(ticked(&d), [""; 0]);
    // Nor are the pictures of the page that went still there for Ctrl+A.
    d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    d.frames(2);
    d.key(egui::Key::Delete);
    d.frames(4);
    assert_eq!(binned(&w), [""; 0], "no picture that is not on screen");
}

#[test]
fn ticks_stay_on_their_own_tab() {
    let (w, mut d) = page_of("p1");
    tick(&mut d, &[0]);
    faces_ticked(&mut d, &[1]);
    assert_eq!(ticked(&d), [""; 0], "the picture's tick is gone on the Faces tab");
    press(&mut d, "tab:Photos 4");
    assert!(d.home().photos.alb.ppl.selected.is_empty(), "and the face's on the Photos tab");
    d.key(egui::Key::Delete);
    d.frames(4);
    assert_eq!(binned(&w), [""; 0]);
}

/// Ann's page with two faces still to check, a picture ticked.
fn with_faces_to_check() -> Driver {
    let (w, mut d) = page_of("p1");
    w.to_check.set(2);
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(4);
    tick(&mut d, &[0]);
    d
}

#[test]
fn n_to_check_leaves_no_picture_ticked() {
    let mut d = with_faces_to_check();
    press(&mut d, "people:to-check");
    assert_eq!(ticked(&d), [""; 0]);
}

#[test]
fn a_big_bin_job_and_its_undo_leave_on_the_page_exactly_what_the_server_has() {
    let ids: Vec<&'static str> = (0..23).map(|i| &*format!("k{i:02}").leak()).collect();
    let faces = |i: usize| -> &'static [i64] { vec![100 + i as i64].leak() };
    let (w, mut d) = page_with("p1", ids.iter().enumerate().map(|(i, id)| (*id, faces(i))).collect(), Vec::new());
    w.refuse_one.set("k05");
    d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    d.frames(2);
    press(&mut d, "photos:tile:0"); // all but the first: 22, more than BATCH_FROM
    press(&mut d, "photos:sel:move-to-bin");
    let sent = w.server.sent(Method::Post, "api/files/batch");
    assert_eq!(sent.iter().map(|r| body(r)["ids"].as_array().unwrap().len()).collect::<Vec<_>>(), [22], "one job");
    assert_eq!(binned(&w), [""; 0], "and no picture by itself");
    d.frames(20);
    assert_eq!(w.binned.borrow().len(), 21, "the server binned all but the refused one");
    assert_eq!((listed(&d), counts(&d)), (vec!["k00".into(), "k05".into()], (2, 2)), "the refused one is on the page again");
    let gone: Vec<String> = w.binned.borrow().iter().cloned().collect();
    press(&mut d, "job-bar:undo");
    d.frames(80);
    let sent = w.server.sent(Method::Post, "api/files/batch");
    let mut back: Vec<String> = body(&sent[1])["items"].as_array().unwrap().iter().map(|i| i["bin"].as_str().unwrap().to_string()).collect();
    back.sort();
    assert_eq!((sent.len(), back), (2, gone), "Undo puts back exactly what the server reported binned");
    assert_eq!((listed(&d), counts(&d)), (ids.iter().map(|i| i.to_string()).collect(), (23, 23)));
}

#[test]
fn no_such_person_while_pictures_are_listed_is_an_error_and_not_an_empty_page() {
    let (w, mut d) = page_of("p1");
    w.lost.set(true);
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:move-to-bin");
    d.frames(6);
    assert_eq!((listed(&d), counts(&d)), (vec!["b".into(), "c".into(), "d".into()], (3, 3)));
    assert_eq!(d.home().photos.error.as_deref(), Some("No such person or group."));
}

#[test]
fn a_read_from_before_a_big_job_ended_never_brings_its_pictures_back() {
    let ids: Vec<&'static str> = (0..23).map(|i| &*format!("k{i:02}").leak()).collect();
    let (w, mut d) = page_with("p1", ids.iter().map(|id| (*id, [7].as_slice())).collect(), Vec::new());
    let Reply::Json(_, old) = w.person() else { unreachable!() };
    d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    d.frames(2);
    press(&mut d, "photos:tile:0");
    w.hold.set(true);
    press(&mut d, "photos:sel:move-to-bin");
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    let before = w.reads();
    while w.binned.borrow().is_empty() {
        d.frames(1);
        assert!(d.now() < 60.0, "the job ends");
    }
    d.frames(2);
    assert_eq!(w.reads(), before + 1, "the page is read again as soon as the job is done");
    let n = Cell::new(0);
    w.server.answer_held("api/photos/people/p1", |_| {
        n.set(n.get() + 1);
        if n.get() == 1 { Reply::Json(200, old.clone()) } else { w.person() }
    });
    d.frames(1);
    assert_eq!(listed(&d), ["k00"]);
}

/// Ticks picture `id` at once: the messages here run out after 8 s.
fn tick_now(d: &mut Driver, id: &str) {
    d.home_mut().photos.alb.selected = [id.to_string()].into();
    d.frames(1);
}

#[test]
fn the_bins_message_and_photos_own_never_share_the_spot() {
    let (w, mut d) = page_of("p1");
    w.server.on(Method::Post, "api/photos/people/p1/remove", json!({"id": "p1", "faces": [15]}));
    let up = |d: &Driver| (d.home().undo.note.is_some(), d.home().photos.pick.note.is_some());
    tick_now(&mut d, "a");
    press(&mut d, "photos:sel:favourite");
    tick_now(&mut d, "b");
    assert_eq!(up(&d), (false, true), "Photos' own is up when the bin is clicked");
    press(&mut d, "photos:sel:move-to-bin");
    assert_eq!(up(&d), (true, false), "the bin's is the newest");
    tick_now(&mut d, "c");
    press(&mut d, "photos:sel:favourite");
    assert_eq!(up(&d), (false, true), "now Photos' is");
    tick_now(&mut d, "a");
    press(&mut d, "photos:sel:move-to-bin");
    assert_eq!(up(&d), (true, false));
    tick_now(&mut d, "d");
    press(&mut d, "photos:sel:more");
    press(&mut d, "people:photos-not");
    assert_eq!(up(&d), (true, false), "the bin's is still up when the fix is sent");
    press(&mut d, "people:remove-yes");
    assert_eq!(up(&d), (false, false), "a fix of faces is newer");
    assert!(painted(&d, "Took Ann out of 1 picture."));
}

#[test]
fn with_the_question_open_delete_bins_nothing() {
    let (w, mut d) = page_of("p1");
    tick(&mut d, &[0, 1]);
    press(&mut d, "photos:sel:more");
    press(&mut d, "people:photos-not");
    assert!(on_screen(&d, "people:remove-yes"), "the question is open");
    d.key(egui::Key::Delete);
    d.frames(4);
    assert_eq!(binned(&w), [""; 0], "the ticked pictures behind it stay");
    assert_eq!((listed(&d).len(), ticked(&d)), (4, vec!["a".to_string(), "b".into()]));
    // Without the question the same key does bin them.
    press(&mut d, "people:remove-cancel");
    d.frames(2);
    d.key(egui::Key::Delete);
    d.frames(4);
    assert_eq!(binned(&w), ["api/files/a", "api/files/b"]);
}

#[test]
fn a_question_about_anns_pictures_is_not_asked_on_bobs_page() {
    let (_, mut d) = two_people();
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    let state = |d: &Driver| d.home().photos.alb.ppl.test_state();
    let ask = |d: &mut Driver| {
        tick(d, &[0]);
        press(d, "photos:sel:more");
        press(d, "people:photos-not");
        d.home_mut().photos.alb.ppl.fix.anchor = Some(1);
        assert_eq!(state(d)["fix"]["dialog_photos"], json!(["a"]));
    };
    let gone = |d: &Driver, how: &str| {
        let s = state(d);
        assert_eq!((&s["fix"]["dialog_photos"], &s["fix"]["anchor"], &s["confirm"]), (&Value::Null, &Value::Null, &Value::Null), "{how}");
    };
    ask(&mut d);
    d.home_mut().photos.alb.ppl.confirm = Some(vec![11]);
    d.home_mut().photos.people_open(&ctx, &store, bobs_card());
    gone(&d, "opened");
    d.frames(4);
    assert!(!on_screen(&d, "people:remove-yes"));
    ask(&mut d);
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    gone(&d, "merged");
}

#[test]
fn an_answer_about_ann_that_comes_late_says_nothing_on_bobs_page() {
    let (w, mut d) = two_people();
    w.hold.set(true);
    tick(&mut d, &[1]);
    press(&mut d, "photos:sel:move-to-bin");
    d.frames(2);
    w.hold.set(false);
    press(&mut d, "people:back");
    press(&mut d, "person:1");
    d.frames(4);
    assert_eq!(listed(&d), ["a", "x"], "Bob's page is open");
    let held = w.server.answer_held("api/photos/people/p1", |_| Reply::Json(404, json!({"error": "No such person or group."})));
    assert!(held >= 1, "the read of Ann's page is still out");
    d.frames(4);
    assert_eq!((d.home().photos.error.as_deref(), listed(&d), counts(&d)), (None, vec!["a".into(), "x".into()], (2, 2)));
}

#[test]
fn a_name_being_typed_and_a_tick_stay_while_the_page_is_read_again() {
    let (w, mut d) = page_of("p1");
    tick(&mut d, &[0]);
    press(&mut d, "photos:sel:move-to-bin");
    press(&mut d, "message-bar:action");
    tick(&mut d, &[1]);
    let picked = ticked(&d);
    press(&mut d, "people:title");
    d.key(egui::Key::End);
    d.type_text("ie");
    let (typed, reads) = (d.home().photos.alb.ppl.text.clone(), w.reads());
    assert!(typed.ends_with("ie"), "{typed}");
    d.frames(60);
    assert!(w.reads() > reads, "the page was read again meanwhile");
    assert_eq!((d.home().photos.alb.ppl.text.clone(), ticked(&d)), (typed, picked));
}

#[test]
fn escape_answers_the_question_and_leaves_the_ticks() {
    let (_, mut d) = page_of("p1");
    tick(&mut d, &[0, 1]);
    press(&mut d, "photos:sel:more");
    press(&mut d, "people:photos-not");
    d.key(egui::Key::Escape);
    d.frames(2);
    assert!(!on_screen(&d, "people:remove-yes"));
    assert_eq!(ticked(&d), ["a", "b"], "one Esc, one thing");
}

#[test]
fn delete_and_a_way_off_the_page_in_one_frame_bin_nothing_of_the_next_page() {
    let (w, mut d) = two_people();
    tick(&mut d, &[0]);
    let back = house::targets(&d.h.ctx)["people:back"].clone();
    let at = egui::pos2(back[0].as_f64().unwrap() as f32, back[1].as_f64().unwrap() as f32);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    d.h.event(egui::Event::PointerMoved(at));
    d.h.event(button(true));
    d.h.step();
    d.h.event(button(false));
    d.h.key_press(egui::Key::Delete);
    d.frames(1);
    press(&mut d, "person:1");
    d.frames(4);
    assert!(binned(&w).iter().all(|u| u == "api/files/a"), "at most the picture ticked on Ann's page: {:?}", binned(&w));
    assert_eq!(ticked(&d), [""; 0]);
}

/// Card 666: "Ann isn't in these…" about picture `at` of the page, sent and not answered yet.
fn take_out(d: &mut Driver, w: &World, at: usize) {
    w.server.on_fn(Method::Post, "api/photos/people/p1/remove", |_| Reply::Hold);
    w.server.on_fn(Method::Post, "api/photos/people/undo", |_| Reply::Hold);
    tick(d, &[at]);
    press(d, "photos:sel:more");
    press(d, "people:photos-not");
    press(d, "people:remove-yes");
}

fn answer(d: &mut Driver, w: &World, call: &str, code: u16, v: Value) {
    assert_eq!(w.server.answer_held(call, |_| Reply::Json(code, v.clone())), 1, "{call}");
    d.frames(4);
}

const TAKEN: &str = "api/photos/people/p1/remove";
const UNDO: &str = "api/photos/people/undo";

#[test]
fn undo_on_the_photos_tab_undoes_that_press_and_says_so_after_the_answer() {
    let (w, mut d) = page_of("p1");
    take_out(&mut d, &w, 0);
    let asked = body(&w.server.sent(Method::Post, TAKEN)[0]);
    assert_eq!(asked["photos"], json!(["a"]));
    let send = asked["send"].as_str().expect("the press has a name").to_string();
    answer(&mut d, &w, TAKEN, 200, json!({"id": "p1", "changed": 1, "left": 0, "record": 4}));
    assert!(painted(&d, "Took Ann out of 1 picture."));
    let reads = w.reads();
    press(&mut d, "message-bar:action");
    assert_eq!(body(&w.server.sent(Method::Post, UNDO)[0]), json!({"sends": [send]}));
    assert!(painted(&d, "Undoing…") && !painted(&d, "Undone"), "nothing is said before the answer");
    answer(&mut d, &w, UNDO, 200, json!({"back": 1, "left": 0, "early": 0}));
    assert!(painted(&d, "Undone."));
    assert!(w.reads() > reads, "the page is read again");
}

#[test]
fn undo_that_is_refused_says_so_and_can_be_pressed_again() {
    let (w, mut d) = page_of("p1");
    take_out(&mut d, &w, 0);
    answer(&mut d, &w, TAKEN, 200, json!({"id": "p1", "changed": 1, "left": 0, "record": 4}));
    press(&mut d, "message-bar:action");
    answer(&mut d, &w, UNDO, 500, json!({"error": "couldn't save"}));
    assert!(painted(&d, "Couldn't undo: couldn't save.") && !painted(&d, "Undone"));
    press(&mut d, "message-bar:action");
    assert_eq!(w.server.sent(Method::Post, UNDO).len(), 2);
    answer(&mut d, &w, UNDO, 200, json!({"back": 0, "left": 1, "early": 0}));
    assert!(painted(&d, "Nothing was undone: those faces have changed since."));
    assert!(!on_screen(&d, "message-bar:action"), "and nothing is left to undo");
}

/// Undo of a Yes when the change that had put the face there was undone meanwhile: the face stays, and
/// the bar says why and what takes it out.
#[test]
fn undo_that_leaves_a_yes_says_what_takes_the_face_out() {
    let (w, mut d) = page_of("p1");
    take_out(&mut d, &w, 0);
    answer(&mut d, &w, TAKEN, 200, json!({"id": "p1", "changed": 1, "left": 0, "record": 4}));
    press(&mut d, "message-bar:action");
    answer(&mut d, &w, UNDO, 200, json!({"back": 0, "left": 1, "yes": 1, "early": 0}));
    assert!(painted(&d, "Nothing was undone: only this Yes still says that it is Ann. \"Not Ann…\" takes the face out."));
    assert!(!on_screen(&d, "message-bar:action"));
}

/// The server did it, and no longer knows about it (its index was made again): nothing is put back,
/// so the bar may not say "Undone.".
#[test]
fn undo_of_a_change_the_server_no_longer_knows_says_that_nothing_was_undone() {
    let (w, mut d) = page_of("p1");
    take_out(&mut d, &w, 0);
    answer(&mut d, &w, TAKEN, 200, json!({"id": "p1", "changed": 1, "left": 0, "record": 4}));
    press(&mut d, "message-bar:action");
    answer(&mut d, &w, UNDO, 200, json!({"back": 0, "left": 0, "early": 1}));
    assert!(painted(&d, "Nothing was undone: the server no longer knows that change."));
    assert!(!painted(&d, "Undone") && !on_screen(&d, "message-bar:action"));
}

/// Undo before the first answer: the late answer (and the refusal of a press that came after its
/// own Undo) doesn't put the old words back.
fn undo_before_the_answer(code: u16, late: Value) {
    let (w, mut d) = page_of("p1");
    take_out(&mut d, &w, 0);
    press(&mut d, "message-bar:action");
    assert_eq!(w.server.sent(Method::Post, UNDO).len(), 1);
    answer(&mut d, &w, UNDO, 200, json!({"back": 0, "left": 0, "early": 1}));
    assert!(painted(&d, "Undone."));
    answer(&mut d, &w, TAKEN, code, late);
    assert!(!painted(&d, "Took Ann out"));
    assert_eq!(d.home().photos.error, None);
    assert!(!d.home().photos.alb.ppl.instant.busy());
}

#[test]
fn undo_before_a_late_answer_keeps_the_last_word() {
    undo_before_the_answer(200, json!({"id": "p1", "changed": 1, "left": 0, "record": 4}));
}

#[test]
fn undo_before_a_press_that_is_then_refused_as_undone_keeps_the_last_word() {
    undo_before_the_answer(409, json!({"error": "That was undone already."}));
}

#[test]
fn a_refused_press_leaves_no_undo_and_a_retry_brings_it_back() {
    let (w, mut d) = page_of("p1");
    take_out(&mut d, &w, 0);
    assert!(painted(&d, "Took Ann out of 1 picture."));
    let first = body(&w.server.sent(Method::Post, TAKEN)[0]);
    assert_eq!(w.server.answer_held(TAKEN, |_| Reply::Fail("no connection".into())), 1);
    d.frames(4);
    assert!(!painted(&d, "Took Ann out") && !on_screen(&d, "message-bar:action"));
    let said = d.home().photos.error.clone().unwrap();
    assert!(said.contains("It may or may not be saved"), "{said}");
    press(&mut d, "people:retry");
    let again = w.server.sent(Method::Post, TAKEN);
    assert_eq!((again.len(), body(&again[1])), (2, first), "the same press, under the same name");
    answer(&mut d, &w, TAKEN, 200, json!({"id": "p1", "changed": 1, "left": 0, "record": 4}));
    assert!(painted(&d, "Took Ann out of 1 picture.") && on_screen(&d, "message-bar:action"));
}

/// An answer about the press before the last one changes nothing about the last one's bar.
#[test]
fn a_late_answer_of_an_older_press_leaves_the_newest_bar_alone() {
    let (w, mut d) = page_of("p1");
    take_out(&mut d, &w, 0);
    press(&mut d, "message-bar:action");
    take_out(&mut d, &w, 1);
    let (a, b) = {
        let s = w.server.sent(Method::Post, TAKEN);
        (body(&s[0])["send"].clone(), body(&s[1])["send"].clone())
    };
    assert_ne!(a, b);
    answer(&mut d, &w, UNDO, 200, json!({"back": 0, "left": 1, "early": 0}));
    assert!(painted(&d, "Took Ann out of 1 picture.") && on_screen(&d, "message-bar:action"), "the newest press's own bar");
    assert_eq!(d.home().photos.error.as_deref(), Some("Nothing was undone: those faces have changed since."), "and the other's is not lost");
    press(&mut d, "message-bar:action");
    assert_eq!(body(&w.server.sent(Method::Post, UNDO)[1]), json!({"sends": [b]}));
}

#[test]
fn faces_that_changed_meanwhile_are_counted_in_the_bar() {
    let (w, mut d) = page_of("p1");
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    w.server.on_fn(Method::Post, "api/photos/people/p1/confirm", |_| Reply::Hold);
    let ann = d.home().photos.alb.open.clone().unwrap();
    d.home_mut().photos.fix_faces(&ctx, &store, &ann, super::people::fix::Job::Confirm, vec![11, 12, 13], "");
    d.frames(2);
    answer(&mut d, &w, "api/photos/people/p1/confirm", 200, json!({"id": "p1", "changed": 2, "left": 1, "record": 4}));
    assert!(painted(&d, "Confirmed 2 faces as Ann. 1 had changed meanwhile and was left alone."));
    d.home_mut().photos.fix_faces(&ctx, &store, &ann, super::people::fix::Job::Confirm, vec![11], "");
    d.frames(2);
    answer(&mut d, &w, "api/photos/people/p1/confirm", 200, json!({"id": "p1", "changed": 0, "left": 1}));
    assert!(painted(&d, "Nothing was changed. 1 had changed meanwhile and was left alone."));
    assert!(!on_screen(&d, "message-bar:action"));
}

/// Hide in the page's menu when the server left `theirs` faces to another account; the page after it.
fn hidden_with_left(theirs: usize) -> Driver {
    let (w, mut d) = page_of("p1");
    w.server.on(Method::Post, "api/photos/people/faces/ignore", json!({"changed": 0, "left": theirs, "theirs": theirs, "record": null}));
    press(&mut d, "people:more");
    press(&mut d, "people:menu-hide");
    d.frames(6);
    assert_eq!(w.server.sent(Method::Post, "api/photos/people/faces/ignore").len(), 1);
    d
}

// One page per test: a second one in the same test draws its first frame without fonts.
#[test]
fn hide_says_nothing_when_nothing_was_left() {
    assert!(!painted(&hidden_with_left(0), "someone else"));
}

#[test]
fn hide_says_one_was_left_for_someone_else() {
    says(&hidden_with_left(1), "1 was left as it is: someone else has named it.");
}

#[test]
fn hide_says_what_was_left_for_someone_else() {
    says(&hidden_with_left(5), "5 were left as they are: someone else has named them.");
}

/// "Not a face" in a card's right-click menu is about the whole person: what the server left is said
/// in the words of Hide.
#[test]
fn not_a_face_on_a_card_says_what_was_left_for_someone_else() {
    let (w, mut d) = two_people();
    w.server.on(Method::Post, "api/photos/people/p1/notface", json!({"id": "p1", "changed": 0, "left": 3, "theirs": 3, "record": null}));
    press(&mut d, "people:back");
    d.frames(4);
    let c = house::targets(&d.h.ctx)["person:0"].clone();
    let at = egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32);
    d.h.event(egui::Event::PointerMoved(at));
    d.h.step();
    for pressed in [true, false] {
        d.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        d.h.step();
    }
    d.frames(3);
    press(&mut d, "people:ctx-notface");
    d.frames(6);
    let sent = w.server.sent(Method::Post, "api/photos/people/p1/notface");
    assert_eq!(sent.iter().map(body).collect::<Vec<_>>(), [json!({})]);
    says(&d, "3 were left as they are: someone else has named them.");
}

/// Hide for several people in the list: one message with the sum of all the answers.
#[test]
fn hide_for_several_people_says_the_sum_once() {
    let (w, mut d) = two_people();
    for (key, n) in [("p1", 4), ("p2", 2)] {
        w.server.on(
            Method::Post,
            &format!("api/photos/people/{key}/ignore"),
            json!({"id": key, "changed": 0, "left": n, "theirs": n, "record": null}),
        );
    }
    press(&mut d, "people:back");
    d.frames(4);
    press(&mut d, "people:select");
    press(&mut d, "person:0");
    press(&mut d, "person:1");
    press(&mut d, "people:select-hide");
    d.frames(6);
    says(&d, "6 were left as they are: someone else has named them.");
}
