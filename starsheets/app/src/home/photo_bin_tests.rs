//! Card 586: "Move to bin" on others' pictures, on the whole home screen with real clicks: the server is asked, the
//! question says whose Bin, and only a yes starts the one job, whose bar has the Undo. The answers have the real
//! server's shape (bin_restore_tests.rs there asks for the same ones).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::super::driver::{Driver, FakeServer, Reply, Req};
use super::*;
use serde_json::json;

const WITH_ME: &str = "photos:tree:row:h:shared";
const SWITCH: &str = "photos:head:switch";
const BIN: &str = "photos:head:sel:bin";
const YES: &str = "photos-bin:ok";
const NO: &str = "photos-bin:cancel";

#[derive(Default)]
struct World {
    /// What the server says may go: file id → whose Bin.
    may: RefCell<Json>,
    /// The bodies of the jobs begun.
    jobs: RefCell<Vec<Json>>,
    ended: Cell<bool>,
    /// The next request of this operation gets no answer; it did run (true) or didn't.
    lose: RefCell<Option<(String, bool)>>,
    /// In this job (its number) Sam's Bin couldn't be looked into for "b".
    away: Cell<usize>,
    /// That job is read long after its end: its counts and what failed, without marks.
    late: Cell<bool>,
    /// That many times the list of my jobs answers with an error of the server's own.
    list_fails: Cell<usize>,
    /// The job with this number breaks off with the server's sentence: after its first item, or before any.
    broke: Cell<Option<(usize, bool)>>,
    /// It broke off because its own record couldn't be saved: what it counts may be too little.
    unsure: Cell<bool>,
}

const UNREAD: &str = "Starbase couldn't read who shares what a moment ago, so this was left as it was. Try again.";

impl World {
    fn status(&self, n: usize) -> Json {
        let b = &self.jobs.borrow()[n - 1];
        let op = b["op"].as_str().unwrap();
        let items = b["ids"].as_array().or(b["items"].as_array()).unwrap();
        let (id, total) = (format!("j{n}"), items.len());
        if !self.ended.get() {
            return json!({"job": id, "op": op, "state": "running", "total": total, "done": 0, "results": [], "failed": []});
        }
        let away = |i: &&Json| self.away.get() == n && i["id"] == "b";
        let failed: Vec<Json> = items
            .iter()
            .filter(away)
            .map(|i| json!({"bin": i["bin"], "space": i["space"], "why": "Starbase couldn't look into that Bin. Try again.", "again": true}))
            .collect();
        let results: Vec<Json> = items
            .iter()
            .filter(|i| !away(i))
            .map(|i| match i.as_str() {
                Some(f) => json!({"id": f, "bin": format!("{f}.jpg"), "original": format!("sam/Trip/{f}.jpg"), "space": self.may.borrow()[f]}),
                // The second of them got another name.
                None if i["id"] == "b" => json!({"id": "b", "bin": i["bin"], "space": i["space"], "path": "sam/Trip/b (2).jpg", "ok": true}),
                None => json!({"id": i["id"], "bin": i["bin"], "space": i["space"], "path": i["original"], "ok": true}),
            })
            .collect();
        let mut v = json!({"job": id, "op": op, "state": "done", "total": total, "done": total, "moved": results.len(), "results": results,
            "failed": failed, "mark": b["mark"]});
        if let Some((_, some)) = self.broke.get().filter(|b| b.0 == n) {
            let first: Vec<Json> = v["results"].as_array().unwrap().iter().take(usize::from(some)).cloned().collect();
            (v["state"], v["message"], v["moved"], v["done"]) = (json!("failed"), json!(UNREAD), json!(first.len()), json!(first.len()));
            v["results"] = json!(first);
            if self.unsure.get() {
                (v["unsure"], v["message"]) = (json!(true), json!("The files are at their new place."));
            }
        }
        if self.late.get() && self.away.get() == n {
            (v["results"], v["summary"]) = (json!([]), json!(true));
            v["failed"].as_array_mut().unwrap().iter_mut().for_each(|f| drop(f.as_object_mut().unwrap().remove("again")));
        }
        v
    }
    fn answer(&self, r: &Req) -> Reply {
        if r.method == Method::Get {
            let Some(n) = r.path().rsplit("/j").next().and_then(|n| n.parse().ok()) else {
                if self.list_fails.get() > 0 {
                    self.list_fails.set(self.list_fails.get() - 1);
                    return Reply::Json(500, json!({"error": "not now"}));
                }
                return Reply::Json(200, (1..=self.jobs.borrow().len()).map(|n| self.status(n)).collect());
            };
            return Reply::Json(200, self.status(n));
        }
        let b: Json = serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
        let lost = self.lose.borrow_mut().take_if(|l| b["op"] == l.0.as_str());
        if b["op"] == "ask_bin" {
            return if lost.is_some() { Reply::Fail("the connection was lost".into()) } else { Reply::Json(200, json!({"may": *self.may.borrow()})) };
        }
        if lost.as_ref().is_none_or(|l| l.1) {
            self.jobs.borrow_mut().push(b.clone());
        }
        let n = self.jobs.borrow().len();
        if lost.is_some() { Reply::Fail("the connection was lost".into()) } else { Reply::Json(202, json!({"job": format!("j{n}"), "total": 1})) }
    }
}

struct T {
    s: Rc<FakeServer>,
    w: Rc<World>,
    d: Driver,
}

/// `v…` I may only look at, `inalbum…` is seen through an album alone; `raw` has a RAW file beside it.
fn pic(id: &str) -> Json {
    let album = if id.starts_with("inalbum") { json!("sam/a1") } else { Json::Null };
    let stack = if id == "raw" { json!([{"id": "raw2", "name": "raw.nef", "size": 9}]) } else { json!([]) };
    json!({"id": id, "name": format!("{id}.jpg"), "folder": "sam/Trip", "size": 900, "modified": 1_700_000_000, "state": "ready", "media": "image/jpeg",
        "v": "0011223344556677", "width": 60, "height": 40, "starred": false, "role": if id.starts_with(['v', 'i']) { "view" } else { "edit" },
        "owner": "sam", "owner_name": "Sam", "album": album, "stack": stack})
}

/// Bob's "Shared with me", with these pictures in one grid; `may` go to Sam's Bin.
fn page(ids: &[&str], may: &[&str]) -> T {
    let (s, w) = (FakeServer::new(), Rc::new(World::default()));
    *w.may.borrow_mut() = may.iter().map(|i| (i.to_string(), json!("sam"))).collect::<serde_json::Map<_, _>>().into();
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [], "folders": ["bob", "sam/Trip"], "admin": false, "space": "bob", "folder_info": {},
            "shared": {"roles": {"sam/Trip": "editor"}, "folders": ["sam/Trip"], "files": []},
            "people": [{"username": "sam", "name": "Sam"}], "moving": {}, "extra_folders": []}),
    );
    s.on(Method::Get, "api/drives", json!({"drives": [], "notices": []}));
    let (x, all) = (w.clone(), ids.iter().map(|i| pic(i)).collect::<Vec<_>>());
    s.on_fn(Method::Get, "api/photos", move |r| {
        // What went to the Bin isn't listed until it is back.
        let jobs = x.jobs.borrow();
        let gone = |p: &&Json| match jobs.last() {
            Some(b) if x.ended.get() && b["op"] == "bin" => b["ids"].as_array().unwrap().contains(&p["id"]),
            _ => false,
        };
        let photos: Vec<&Json> = if r.query("shared").is_some() { all.iter().filter(|p| !gone(p)).collect() } else { Vec::new() };
        Reply::Json(
            200,
            json!({"enabled": true, "role": "view", "photos": photos, "waiting": 0, "reading": false, "incomplete": false, "folders": {"bob": 0},
                "favourites": 0, "total": 0, "gen": "1.1.1", "shared_folders": {"sam/Trip": 2}, "drive_folders": {}}),
        )
    });
    s.on(Method::Get, "api/photos/shared", json!({"folders": [], "albums": [], "photos": [], "next": null}));
    s.on_fn(Method::Get, "api/photos/thumb/*", |_| Reply::Hold);
    for (m, p) in [(Method::Get, "api/files/batch"), (Method::Post, "api/files/batch"), (Method::Get, "api/files/batch/*")] {
        let w = w.clone();
        s.on_fn(m, p, move |r| w.answer(r));
    }
    let mut d = Driver::photos(&s);
    d.home_mut().photo_nav.tree_open = true;
    d.frames(6);
    let mut t = T { s, w, d };
    t.hit(WITH_ME);
    t.hit(SWITCH);
    assert_eq!(t.listed(), ids, "control: they are listed");
    t
}

impl T {
    fn has(&self, target: &str) -> bool {
        crate::house::targets(&self.d.h.ctx).get(target).is_some()
    }
    fn hit(&mut self, target: &str) {
        let c = crate::house::targets(&self.d.h.ctx).get(target).unwrap_or_else(|| panic!("no {target}")).clone();
        self.d.click_at(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32));
        self.d.frames(4);
    }
    fn act(&mut self, act: photos::Act, ids: &[&str]) {
        let ctx = self.d.h.ctx.clone();
        let Home { photos, store, .. } = self.d.home_mut();
        photos.act(&ctx, store, act, ids.iter().map(|i| i.to_string()).collect(), None);
        self.d.frames(4);
    }
    /// All of them are ticked, and Move to bin is clicked in the bar.
    fn bin_all(&mut self) {
        self.act(photos::Act::SelectAll, &[]);
        self.hit(BIN);
    }
    fn listed(&self) -> Vec<String> {
        self.d.home().photos.pics.iter().map(|p| p.id.clone()).collect()
    }
    fn asked(&self) -> usize {
        self.s
            .sent(Method::Post, "api/files/batch")
            .iter()
            .filter(|r| r.body.as_deref().is_some_and(|b| b.windows(7).any(|w| w == b"ask_bin")))
            .count()
    }
    fn jobs(&self) -> Vec<Json> {
        self.w.jobs.borrow().clone()
    }
    /// The job on the bar ends.
    fn ends(&mut self) {
        self.w.ended.set(true);
        self.d.idle("the job ends");
        self.d.frames(8);
    }
    /// So many seconds go by on the page.
    fn secs(&mut self, secs: f64) {
        let time = |t: &T| t.d.h.ctx.input(|i| i.time);
        let end = time(self) + secs;
        while time(self) < end {
            self.d.frames(1);
        }
    }
    /// Until a bar is there, `most` seconds at most (an ended one goes away by itself).
    fn bar_comes(&mut self, most: f64) {
        let time = |t: &T| t.d.h.ctx.input(|i| i.time);
        let end = time(self) + most;
        while self.d.home().batch.job.is_none() && time(self) < end {
            self.d.frames(1);
        }
        self.d.frames(4);
    }
    /// How often the page asked for the list of its jobs.
    fn lists(&self) -> usize {
        self.s.sent(Method::Get, "api/files/batch").len()
    }
    /// All go, and the start gets no answer although it ran.
    fn loses_its_start(&mut self) {
        *self.w.lose.borrow_mut() = Some(("bin".into(), true));
        self.bin_all();
        self.w.ended.set(true);
        self.hit(YES);
    }
    fn bar(&self) -> (String, String) {
        let b = self.d.home().batch.job.as_ref().expect("a bar").bar();
        (b.title, b.detail.unwrap_or_default())
    }
}

#[test]
fn kittest_card586_the_question_then_one_job_then_undo() {
    let mut t = page(&["a", "b", "raw", "v1", "c"], &["a", "b", "raw", "raw2"]);
    t.bin_all();
    t.d.expect_text("Move 3 pictures to the Bin?");
    t.d.expect_text("Sam\u{2019}s Bin");
    assert_eq!((t.jobs().len(), t.listed().len()), (0, 5), "nothing went before the yes");
    t.hit(YES);
    let job = t.jobs().pop().expect("the job");
    let mut ids: Vec<&str> = job["ids"].as_array().unwrap().iter().filter_map(Json::as_str).collect();
    ids.sort();
    assert_eq!((ids, &job["op"], &job["bins"]), (vec!["a", "b", "raw", "raw2"], &json!("bin"), &json!(["sam"])));
    assert_eq!(t.listed(), ["v1", "c"]);
    t.ends();
    assert_eq!(t.bar(), ("3 pictures moved to Sam\u{2019}s Bin".into(), "2 were left out.".into()));
    t.w.ended.set(false);
    t.d.click_last("Undo");
    t.d.frames(4);
    let back = t.jobs().pop().unwrap();
    assert_eq!((t.jobs().len(), &back["op"], back["items"].as_array().unwrap().len()), (2, &json!("restore"), 4), "one Undo for all");
    assert!(
        back["items"].as_array().unwrap().contains(&json!({"bin": "a.jpg", "original": "sam/Trip/a.jpg", "space": "sam", "id": "a", "job": "j1"})),
        "{back}"
    );
    t.ends();
    assert_eq!(t.bar(), ("3 pictures are back".into(), "\u{201c}b.jpg\u{201d} is now called \u{201c}b (2).jpg\u{201d}.".into()));
    assert_eq!(t.listed().len(), 5, "and the page lists them again");
}

#[test]
fn kittest_card586_no_means_nothing_happens() {
    let mut t = page(&["a", "b"], &["a", "b"]);
    t.bin_all();
    t.hit(NO);
    assert!(!t.has(YES));
    assert_eq!((t.jobs().len(), t.listed().len(), t.d.home().photos.alb.selected.len()), (0, 2, 2), "still ticked");
    t.hit(BIN);
    t.d.key(egui::Key::Escape);
    t.d.frames(4);
    assert!(!t.has(YES) && t.jobs().is_empty());
}

#[test]
fn kittest_card586_only_to_look_at_is_never_asked_for() {
    let mut t = page(&["v1", "inalbum"], &["v1", "inalbum"]);
    t.bin_all();
    t.act(photos::Act::Delete, &["v1"]);
    t.d.key(egui::Key::Delete);
    t.d.frames(4);
    assert_eq!((t.asked(), t.jobs().len(), t.has(YES), t.listed().len()), (0, 0, false, 2));
}

#[test]
fn kittest_card586_none_may_go_says_so() {
    let mut t = page(&["a", "b"], &[]);
    t.bin_all();
    assert_eq!((t.asked(), t.has(YES), t.jobs().len(), t.listed().len()), (1, false, 0, 2));
    t.d.expect_text("Nothing was moved: you can only look at these, or couldn't bring them back.");
}

#[test]
fn kittest_card586_a_lost_question_changes_nothing_and_can_be_asked_again() {
    let mut t = page(&["a"], &["a"]);
    *t.w.lose.borrow_mut() = Some(("ask_bin".into(), true));
    t.bin_all();
    assert!(!t.has(YES) && t.jobs().is_empty() && t.d.home().error.as_deref().is_some_and(|e| e.starts_with("Nothing was moved to the Bin.")));
    t.hit(BIN);
    assert!(t.has(YES));
}

/// The answer to the yes is lost: whether the job ran or not, it is never sent a second time, and the page shows what is there.
fn lost_start(ran: bool) {
    let mut t = page(&["a", "b"], &["a", "b"]);
    *t.w.lose.borrow_mut() = Some(("bin".into(), ran));
    t.bin_all();
    t.w.ended.set(true);
    t.hit(YES);
    t.d.idle("after the lost answer");
    t.d.frames(8);
    assert_eq!(t.jobs().len(), usize::from(ran));
    assert_eq!(t.s.sent(Method::Post, "api/files/batch").len(), 2, "the question and the one start");
    assert_eq!(t.listed().len(), if ran { 0 } else { 2 });
    // It ran: its bar is back, and the Undo is for that very job. It didn't: the page says it doesn't know.
    assert_eq!((t.d.home().error.is_none(), t.has("job-bar:undo")), (ran, ran), "{:?}", t.d.home().error);
    if ran {
        t.d.expect_text("2 pictures moved to Sam\u{2019}s Bin");
        t.hit("job-bar:undo");
        assert_eq!((t.jobs().len(), t.jobs()[1]["op"].clone(), t.jobs()[1]["items"][0]["id"].clone()), (2, json!("restore"), json!("a")));
    }
}

/// The same pictures went before and were brought back: a lost start that never ran is not that older job.
#[test]
fn kittest_card586_a_lost_start_is_not_taken_for_an_older_job() {
    let mut t = page(&["a", "b"], &["a", "b"]);
    t.bin_all();
    t.w.ended.set(true);
    t.hit(YES);
    t.ends();
    t.hit("job-bar:undo");
    t.ends();
    *t.w.lose.borrow_mut() = Some(("bin".into(), false));
    t.bin_all();
    t.hit(YES);
    t.d.idle("after the lost answer");
    t.d.frames(8);
    assert_eq!((t.jobs().len(), t.has("job-bar:undo")), (2, false));
    assert!(t.d.home().error.as_deref().is_some_and(|e| e.starts_with("The connection was lost")));
}

#[test]
fn kittest_card586_a_lost_start_that_ran_is_never_sent_twice() {
    lost_start(true);
}

#[test]
fn kittest_card586_a_lost_start_that_never_came_is_not_sent_again() {
    lost_start(false);
}

/// Another tab moved as many of the same pictures: its bar and its Undo aren't for the start that was lost here.
#[test]
fn kittest_card586_a_lost_start_is_not_taken_for_another_tabs() {
    let mut t = page(&["a", "b"], &["a", "b"]);
    *t.w.lose.borrow_mut() = Some(("bin".into(), false));
    t.bin_all();
    t.w.jobs.borrow_mut().push(json!({"op": "bin", "ids": ["a", "b"], "bins": ["sam"], "mark": "another tab"}));
    t.w.ended.set(true);
    t.hit(YES);
    t.d.idle("after the lost answer");
    t.d.frames(8);
    assert_eq!((t.jobs().len(), t.has("job-bar:undo")), (1, false));
    assert!(t.d.home().error.as_deref().is_some_and(|e| e.starts_with("The connection was lost")));
}

/// The server can't say at first which jobs it has: the page asks again until it does, and the bar has the Undo.
#[test]
fn kittest_card586_a_lost_start_is_asked_for_until_the_server_answers() {
    let mut t = page(&["a", "b"], &["a", "b"]);
    t.w.list_fails.set(3);
    t.loses_its_start();
    assert!(!t.has("job-bar:undo") && t.w.list_fails.get() == 2, "control: the first one failed");
    t.bar_comes(30.0);
    assert_eq!((t.bar().0.as_str(), t.has("job-bar:undo")), ("2 pictures moved to Sam\u{2019}s Bin", true));
    assert!(t.d.home().error.is_none() && t.jobs().len() == 1, "{:?}", t.d.home().error);
    let asked = t.lists();
    t.hit("job-bar:undo");
    assert_eq!((t.jobs().len(), &t.jobs()[1]["items"][0]["job"]), (2, &json!("j1")));
    t.secs(20.0);
    assert_eq!(t.lists(), asked, "answered: no longer asked");
}

/// It never says: the page stops asking after a while, and Ctrl+Z says where to look.
#[test]
fn kittest_card586_a_lost_start_isnt_asked_for_without_end() {
    let mut t = page(&["a", "b"], &["a", "b"]);
    t.w.list_fails.set(usize::MAX);
    t.loses_its_start();
    t.secs(60.0);
    let asked = t.lists();
    assert!((5..40).contains(&asked), "{asked}");
    t.secs(120.0);
    let asked = t.lists();
    t.secs(60.0);
    assert_eq!(t.lists(), asked, "it has stopped");
    t.d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    t.d.frames(4);
    t.d.expect_text("look at the pictures");
    assert_eq!(t.jobs().len(), 1);
}

/// While the page says that it has no connection it doesn't ask by itself, and that time isn't counted.
#[test]
fn kittest_card586_a_lost_start_waits_for_the_connection() {
    let mut t = page(&["a", "b"], &["a", "b"]);
    t.w.list_fails.set(1);
    t.loses_its_start();
    t.s.set_down();
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().refresh(&ctx);
    t.d.frames(4);
    assert!(t.d.home().store.reconnecting(), "control");
    let asked = t.lists();
    t.secs(400.0);
    assert_eq!((t.lists(), t.has("job-bar:undo")), (asked, false));
    t.s.set_up();
    let now = t.d.now();
    t.d.clock_to(now + 60.0);
    t.bar_comes(10.0);
    assert!(t.has("job-bar:undo") && t.lists() == asked + 1, "{} {asked}", t.lists());
}

/// Another job is on the bar when the server says that the lost one ran: it gets the bar after that one.
#[test]
fn kittest_card586_a_lost_start_waits_for_the_bar() {
    let mut t = page(&["a", "b"], &["a", "b"]);
    t.w.list_fails.set(1);
    t.loses_its_start();
    t.d.home_mut().batch.job = Some(batch::Job { op: "bin".into(), state: "running".into(), total: 1, ..Default::default() });
    t.secs(30.0);
    assert_eq!(t.bar().0, "Moving 0 of 1 to the Bin");
    t.d.home_mut().batch.job = None;
    t.bar_comes(10.0);
    assert_eq!(t.bar().0, "2 pictures moved to Sam\u{2019}s Bin");
}

/// An Undo that broke off says why, in the server's words, and can be tried again: all of it, or what is left.
fn broke_off(some: bool) {
    let mut t = page(&["a", "b", "c"], &["a", "b", "c"]);
    t.bin_all();
    t.hit(YES);
    t.ends();
    t.w.broke.set(Some((2, some)));
    t.hit("job-bar:undo");
    t.ends();
    assert_eq!(t.bar(), (if some { "1 picture is back" } else { "Nothing was put back" }.into(), UNREAD.into()));
    assert_eq!(t.d.count_text("Try again"), 1, "the button");
    t.hit("job-bar:undo");
    let jobs = t.jobs();
    assert_eq!((jobs.len(), jobs[2]["items"].as_array().unwrap().len()), (3, if some { 2 } else { 3 }));
    t.ends();
    assert_eq!((t.bar().0.as_str(), t.has("job-bar:undo")), (if some { "2 pictures are back" } else { "3 pictures are back" }, false));
}

#[test]
fn kittest_card586_an_undo_that_broke_off_says_why() {
    broke_off(false);
}

#[test]
fn kittest_card586_an_undo_that_broke_off_half_way_says_why() {
    broke_off(true);
}

/// The server couldn't save how far the Undo was: the bar gives no number, and says where to look.
fn lost_its_count(some: bool) {
    let mut t = page(&["a", "b", "c"], &["a", "b", "c"]);
    t.bin_all();
    t.hit(YES);
    t.ends();
    t.w.broke.set(Some((2, some)));
    t.w.unsure.set(true);
    t.hit("job-bar:undo");
    t.ends();
    assert_eq!(t.bar(), ("The Undo broke off".into(), "Look in the folder and the Bin to see what is back.".into()));
    assert_eq!(t.d.count_text("Try again"), 1, "the button");
    t.hit("job-bar:undo");
    assert_eq!(t.jobs()[2]["items"].as_array().unwrap().len(), if some { 2 } else { 3 });
}

#[test]
fn kittest_card586_an_undo_that_lost_its_count_says_where_to_look() {
    lost_its_count(false);
}

#[test]
fn kittest_card586_an_undo_that_lost_its_count_half_way_says_where_to_look() {
    lost_its_count(true);
}

/// Sam's Bin couldn't be looked into for one of them: the Undo has ended, and that one can still be asked for again,
/// with the keys or on the bar, until it is back.
fn undone_again(keys: bool, late: bool) {
    let mut t = page(&["a", "b", "c"], &["a", "b", "c"]);
    t.bin_all();
    t.hit(YES);
    t.ends();
    t.w.away.set(2);
    t.w.late.set(late);
    t.hit("job-bar:undo");
    t.ends();
    assert_eq!(t.bar(), ("2 pictures are back".into(), "1 couldn't be put back".into()));
    let again = |t: &mut T| {
        if keys {
            t.d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
            t.d.frames(4);
        } else {
            t.hit("job-bar:undo");
        }
    };
    again(&mut t);
    let jobs = t.jobs();
    assert_eq!(
        (jobs.len(), &jobs[jobs.len() - 1]["items"]),
        (3, &json!([{"bin": "b.jpg", "original": "sam/Trip/b.jpg", "space": "sam", "id": "b", "job": "j1"}]))
    );
    t.ends();
    assert_eq!(t.bar().0, "1 picture is back");
    assert!(!t.has("job-bar:undo"), "nothing left");
    t.d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    t.d.frames(4);
    assert_eq!(t.jobs().len(), 3, "nothing is left to undo");
}

#[test]
fn kittest_card586_what_failed_for_the_moment_can_be_undone_again() {
    undone_again(false, false);
}

/// The answer is read only after the server has put the job's details away.
#[test]
fn kittest_card586_what_failed_can_be_undone_again_from_a_summary() {
    undone_again(false, true);
}

/// (A second page in the same test would start without its fonts.)
#[test]
fn kittest_card586_what_failed_for_the_moment_can_be_undone_again_with_the_keys() {
    undone_again(true, false);
}

/// The answer comes when the person has gone to another page: no question opens there, and nothing goes.
#[test]
fn kittest_card586_no_question_on_another_page() {
    let mut t = page(&["a"], &["a"]);
    let want = Wanted { pictures: vec![vec!["a".into()]], ..Default::default() };
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().ask_bin(&ctx, want.clone());
    t.d.home_mut().photos.on = false;
    t.d.home_mut().ask_bin_reply(&ctx, Ok(json!({"may": {"a": "sam"}})));
    assert!(matches!(t.d.home().bin_asking, Asking::No));
    t.d.home_mut().photos.on = true;
    t.d.home_mut().ask_bin(&ctx, want);
    t.d.home_mut().ask_bin_reply(&ctx, Ok(json!({"may": {"a": "sam"}})));
    assert!(matches!(t.d.home().bin_asking, Asking::Person(..)), "control: on the same page it does");
    assert!(t.jobs().is_empty());
}

/// In the viewer: the picture stays until the yes; the bin is there only for what I may change.
#[test]
fn kittest_card586_the_viewer_waits_for_the_yes() {
    let mut t = page(&["a", "b", "v1"], &["a", "b"]);
    t.act(photos::Act::Open, &["a"]);
    if t.d.home().photos.viewer.is_none() {
        t.d.home_mut().photos.viewer = Some(viewer::Viewer::new(0, 3));
        t.d.frames(4);
    }
    t.act(photos::Act::Delete, &["a"]);
    assert!(t.has(YES), "asked over the open picture");
    t.d.key(egui::Key::ArrowRight);
    t.d.frames(3);
    let open = |t: &T| t.d.home().photos.viewer.as_ref().and_then(|v| t.d.home().photos.pics.get(v.index())).map(|p| p.id.clone());
    assert_eq!(open(&t).as_deref(), Some("a"), "the keys are for the question");
    t.hit(YES);
    assert_eq!((open(&t).as_deref(), t.jobs()[0]["ids"].clone()), (Some("b"), json!(["a"])));
    assert!(t.has("viewer:bin"), "b may go");
    t.d.home_mut().photos.viewer = Some(viewer::Viewer::new(1, 2));
    t.d.frames(4);
    assert_eq!(open(&t).as_deref(), Some("v1"));
    assert!(!t.has("viewer:bin"), "only to look at");
}
