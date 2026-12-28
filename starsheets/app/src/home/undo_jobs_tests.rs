//! Card 539: one press on Undo belongs to one action of the person, however many requests or however long a
//! job it took. The small server here answers in the order the real one does: the start of a job at once with
//! its number, then its progress when asked, with the items only when the test lets the job end.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use egui::{Event, Key, Modifiers};
use serde_json::{Value as Json, json};

use super::driver::{Driver, FakeServer, Reply, Req};
use super::{Item, View, house};
use crate::store::Method;

/// Files f0 … f39 in the folder ada/Trips.
const FILES: usize = 40;

#[derive(Default)]
struct World {
    /// Every job started: its operation and its items (file ids, or names in the Bin).
    jobs: RefCell<Vec<(String, Vec<String>)>>,
    /// The jobs that have ended, by number.
    ended: RefCell<BTreeSet<usize>>,
    /// Refused items, with the reason; and items that went to Ann's Bin.
    refused: RefCell<BTreeMap<String, String>>,
    anns: RefCell<BTreeSet<String>>,
    /// The server doesn't say which file it is in Ann's Bin: nothing to ask it back by.
    no_ids: Cell<bool>,
    /// The next start is refused.
    no_start: Cell<bool>,
    /// The server has forgotten every job.
    forgot: Cell<bool>,
    /// What was asked one by one, in order.
    asked: RefCell<Vec<String>>,
}

fn body(r: &Req) -> Json {
    serde_json::from_slice(r.body.as_deref().unwrap_or(b"{}")).unwrap()
}

impl World {
    fn status(&self, n: usize) -> Json {
        let jobs = self.jobs.borrow();
        let (op, items) = &jobs[n - 1];
        if !self.ended.borrow().contains(&n) {
            return json!({"job": format!("j{n}"), "op": op, "state": "running", "total": items.len(), "done": 0, "results": [], "failed": []});
        }
        let (refused, anns) = (self.refused.borrow(), self.anns.borrow());
        let key = if op == "restore" { "bin" } else { "id" };
        let results: Vec<Json> = items
            .iter()
            .filter(|i| !refused.contains_key(*i))
            .map(|i| match op.as_str() {
                "move" => json!({"id": i, "path": format!("ada/Box/{i}.txt"),
                    "undo": {"id": i, "folder": "ada/Trips", "from": format!("ada/Box/{i}.txt"), "as": format!("{i}.txt")}}),
                _ if self.no_ids.get() && anns.contains(i) => json!({"bin": format!("{i}.txt"), "original": format!("ann/{i}.txt"), "space": "ann"}),
                _ => json!({key: i, "bin": format!("{}.txt", i.trim_end_matches(".txt")), "original": format!("ada/Trips/{i}.txt"),
                    "space": if anns.contains(i) { "ann" } else { "ada" }}),
            })
            .collect();
        let failed: Vec<Json> = items.iter().filter_map(|i| Some(json!({key: i, "why": refused.get(i)?}))).collect();
        json!({"job": format!("j{n}"), "op": op, "state": "done", "total": items.len(), "done": items.len(),
            "moved": results.len(), "results": results, "failed": failed})
    }
    /// The jobs asked for: "bin 30", "restore 30", ….
    fn started(&self) -> Vec<String> {
        self.jobs.borrow().iter().map(|(op, items)| format!("{op} {}", items.len())).collect()
    }
    fn items(&self, n: usize) -> Vec<String> {
        self.jobs.borrow()[n - 1].1.clone()
    }
    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }
}

fn world() -> (Rc<World>, Rc<FakeServer>) {
    let (w, s) = (Rc::new(World::default()), FakeServer::new());
    let files: Vec<Json> = (0..FILES)
        .map(|i| {
            json!({"changed_by": "ada", "folder": "ada/Trips", "id": format!("f{i}"), "modified": 1798131487 - i, "name": format!("f{i}.txt"),
                "owner": "ada", "role": "owner", "shared": false, "size": 5, "starred": false, "version": "18f43f0f933c6e3d-5"})
        })
        .collect();
    s.on(
        Method::Get,
        "api/files",
        json!({"admin": false, "extra_folders": [], "folders": ["ada", "ada/Trips", "ada/Box"], "moving": {}, "space": "ada", "files": files,
            "folder_info": {}, "people": [{"colour": "#C2185B", "name": "Ada", "username": "ada"}],
            "shared": {"files": [], "folders": [], "roles": {}}}),
    );
    let x = w.clone();
    s.on_fn(Method::Post, "api/files/batch", move |r| {
        if x.no_start.replace(false) {
            return Reply::Json(503, json!({"error": "No room for that now."}));
        }
        let v = body(r);
        let op = v["op"].as_str().unwrap().to_string();
        let items: Vec<String> = match v["ids"].as_array() {
            Some(ids) => ids.iter().map(|i| i.as_str().unwrap().to_string()).collect(),
            None => v["items"].as_array().unwrap().iter().map(|i| i["bin"].as_str().or(i["id"].as_str()).unwrap().to_string()).collect(),
        };
        x.jobs.borrow_mut().push((op, items));
        Reply::Json(202, json!({"job": format!("j{}", x.jobs.borrow().len()), "total": 1}))
    });
    for n in 1..=6 {
        let x = w.clone();
        s.on_fn(Method::Get, &format!("api/files/batch/j{n}"), move |_| {
            if x.forgot.get() { Reply::Json(404, json!({"error": "no such job"})) } else { Reply::Json(200, x.status(n)) }
        });
    }
    let x = w.clone();
    s.on_fn(Method::Delete, "api/files/*", move |r| {
        let id = r.path().rsplit('/').next().unwrap().to_string();
        x.asked.borrow_mut().push(format!("bin {id}"));
        Reply::Json(200, json!({"bin": format!("{id}.txt"), "ok": true, "original": format!("ada/Trips/{id}.txt"), "space": "ada"}))
    });
    let x = w.clone();
    s.on_fn(Method::Post, "api/bin/restore", move |r| {
        x.asked.borrow_mut().push(format!("back {}", r.query("name").unwrap().trim_end_matches(".txt")));
        Reply::Json(200, json!({"ok": true}))
    });
    (w, s)
}

fn start() -> (Rc<World>, Driver) {
    let (w, s) = world();
    let d = Driver::at_folder(&s, "ada/Trips");
    assert_eq!(d.home().files.len(), FILES, "the folder is listed");
    (w, d)
}

fn ids(r: std::ops::Range<usize>) -> Vec<String> {
    r.map(|i| format!("f{i}")).collect()
}

fn choose(d: &mut Driver, r: std::ops::Range<usize>) {
    d.home_mut().selected = ids(r).into_iter().map(Item::File).collect();
}

fn key(key: Key, modifiers: Modifiers) -> [Event; 2] {
    [true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers })
}

/// These keys in ONE drawn frame, then a moment without the job's end.
fn keys(d: &mut Driver, all: &[(Key, Modifiers)]) {
    for (k, m) in all {
        d.h.input_mut().events.extend(key(*k, *m));
    }
    d.frames(6);
}

const DEL: (Key, Modifiers) = (Key::Delete, Modifiers::NONE);
const UNDO: (Key, Modifiers) = (Key::Z, Modifiers::COMMAND);

/// Deletes f0 alone, all the way: the earlier action that must stay done.
fn one_deleted_before(w: &World, d: &mut Driver) {
    choose(d, 0..1);
    keys(d, &[DEL]);
    assert_eq!(w.asked(), ["bin f0"]);
}

fn ends(w: &World, d: &mut Driver, n: usize) {
    w.ended.borrow_mut().insert(n);
    d.frames(10);
}

fn press(d: &mut Driver, name: &str) {
    let t = house::targets(&d.h.ctx);
    let c = t.get(name).unwrap_or_else(|| panic!("no {name} on screen"));
    d.click_at(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32));
    d.frames(3);
}

/// `text` is painted somewhere.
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

fn names(r: std::ops::Range<usize>) -> Vec<String> {
    r.map(|i| format!("f{i}.txt")).collect()
}

#[test]
fn kittest_card539_undo_during_a_big_delete_waits_and_brings_back_exactly_those() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL, UNDO]);
    assert_eq!((w.started(), w.asked()), (vec!["bin 30".to_string()], vec!["bin f0".to_string()]), "nothing is undone yet");
    assert!(painted(&d, "Undo follows"), "it says that Undo waits");
    // Pressing again while it waits is the same press.
    keys(&mut d, &[UNDO]);
    ends(&w, &mut d, 1);
    assert_eq!(w.started(), ["bin 30", "restore 30"]);
    assert_eq!(w.items(2), names(1..31), "exactly what went");
    ends(&w, &mut d, 2);
    assert!(painted(&d, "30 items are back"));
    assert_eq!((w.started().len(), w.asked()), (2, vec!["bin f0".to_string()]), "the delete before it stays");
    // The next press is for that one.
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0", "back f0"]);
}

#[test]
fn kittest_card539_undo_right_after_a_big_delete_and_twice_waits_for_the_first_to_end() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL]);
    ends(&w, &mut d, 1);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.started(), ["bin 30", "restore 30"]);
    // A second press is for the action before; it waits until the first undo has ended.
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0"], "one at a time");
    ends(&w, &mut d, 2);
    assert_eq!(w.asked(), ["bin f0", "back f0"]);
}

#[test]
fn kittest_card539_undo_of_a_newer_action_does_not_touch_the_big_delete() {
    let (w, mut d) = start();
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL]);
    choose(&mut d, 0..1);
    keys(&mut d, &[DEL]);
    choose(&mut d, 35..36);
    keys(&mut d, &[DEL]);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0", "bin f35", "back f35"], "the newest is undone, without waiting for the older job");
    // The job ends after f0 went, but it was begun before: f0 is still the newer one.
    ends(&w, &mut d, 1);
    keys(&mut d, &[UNDO]);
    assert_eq!((w.started().len(), w.asked().last().cloned()), (1, Some("back f0".to_string())));
    keys(&mut d, &[UNDO]);
    assert_eq!(w.started(), ["bin 30", "restore 30"]);
}

#[test]
fn kittest_card539_an_undo_asked_early_keeps_to_its_delete_when_something_newer_is_done() {
    let (w, mut d) = start();
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL, UNDO]);
    choose(&mut d, 0..1);
    keys(&mut d, &[DEL]);
    ends(&w, &mut d, 1);
    assert_eq!((w.started(), w.asked()), (vec!["bin 30".to_string(), "restore 30".to_string()], vec!["bin f0".to_string()]));
}

#[test]
fn kittest_card539_a_delete_that_went_in_part_comes_back_in_that_part_and_says_the_rest() {
    let (w, mut d) = start();
    w.refused.borrow_mut().insert("f3".into(), "You can only view that.".into());
    w.anns.borrow_mut().extend(["f4".to_string(), "f5".to_string()]);
    w.no_ids.set(true);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL, UNDO]);
    ends(&w, &mut d, 1);
    let want: Vec<String> = names(1..31).into_iter().filter(|n| !["f3.txt", "f4.txt", "f5.txt"].contains(&n.as_str())).collect();
    assert_eq!(w.items(2), want);
    w.refused.borrow_mut().insert("f9.txt".into(), "It is no longer in the Bin.".into());
    ends(&w, &mut d, 2);
    assert!(painted(&d, "26 items are back"));
    assert!(painted(&d, "1 couldn't be put back"), "refused by the Bin");
    assert!(painted(&d, "2 are in someone else's Bin"), "what this person can't put back");
}

/// What went to Ann's Bin is asked back too, by whose Bin it is and which file; the server decides (card 586).
#[test]
fn kittest_card586_undo_also_asks_for_what_went_to_anns_bin() {
    let (w, mut d) = start();
    w.anns.borrow_mut().extend(["f4".to_string(), "f5".to_string()]);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL, UNDO]);
    ends(&w, &mut d, 1);
    assert_eq!(w.items(2).len(), 30);
    let sent = d.server.sent(Method::Post, "api/files/batch");
    let hers: Vec<Json> = body(&sent[1])["items"].as_array().unwrap().iter().filter(|i| i["space"] == "ann").cloned().collect();
    assert_eq!(hers.iter().map(|i| i["id"].as_str().unwrap()).collect::<Vec<_>>(), ["f4", "f5"]);
    w.refused.borrow_mut().insert("f5.txt".into(), "It is no longer in the Bin.".into());
    ends(&w, &mut d, 2);
    assert!(painted(&d, "29 items are back") && painted(&d, "1 couldn't be put back"));
}

#[test]
fn kittest_card539_a_delete_that_all_went_to_someone_elses_bin_says_it_cannot_be_undone() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    w.anns.borrow_mut().extend(ids(1..31));
    w.no_ids.set(true);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL, UNDO]);
    ends(&w, &mut d, 1);
    assert_eq!((w.started().len(), w.asked()), (1, vec!["bin f0".to_string()]));
    assert!(painted(&d, "That can't be undone from here. What isn't in your Bin is in someone else's, and only they can put it back."));
}

#[test]
fn kittest_card539_a_big_delete_that_never_began_leaves_the_action_before_it_alone() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    choose(&mut d, 1..31);
    w.no_start.set(true);
    keys(&mut d, &[DEL, UNDO]);
    d.frames(10);
    assert_eq!((w.started().len(), w.asked()), (0, vec!["bin f0".to_string()]), "nothing to undo: not the older one instead");
    assert_eq!(d.home().error.as_deref(), Some("No room for that now."));
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0", "back f0"], "and Undo still works afterwards");
}

#[test]
fn kittest_card539_a_job_the_server_no_longer_knows_does_not_block_undo() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL, UNDO]);
    w.forgot.set(true);
    d.frames(16);
    assert_eq!((w.started().len(), w.asked()), (1, vec!["bin f0".to_string()]), "nothing else is undone instead");
    assert!(d.home().error.as_deref().is_some_and(|e| e.contains("Look in the Bin")), "{:?}", d.home().error);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0", "back f0"]);
}

#[test]
fn kittest_card539_an_undo_that_could_not_begin_can_be_asked_again() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL]);
    ends(&w, &mut d, 1);
    w.no_start.set(true);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.started(), ["bin 30"]);
    keys(&mut d, &[UNDO]);
    assert_eq!((w.started(), w.asked()), (vec!["bin 30".to_string(), "restore 30".to_string()], vec!["bin f0".to_string()]));
}

#[test]
fn kittest_card539_the_bars_undo_is_for_what_the_bar_says() {
    let (w, mut d) = start();
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL]);
    ends(&w, &mut d, 1);
    choose(&mut d, 0..1);
    keys(&mut d, &[DEL]);
    assert!(painted(&d, "30 items moved to the Bin"));
    let t = house::targets(&d.h.ctx);
    assert!(t.get("message-bar").is_some(), "the message about f0 is up too, and must not cover the bar's Undo");
    press(&mut d, "job-bar:undo");
    assert_eq!((w.started(), w.asked()), (vec!["bin 30".to_string(), "restore 30".to_string()], vec!["bin f0".to_string()]));
    ends(&w, &mut d, 2);
    keys(&mut d, &[UNDO]);
    assert_eq!((w.started().len(), w.asked()), (2, vec!["bin f0".to_string(), "back f0".to_string()]), "the big delete is undone already");
    keys(&mut d, &[UNDO]);
    assert_eq!((w.started().len(), w.asked().len()), (2, 2), "and nothing is left to undo, not that delete once more");
}

/// A second tab (or a reloaded page) shows the job that runs, but the delete is not its own.
#[test]
fn kittest_card539_ctrl_z_does_not_undo_the_delete_of_another_tab_its_bar_does() {
    let (w, s) = world();
    w.jobs.borrow_mut().push(("bin".into(), ids(1..31)));
    let x = w.clone();
    s.on_fn(Method::Get, "api/files/batch", move |_| Reply::Json(200, json!([x.status(1)])));
    let mut d = Driver::at_folder(&s, "ada/Trips");
    one_deleted_before(&w, &mut d);
    d.frames(6);
    ends(&w, &mut d, 1);
    keys(&mut d, &[UNDO]);
    assert_eq!((w.started().len(), w.asked()), (1, vec!["bin f0".to_string(), "back f0".to_string()]), "this tab's own action");
    keys(&mut d, &[UNDO]);
    assert_eq!(w.started().len(), 1, "not the other tab's");
    press(&mut d, "job-bar:undo");
    assert_eq!(w.started(), ["bin 30", "restore 30"], "a click on its own bar is meant for it");
}

#[test]
fn kittest_card539_undo_during_a_big_move_waits_for_it() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    choose(&mut d, 1..31);
    let items = d.home().selected.clone();
    let ctx = d.h.ctx.clone();
    d.home_mut().send_unchecked(&ctx, items, "ada/Box", true);
    keys(&mut d, &[UNDO]);
    assert_eq!((w.started(), w.asked()), (vec!["move 30".to_string()], vec!["bin f0".to_string()]));
    ends(&w, &mut d, 1);
    assert_eq!((w.started(), w.items(2)), (vec!["move 30".to_string(), "move 30".to_string()], ids(1..31)), "the same files, the other way");
    ends(&w, &mut d, 2);
    assert_eq!((w.started().len(), w.asked()), (2, vec!["bin f0".to_string()]), "and only that");
}

/// One file goes to another disk: the server answers with a transfer, which can take minutes.
#[test]
fn kittest_card539_undo_during_a_move_to_another_disk_waits_for_it() {
    let (w, s) = world();
    let state = Rc::new(RefCell::new("copying"));
    let moves: Rc<RefCell<Vec<String>>> = Rc::default();
    let m = moves.clone();
    s.on_fn(Method::Post, "api/files/f1/move", move |r| {
        m.borrow_mut().push(r.query("folder").unwrap().replace("%2F", "/"));
        Reply::Json(202, json!({"moving": true, "job": format!("t{}", m.borrow().len())}))
    });
    for t in ["t1", "t2"] {
        let x = state.clone();
        s.on_fn(Method::Get, &format!("api/transfers/{t}"), move |_| {
            Reply::Json(200, json!({"job": t, "state": *x.borrow(), "bytes": 10, "done": 1, "message": ""}))
        });
    }
    let mut d = Driver::at_folder(&s, "ada/Trips");
    one_deleted_before(&w, &mut d);
    let ctx = d.h.ctx.clone();
    d.home_mut().send_unchecked(&ctx, vec![Item::File("f1".into())], "ada/Box", true);
    keys(&mut d, &[UNDO]);
    assert_eq!((moves.borrow().len(), w.asked()), (1, vec!["bin f0".to_string()]), "it waits, and leaves the delete before it alone");
    *state.borrow_mut() = "done";
    d.frames(10);
    assert_eq!((moves.borrow().clone(), w.asked()), (vec!["ada/Box".to_string(), "ada/Trips".to_string()], vec!["bin f0".to_string()]));
}

/// Undo of a move out of a shared drive asks first who has access; when that can't be read, nothing is undone.
#[test]
fn kittest_card539_an_undo_whose_question_could_not_be_asked_is_still_the_next_one() {
    for (code, said) in [(500, "Try Undo again"), (409, "That drive is busy.")] {
        undo_refused_at_its_question(code, said);
    }
}

fn undo_refused_at_its_question(code: u16, said: &str) {
    let (w, s) = world();
    s.on(Method::Get, "api/drives/tp01", json!({"members": []}));
    let asked = Rc::new(Cell::new(0));
    let n = asked.clone();
    s.on_fn(Method::Get, "api/drives/tp01/move-preview", move |_| {
        n.set(n.get() + 1);
        Reply::Json(code, json!({"error": "That drive is busy."}))
    });
    let mut d = Driver::at_folder(&s, "ada/Trips");
    one_deleted_before(&w, &mut d);
    let step = super::undo::Step::File { id: "t1".into(), was: "+tp01/Rota.xlsx".into(), now: "ada/Rota.xlsx".into() };
    d.home_mut().undo.record("Moved to My files".into(), vec![step]);
    keys(&mut d, &[UNDO]);
    d.frames(4);
    // The server can't say who has access: Undo did nothing, and says so.
    let h = d.home();
    let log: Vec<String> = s.sent(Method::Get, "api/drives*").into_iter().map(|r| r.url).collect();
    let state = (asked.get(), h.moves.drive_move.is_some(), h.undo.done.len(), h.undo.waiting.len(), h.note_text(), log);
    assert!(h.error.as_deref().is_some_and(|e| e.contains(said)), "{code}: {:?} {state:?}", h.error);
    keys(&mut d, &[UNDO]);
    assert_eq!((asked.get(), w.asked()), (2, vec!["bin f0".to_string()]), "again the same one, not the delete before it");
}

/// The view is Drive's folder in all of these.
#[test]
fn kittest_card539_the_tests_look_at_the_folder() {
    let (_, d) = start();
    assert!(matches!(&d.home().view, Some(View::Mine(p)) if p == "ada/Trips"));
}

// ---- From the independent review: each of these says what a person may expect.

/// The connection drops just after the server took the delete: it runs, but the page never hears its number.
#[test]
fn kittest_card539_a_delete_whose_start_answer_is_lost_is_not_answered_by_undoing_the_older_one() {
    let (w, s) = world();
    let x = w.clone();
    s.on_fn(Method::Post, "api/files/batch", move |r| {
        let ids = body(r)["ids"].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_string()).collect();
        x.jobs.borrow_mut().push(("bin".into(), ids));
        Reply::Fail("connection lost".into())
    });
    let mut d = Driver::at_folder(&s, "ada/Trips");
    one_deleted_before(&w, &mut d);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL]);
    assert_eq!(w.started(), ["bin 30"], "the server has it");
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0"], "Ctrl+Z is for the delete of 30, never for f0");
}

/// All of a big delete went to Ann's Bin; Ctrl+Z comes AFTER it ended.
#[test]
fn kittest_card539_ctrl_z_after_a_delete_that_cannot_be_undone_does_not_undo_the_older_one() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    w.anns.borrow_mut().extend(ids(1..31));
    w.no_ids.set(true);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL]);
    ends(&w, &mut d, 1);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0"], "Ctrl+Z is for the delete just done");
}

/// A folder goes to another disk where that name is taken: the real server answers with the name it chose
/// ("path": "ada/Box/Big (2)", store/transfer.rs begin_transfer), and may choose again at the end. Undo must be for that folder.
#[test]
fn kittest_card539_undo_of_a_move_to_another_disk_takes_the_folder_that_moved_not_the_one_already_there() {
    let (_w, s) = world();
    let sent: Rc<RefCell<Vec<String>>> = Rc::default();
    let m = sent.clone();
    s.on_fn(Method::Post, "api/folders/move", move |r| {
        m.borrow_mut().push(r.query("path").unwrap().replace("%2F", "/").replace("%20", " "));
        Reply::Json(200, json!({"moving": true, "job": format!("t{}", m.borrow().len()), "path": "ada/Box/Big (2)"}))
    });
    for t in ["t1", "t2"] {
        s.on_fn(Method::Get, &format!("api/transfers/{t}"), move |_| {
            Reply::Json(200, json!({"job": t, "state": "done", "path": "ada/Box/Big (3)", "bytes": 10, "done": 10, "message": ""}))
        });
    }
    let mut d = Driver::at_folder(&s, "ada/Trips");
    let ctx = d.h.ctx.clone();
    d.home_mut().send_unchecked(&ctx, vec![Item::Folder("ada/Trips/Big".into())], "ada/Box", true);
    d.frames(12);
    keys(&mut d, &[UNDO]);
    assert_eq!(*sent.borrow(), ["ada/Trips/Big", "ada/Box/Big (3)"], "the second is what Undo moves back");
}

/// Undo of a move out of a drive asks first; Cancel there means "not now", not "forget it and take the one before".
#[test]
fn kittest_card539_cancelling_the_question_of_an_undo_keeps_that_undo() {
    let (w, s) = world();
    s.on(Method::Get, "api/drives/tp01", json!({"members": []}));
    s.on(Method::Get, "api/drives/tp01/move-preview", json!({"loses": [], "people": []}));
    let mut d = Driver::at_folder(&s, "ada/Trips");
    one_deleted_before(&w, &mut d);
    let step = super::undo::Step::File { id: "t1".into(), was: "+tp01/Rota.xlsx".into(), now: "ada/Rota.xlsx".into() };
    d.home_mut().undo.record("Moved to My files".into(), vec![step]);
    keys(&mut d, &[UNDO]);
    d.frames(4);
    assert!(d.home().drive_move_ask().is_some(), "the question is open");
    let t = house::targets(&d.h.ctx);
    let name =
        t.as_object().unwrap().keys().find(|k| k.starts_with("drive:movein") && k.contains("cancel")).unwrap_or_else(|| panic!("{:?}", t)).clone();
    press(&mut d, &name);
    d.frames(4);
    assert!(d.home().moves.drive_move.is_none(), "closed");
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0"], "still the move, not the delete before it");
}

/// Two files moved, one of them to another disk. The Undo of the small one is refused: that must be said.
#[test]
fn kittest_card539_a_refused_part_of_an_undo_is_said_when_another_part_runs_as_a_job() {
    let (_w, s) = world();
    s.on(Method::Post, "api/files/f1/move", json!({"moving": true, "job": "t1"}));
    s.on_fn(Method::Post, "api/files/f2/move", |_| Reply::Json(409, json!({"error": "That name is taken there now."})));
    s.on(Method::Get, "api/transfers/t1", json!({"job": "t1", "state": "copying", "bytes": 10, "done": 1, "message": ""}));
    let mut d = Driver::at_folder(&s, "ada/Trips");
    let step = |i: &str| super::undo::Step::File { id: i.into(), was: format!("ada/Trips/{i}.txt"), now: format!("ada/Box/{i}.txt") };
    // Undone newest first: the job's answer comes before the refusal.
    d.home_mut().undo.record("2 items moved to Box".into(), vec![step("f2"), step("f1")]);
    keys(&mut d, &[UNDO]);
    d.frames(6);
    assert!(d.home().error.as_deref().is_some_and(|e| e.contains("taken")), "error: {:?}, note: {:?}", d.home().error, d.home().note_text());
}

/// Cancel of the bar "Putting 30 back" half-way: what is still in the Bin can be asked for again.
#[test]
fn kittest_card539_ctrl_z_after_cancelling_an_undo_does_not_undo_the_older_action() {
    let (w, mut d) = start();
    one_deleted_before(&w, &mut d);
    choose(&mut d, 1..31);
    keys(&mut d, &[DEL]);
    ends(&w, &mut d, 1);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.started(), ["bin 30", "restore 30"]);
    d.server.on(
        Method::Get,
        "api/files/batch/j2",
        json!({"job": "j2", "op": "restore", "state": "cancelled", "total": 30, "done": 10,
        "moved": 10, "results": [], "failed": []}),
    );
    d.frames(10);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0"], "20 of the 30 are still in the Bin: Ctrl+Z is not for f0");
}

/// One file that went to Ann's Bin: Undo asks for that very file there (card 586).
#[test]
fn kittest_card586_undo_of_one_file_in_anns_bin_says_whose_and_which() {
    let (w, s) = world();
    let mut d = Driver::at_folder(&s, "ada/Trips");
    one_deleted_before(&w, &mut d);
    s.on_fn(Method::Delete, "api/files/*", |_| Reply::Json(200, json!({"bin": "x", "space": "ann", "original": "ann/x"})));
    choose(&mut d, 1..2);
    keys(&mut d, &[DEL, UNDO]);
    assert_eq!(w.asked(), ["bin f0", "back x"]);
    let r = s.sent(Method::Post, "api/bin/restore").remove(0);
    assert_eq!((r.query("space").as_deref(), r.query("id").as_deref()), (Some("ann"), Some("f1")));
}

/// One folder deleted that went to Ann's Bin, or a file whose answer was lost: Ctrl+Z is not for the older delete.
#[test]
fn kittest_card539_ctrl_z_after_a_small_delete_that_cannot_be_undone_says_so() {
    for lost in [false, true] {
        let (w, s) = world();
        let mut d = Driver::at_folder(&s, "ada/Trips");
        one_deleted_before(&w, &mut d);
        s.on_fn(
            Method::Delete,
            "api/files/*",
            move |_| {
                if lost { Reply::Fail("connection lost".into()) } else { unreachable!("a folder is deleted") }
            },
        );
        s.on(Method::Delete, "api/folders", json!({"bin": "x", "space": "ann", "original": "ann/x"}));
        choose(&mut d, 1..2);
        if !lost {
            d.home_mut().selected = [Item::Folder("ada/Box".into())].into_iter().collect();
        }
        keys(&mut d, &[DEL]);
        keys(&mut d, &[UNDO]);
        assert_eq!(w.asked(), ["bin f0"], "lost: {lost}");
        assert!(d.home().note_text().is_some_and(|n| n.starts_with("That can't be undone from here.")), "{:?}", d.home().note_text());
        keys(&mut d, &[UNDO]);
        assert_ne!(w.asked(), ["bin f0"], "the next one is for f0 (lost: {lost})");
    }
}

/// A copy has no undo: Ctrl+Z says so, and is not for the delete before it.
#[test]
fn kittest_card539_ctrl_z_after_a_copy_says_what_to_do_instead() {
    let (w, s) = world();
    let mut d = Driver::at_folder(&s, "ada/Trips");
    one_deleted_before(&w, &mut d);
    let ctx = d.h.ctx.clone();
    d.home_mut().send_unchecked(&ctx, vec![Item::File("f1".into())], "ada/Box", false);
    d.frames(4);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f0"]);
    assert_eq!(d.home().note_text(), Some("That can't be undone from here. Delete the copy instead."));
}

/// The server's first answer names the folder; the status answer may leave the path out.
#[test]
fn kittest_card539_undo_of_a_move_to_another_disk_uses_the_name_of_the_first_answer() {
    let (_w, s) = world();
    let sent: Rc<RefCell<Vec<String>>> = Rc::default();
    let m = sent.clone();
    s.on_fn(Method::Post, "api/folders/move", move |r| {
        m.borrow_mut().push(r.query("path").unwrap().replace("%2F", "/").replace("%20", " "));
        Reply::Json(200, json!({"moving": true, "job": "t1", "path": "ada/Box/Big (2)"}))
    });
    s.on(Method::Get, "api/transfers/t1", json!({"job": "t1", "state": "done", "bytes": 10, "done": 10, "message": ""}));
    let mut d = Driver::at_folder(&s, "ada/Trips");
    let ctx = d.h.ctx.clone();
    d.home_mut().send_unchecked(&ctx, vec![Item::Folder("ada/Trips/Big".into())], "ada/Box", true);
    d.frames(12);
    keys(&mut d, &[UNDO]);
    assert_eq!(*sent.borrow(), ["ada/Trips/Big", "ada/Box/Big (2)"]);
}

/// A small move, a new name or a change of who has access whose answer is lost: Ctrl+Z is not for the older delete.
#[test]
fn kittest_card539_ctrl_z_after_a_small_change_whose_answer_is_lost_says_so() {
    for what in ["move", "rename", "share"] {
        let (w, s) = world();
        let mut d = Driver::at_folder(&s, "ada/Trips");
        one_deleted_before(&w, &mut d);
        let sent = Rc::new(Cell::new(0));
        for url in ["api/files/*", "api/share*"] {
            let n = sent.clone();
            s.on_fn(Method::Post, url, move |_| {
                n.set(n.get() + 1);
                Reply::Fail("connection lost".into())
            });
        }
        let ctx = d.h.ctx.clone();
        let f1 = Item::File("f1".into());
        match what {
            "move" => d.home_mut().send_unchecked(&ctx, vec![f1], "ada/Box", true),
            "rename" => d.home_mut().commit_rename(&ctx, &f1, "new.txt", false),
            _ => d.home_mut().post_sharing(&ctx, &f1, &json!({"on": true}), "Shared".into(), Some(json!({"on": false}))),
        }
        d.frames(4);
        assert_eq!(sent.get(), 1, "{what} was asked for");
        keys(&mut d, &[UNDO]);
        assert_eq!(w.asked(), ["bin f0"], "{what}");
        assert!(
            d.home().note_text().is_some_and(|n| n.starts_with("That can't be undone from here. It isn't known how that ended")),
            "{what}: {:?}",
            d.home().note_text()
        );
        keys(&mut d, &[UNDO]);
        assert_eq!(w.asked(), ["bin f0", "back f0"], "the next one is for f0 ({what})");
    }
}

/// Two deleted, the answer for one is lost: Undo brings the other back and says that isn't all.
#[test]
fn kittest_card539_undo_of_a_delete_half_lost_says_it_is_not_all_of_it() {
    let (w, s) = world();
    let mut d = Driver::at_folder(&s, "ada/Trips");
    let x = w.clone();
    s.on_fn(Method::Delete, "api/files/*", move |r| {
        let id = r.path().rsplit('/').next().unwrap().to_string();
        if id == "f1" {
            return Reply::Fail("connection lost".into());
        }
        x.asked.borrow_mut().push(format!("bin {id}"));
        Reply::Json(200, json!({"bin": format!("{id}.txt"), "ok": true, "original": format!("ada/Trips/{id}.txt"), "space": "ada"}))
    });
    choose(&mut d, 1..3);
    keys(&mut d, &[DEL]);
    keys(&mut d, &[UNDO]);
    assert_eq!(w.asked(), ["bin f2", "back f2"]);
    assert!(d.home().note_text().is_some_and(|n| n.contains("but not all of it. It isn't known")), "{:?}", d.home().note_text());
}
