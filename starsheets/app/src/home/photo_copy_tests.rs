//! Card 586: "Copy to my files" on the whole home screen, with real clicks, against a small pretend server that
//! answers with what the real one says: `ANSWERS`, which the server's own tests check.

use std::cell::RefCell;
use std::rc::Rc;

use super::super::driver::{Driver, FakeServer, Reply, Req};
use super::*;
use serde_json::json;

const WITH_ME: &str = "photos:tree:row:h:shared";
const DRIVES: &str = "photos:tree:row:h:drives";
const SWITCH: &str = "photos:head:switch";
const COPY: &str = "photos:head:sel:copy-to-mine";

/// The real server's words for each state and request (checked by its `the_pages_pretend_server_says_what_this_one_says`).
const ANSWERS: &str = include_str!("../../../crates/server/src/testdata/copy-answers.json");

fn answers(part: &str, name: &str) -> Json {
    let v = serde_json::from_str::<Json>(ANSWERS).unwrap()[part][name].clone();
    assert!(!v.is_null(), "copy-answers.json has no {part} {name}");
    v
}

/// The real server's reply, with these values in it.
fn said(name: &str, values: &[(&str, Json)]) -> Reply {
    let mut v = answers("replies", name);
    for (k, x) in values {
        assert!(!v[1][*k].is_null(), "{name} has no {k}");
        v[1][*k] = x.clone();
    }
    Reply::Json(v[0].as_u64().unwrap() as u16, v[1].clone())
}

/// One copy on the pretend server.
#[derive(Clone, Debug, Default)]
struct Job {
    id: String,
    folder: String,
    total: usize,
    done: usize,
    there: usize,
    refused: Vec<(String, String)>,
    locked: usize,
    state: &'static str,
    /// Answered or cancelled.
    seen: bool,
    /// The second round, from "Copy anyway".
    again: bool,
    /// Its thread is gone; its record is still open.
    dead: bool,
}

impl Job {
    fn status(&self) -> Json {
        let mut v = answers(
            "status",
            match self.state {
                _ if self.dead => "stopped",
                "running" => "running",
                "cancelled" => "cancelled",
                _ if self.there > 0 && !self.seen => "asked",
                _ if self.there > 0 => "answered",
                _ if self.refused.is_empty() => "ended",
                _ if self.seen => "refused_seen",
                _ => "refused",
            },
        );
        let mut set = |k: &str, x: Json| {
            assert!(!v[k].is_null(), "the server's status has no {k}");
            v[k] = x;
        };
        set("job", json!(self.id));
        set("folder", json!(self.folder));
        set("total", json!(self.total));
        set("done", json!(self.done));
        set("copied", json!(self.done.saturating_sub(self.refused.len() + self.locked + self.there)));
        set("locked_left", json!(self.locked));
        set("failed", self.refused.iter().map(|(id, why)| json!({"id": id, "why": why})).collect());
        // As many as there are here, where the server names or counts them.
        if v["there_n"] != 0 {
            v["there_n"] = json!(self.there);
        }
        if let Some(row) = v["there"].get(0).cloned() {
            let named = |n: usize| {
                let mut r = row.clone();
                (r["id"], r["name"], r["there_name"]) = (json!(format!("t{n}")), json!(format!("t{n}.jpg")), json!(format!("old{n}.jpg")));
                r
            };
            v["there"] = (0..self.there).map(named).collect();
        }
        v
    }
}

/// How the next copies end: (already there, refused, locked).
#[derive(Default)]
struct World {
    jobs: Vec<Job>,
    there: usize,
    refused: Vec<(String, String)>,
    locked: usize,
    /// Every copy ends at once.
    quick: bool,
}

impl World {
    fn start(&mut self, folder: &str, total: usize, again: bool) -> Reply {
        let id = format!("job{}", self.jobs.len() + 1);
        let mut j = Job { id: id.clone(), folder: folder.into(), total, state: "running", again, ..Default::default() };
        if !again {
            (j.there, j.refused, j.locked) = (self.there, self.refused.clone(), self.locked);
        }
        self.jobs.push(j);
        if self.quick {
            self.finish(&id);
        }
        said(if again { "again" } else { "started" }, &[("job", json!(id)), ("total", json!(total))])
    }

    fn at(&mut self, id: &str) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    fn finish(&mut self, id: &str) {
        let j = self.at(id).unwrap();
        (j.done, j.state) = (j.total, "done");
    }

    fn answer(&mut self, r: &Req) -> Reply {
        let body: Json = r.body.as_deref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
        let parts: Vec<&str> = r.path().split('/').skip(3).collect();
        match (parts.as_slice(), r.method) {
            ([], Method::Get) => Reply::Json(200, self.jobs.iter().map(Job::status).collect()),
            ([], _) => self.start(body["folder"].as_str().unwrap(), body["ids"].as_array().unwrap().len(), false),
            ([id], _) => self.at(id).map_or_else(|| said("unknown", &[]), |j| Reply::Json(200, j.status())),
            ([id, "cancel"], _) => match self.at(id) {
                Some(j) if j.state == "running" => {
                    (j.state, j.seen, j.dead) = ("cancelled", true, false);
                    said("cancel", &[])
                }
                _ => said("cancel_late", &[]),
            },
            ([id, "there"], _) => {
                let again = body["again"] == true;
                let Some(j) = self.at(id) else { return said("unknown", &[]) };
                if j.state == "running" {
                    return said("answer_running", &[]);
                }
                if j.seen || again && j.there == 0 {
                    return said("answer_twice", &[]);
                }
                j.seen = true;
                let (folder, n) = (j.folder.clone(), j.there);
                if again { self.start(&folder, n, true) } else { said("skipped", &[("skipped", json!(n))]) }
            }
            _ => Reply::Json(404, json!({"error": "no such address"})),
        }
    }
}

struct T {
    s: Rc<FakeServer>,
    w: Rc<RefCell<World>>,
    d: Driver,
}

fn pic(id: &str) -> Json {
    let (folder, album) = if id.starts_with("inalbum") { ("", json!("sam/a1")) } else { ("sam/Trip", Json::Null) };
    let stack = if id == "raw" { json!([{"id": "raw2", "name": "raw.nef", "size": 9}]) } else { json!([]) };
    json!({"id": id, "name": format!("{id}.jpg"), "folder": folder, "size": 900, "modified": 1_700_000_000, "state": "ready", "media": "image/jpeg",
        "v": "0011223344556677", "width": 60, "height": 40, "starred": false, "role": "view", "owner": "sam", "owner_name": "Sam", "album": album, "stack": stack})
}

/// Drive's list, with a folder `keep` in My files.
fn drive_list(keep: &str) -> Json {
    json!({"files": [], "folders": ["bob", format!("bob/{keep}"), "bob/Open", "sam/Trip"], "admin": false, "space": "bob",
        "folder_info": {"bob/Open": {"shared": true, "sharing": {"people": ["sam"]}}},
        "shared": {"roles": {"sam/Trip": "viewer"}, "folders": ["sam/Trip"], "files": []}, "people": [], "moving": {}, "extra_folders": []})
}

/// Bob's page, with `ids` shared with him, all in one grid on "Shared with me".
fn page(ids: &[&str], w: World) -> T {
    let (s, w) = (FakeServer::new(), Rc::new(RefCell::new(w)));
    s.on(Method::Get, "api/files", drive_list("Keep"));
    s.on(Method::Get, "api/drives", json!({"drives": [], "notices": []}));
    let list: Vec<Json> = ids.iter().map(|i| pic(i)).collect();
    s.on_fn(Method::Get, "api/photos", move |r| {
        let photos = if r.query("shared").is_some() || r.query("folder").as_deref() == Some("sam%2FTrip") { list.clone() } else { Vec::new() };
        Reply::Json(
            200,
            json!({"enabled": true, "role": "view", "photos": photos, "waiting": 0, "reading": false, "incomplete": false, "folders": {"bob": 0},
                "favourites": 0, "total": 0, "gen": "1.1.1", "shared_folders": {"sam/Trip": 2}, "drive_folders": {}}),
        )
    });
    s.on(Method::Get, "api/photos/shared", json!({"folders": [], "albums": [], "photos": [], "next": null}));
    s.on_fn(Method::Get, "api/photos/thumb/*", |_| Reply::Hold);
    for (m, p) in
        [(Method::Get, "api/files/batch"), (Method::Post, "api/files/batch"), (Method::Get, "api/files/batch/*"), (Method::Post, "api/files/batch/*")]
    {
        let w = w.clone();
        s.on_fn(m, p, move |r| w.borrow_mut().answer(r));
    }
    let mut d = Driver::photos(&s);
    d.home_mut().photo_nav.tree_open = true;
    d.frames(6);
    let mut t = T { s, w, d };
    t.hit(WITH_ME);
    t.hit(SWITCH);
    assert_eq!(t.d.home().photos.pics.len(), ids.len(), "control: they are listed");
    t
}

impl T {
    fn has(&self, target: &str) -> bool {
        crate::house::targets(&self.d.h.ctx).get(target).is_some()
    }

    fn hit(&mut self, target: &str) {
        let c = crate::house::targets(&self.d.h.ctx).get(target).unwrap_or_else(|| panic!("no {target}: {}", self.state())).clone();
        self.d.click_at(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32));
        self.d.frames(3);
    }

    /// A house button by its words (the last one drawn: a window's, not the page's behind it).
    fn press(&mut self, words: &str) {
        self.d.click_last(words);
        self.d.frames(3);
    }

    fn pick_all(&mut self) {
        let ctx = self.d.h.ctx.clone();
        let Home { photos, store, .. } = self.d.home_mut();
        photos.act(&ctx, store, photos::Act::SelectAll, Vec::new(), None);
        self.d.frames(3);
    }

    /// Selects all and copies them to the folder the window opens in.
    fn copy(&mut self) {
        self.pick_all();
        self.hit(COPY);
        self.press("Copy here");
    }

    fn state(&self) -> Json {
        self.d.home().copies_state()
    }

    /// The ended bar's title and detail.
    fn ended(&self) -> (String, String) {
        let b = self.state()["ended"][0].clone();
        (b["title"].as_str().unwrap_or("").into(), b["detail"].as_str().unwrap_or("").into())
    }

    /// The bodies sent to `path`.
    fn sent(&self, path: &str) -> Vec<Json> {
        self.s.sent(Method::Post, path).iter().map(|r| r.body.as_deref().map_or(Json::Null, |b| serde_json::from_slice(b).unwrap())).collect()
    }

    fn finish(&mut self, id: &str) {
        self.w.borrow_mut().finish(id);
        self.d.frames(8);
    }
}

#[test]
fn kittest_card586_copies_go_where_i_say_and_the_bar_tells_the_end() {
    let mut t = page(&["a", "b", "raw", "inalbum"], World::default());
    t.pick_all();
    t.d.expect_text("4 selected \u{b7} 1 only to look at");
    t.hit(COPY);
    t.d.expect_text("Copy 3 pictures (4 files)");
    t.d.expect_text("Now in: Shared with me");
    assert!(t.sent("api/files/batch").is_empty(), "nothing before Copy here");
    t.press("Keep");
    t.press("Copy here");
    assert_eq!(t.sent("api/files/batch"), [json!({"op": "copy", "folder": "bob/Keep", "ids": ["a", "b", "raw", "raw2"]})]);
    assert!(t.d.home().photos.alb.selected.is_empty(), "the ticks are gone");
    assert_eq!(t.state()["running"][0]["title"], "Copying 0 of 4 to Keep");
    let asked = |t: &T, counts: bool| t.s.sent(Method::Get, "api/photos").iter().filter(|r| r.query("counts").is_some() == counts).count();
    let (listed, counted) = (asked(&t, false), asked(&t, true));
    t.finish("job1");
    assert!(asked(&t, true) > counted, "the numbers in the side menu are read again");
    assert_eq!(asked(&t, false), listed, "Shared with me isn't read again: it keeps its place");
    assert_eq!(t.ended(), ("4 pictures copied to Keep".into(), "1 left out: from a shared album, only to look at.".into()));
    t.d.frames(80);
    assert_eq!(t.ended().0, "4 pictures copied to Keep", "what was left out is said until it is closed");
    t.hit("copied-bar:close");
    assert_eq!(t.state()["ended"], json!([]));
    // The next one opens in the same folder; a clean end goes away by itself.
    t.d.home_mut().photos.shared.look_only.clear();
    t.pick_all();
    t.hit(COPY);
    assert_eq!(t.state()["window"]["in"], "bob/Keep");
    t.press("Copy here");
    t.finish("job2");
    assert_eq!(t.ended().1, "");
    t.d.frames(60);
    assert_eq!(t.state()["ended"], json!([]), "after its 8 seconds");
}

#[test]
fn kittest_card586_only_to_look_at_is_never_copied() {
    let mut t = page(&["inalbum", "inalbum2"], World::default());
    t.pick_all();
    t.d.expect_text("2 selected \u{b7} only to look at");
    t.hit(COPY);
    assert!(t.state()["window"].is_null(), "the button is off");
    assert!(!t.d.home().photos.offers(photos::Act::CopyToMine), "no row in the menu");
}

/// Offered for pictures of others, wherever they are open; never for my own.
#[test]
fn kittest_card586_offered_inside_a_shared_folder_and_not_in_mine() {
    let mut t = page(&["a", "b"], World::default());
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().photo_open_tree_folder(&ctx, "sam/Trip");
    t.d.frames(6);
    t.pick_all();
    assert_eq!(t.d.home().photos.alb.selected.len(), 2, "control: {:?} {}", t.d.home().photo_folder(), t.d.home().head_shown);
    assert_eq!(t.d.home().head_shown["selection"]["actions"][0], json!({"name": "copy-to-mine", "enabled": true}));
    t.hit(COPY);
    t.d.expect_text("Copy 2 pictures");
    t.d.key(egui::Key::Escape);
    t.d.frames(3);
    assert!(t.state()["window"].is_null() && t.sent("api/files/batch").is_empty(), "Esc closes the window and copies nothing");
    t.d.home_mut().photo_open_tree_folder(&ctx, "bob/Keep");
    t.d.frames(6);
    assert!(!t.d.home().photos.may(photos::Act::CopyToMine));
    t.hit(DRIVES);
    assert!(t.d.home().photos.may(photos::Act::CopyToMine));
}

#[test]
fn kittest_card586_the_window_says_when_others_can_open_the_folder() {
    let mut t = page(&["a"], World::default());
    t.pick_all();
    t.hit(COPY);
    t.d.expect_text("Copy \u{201c}a.jpg\u{201d}");
    assert!(t.state()["window"]["note"].is_null(), "My files is mine alone");
    t.press("Open");
    assert_eq!(t.state()["window"]["in"], "bob/Open");
    assert_eq!(t.state()["window"]["note"], "Others can open this folder, so they will see the copies.");
    t.hit("photos:copy:back");
    t.press("Keep");
    assert!(t.state()["window"]["note"].is_null(), "another folder picked: the words go");
}

/// Pictures that are there already: the bar asks and waits; closing the question answers nothing.
#[test]
fn kittest_card586_already_there_is_asked_and_then_told_as_one() {
    let mut t = page(&["a", "b", "c"], World { there: 2, quick: true, ..Default::default() });
    t.copy();
    t.d.frames(8);
    assert_eq!(t.ended(), ("1 picture copied to My files".into(), "2 are already there. Skip them or copy them anyway?".into()));
    assert_eq!(t.state()["asking"], false, "no window opens by itself");
    t.d.frames(80);
    t.hit("copied-bar:choose");
    t.d.expect_text("2 of these are already in My files");
    t.d.key(egui::Key::Enter);
    t.d.frames(3);
    assert_eq!(t.state()["asking"], true, "Enter alone chooses nothing");
    t.d.key(egui::Key::Escape);
    t.d.frames(3);
    assert_eq!((t.state()["asking"].clone(), t.sent("api/files/batch/job1/there").len()), (json!(false), 0));
    t.w.borrow_mut().quick = false;
    t.hit("copied-bar:choose");
    t.hit("copy-there:again");
    assert_eq!(t.sent("api/files/batch/job1/there"), [json!({"again": true})]);
    assert_eq!(t.state()["running"][0]["title"], "Copying 0 of 2 to My files");
    t.finish("job2");
    assert_eq!(t.ended(), ("3 pictures copied to My files".into(), String::new()), "both copies are one");
}

#[test]
fn kittest_card586_skip_says_what_was_skipped() {
    let mut t = page(
        &["a", "b", "c"],
        World {
            there: 2,
            quick: true,
            refused: vec![("c".into(), "You can't copy this one: you can only look at it, or it is no longer shared with you.".into())],
            ..Default::default()
        },
    );
    t.copy();
    t.d.frames(8);
    t.hit("copied-bar:choose");
    t.hit("copy-there:skip");
    assert_eq!(t.sent("api/files/batch/job1/there"), [json!({"again": false})]);
    assert_eq!(t.ended(), ("Nothing was copied".into(), "2 were already there and were skipped. 1 couldn't be copied.".into()));
    assert_eq!(t.state()["ended"][0]["refused"], json!(["c.jpg: You can't copy it"]));
}

#[test]
fn kittest_card586_locked_pictures_are_counted() {
    let mut t = page(&["a", "b", "c"], World { locked: 1, quick: true, ..Default::default() });
    t.copy();
    t.d.frames(8);
    assert_eq!(t.ended(), ("2 pictures copied to My files".into(), "1 left out: in your Locked folder.".into()));
}

/// After a reload the running copy and the unanswered question are back; a big Bin doesn't take their place.
#[test]
fn kittest_card586_a_reload_brings_back_what_is_open() {
    let job = |id: &str, state, there| Job { id: id.into(), folder: "bob/Keep".into(), total: 3, done: 1, there, state, ..Default::default() };
    let seen = Job { seen: true, ..job("job3", "done", 1) };
    let t = page(&["a"], World { jobs: vec![job("job1", "running", 0), job("job2", "done", 1), seen], ..Default::default() });
    let v = t.state();
    assert_eq!((v["running"].as_array().unwrap().len(), v["ended"].as_array().unwrap().len()), (1, 1), "{v}");
    assert_eq!((&v["running"][0]["title"], &v["ended"][0]["action"]), (&json!("Copying 1 of 3 to Keep"), &json!("Choose")));
    assert!(t.d.home().batch.job.is_none(), "it is no Bin job");
    assert!(t.has("copy-bar") && t.has("copied-bar"), "both bars are drawn");
}

/// Ctrl+Z after a copy never undoes the thing before it.
#[test]
fn kittest_card586_undo_after_a_copy_says_what_to_do() {
    let mut t = page(&["a"], World { quick: true, ..Default::default() });
    let g = t.d.home_mut().undo.start("Favourite".into(), 1, false);
    t.d.home_mut().undo.answered(g, Some(undo::Step::Star { id: "a".into(), on: true }), 0.0);
    t.copy();
    t.d.frames(8);
    let before = t.s.writes().len();
    // The bar's own button undoes nothing either.
    t.hit("copied-bar:open");
    t.d.frames(4);
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().undo(&ctx);
    t.d.frames(3);
    assert!(t.d.home().note_text().is_some_and(|w| w.contains(NO_UNDO)), "{:?}", t.d.home().note_text());
    assert_eq!(t.s.writes().len(), before, "nothing was sent");
}

/// Cancel before the server has named the copy is sent as soon as it has.
#[test]
fn kittest_card586_cancel_before_the_answer_is_kept() {
    let mut t = page(&["a", "b"], World::default());
    t.s.on_fn(Method::Post, "api/files/batch", |_| Reply::Hold);
    t.copy();
    t.hit("copy-bar:cancel");
    assert!(t.sent("api/files/batch/job1/cancel").is_empty());
    let w = t.w.clone();
    t.s.answer_held("api/files/batch", |r| w.borrow_mut().answer(r));
    t.d.frames(12);
    assert_eq!(t.sent("api/files/batch/job1/cancel").len(), 1);
    assert_eq!(t.ended(), ("Cancelled".into(), "Nothing was copied.".into()));
}

/// The start's answer is lost, and the server had begun: the bar comes back, once.
#[test]
fn kittest_card586_a_lost_answer_brings_the_bar_back() {
    let mut t = page(&["a", "b", "inalbum"], World::default());
    let w = t.w.clone();
    t.s.on_fn(Method::Post, "api/files/batch", move |r| {
        w.borrow_mut().answer(r);
        Reply::Json(502, json!({"error": "the server can't be reached"}))
    });
    t.copy();
    assert!(t.d.home().error.as_deref().is_some_and(|e| e.contains("isn't known whether copying began")), "{:?}", t.d.home().error);
    t.d.frames(12);
    assert_eq!(t.state()["running"].as_array().unwrap().len(), 1);
    t.finish("job1");
    let left = "Pictures from a shared album, only to look at, may have been left out.";
    assert_eq!(t.ended(), ("2 pictures copied to My files".into(), left.into()));
}

/// × on a copy the server lost the thread of: it is cancelled, so that nothing more is copied after a restart.
#[test]
fn kittest_card586_closing_a_stopped_copy_cancels_it() {
    let stopped = || Job { id: "job1".into(), folder: "bob/Keep".into(), total: 3, done: 1, state: "running", dead: true, ..Default::default() };
    let mut t = page(&["a"], World { jobs: vec![stopped()], ..Default::default() });
    let (title, detail) = t.ended();
    assert_eq!(title, "1 picture copied to Keep");
    assert!(detail.ends_with("The rest is copied the next time Starbase starts, unless you close this."), "{detail}");
    t.hit("copied-bar:close");
    assert_eq!((t.sent("api/files/batch/job1/cancel").len(), t.sent("api/files/batch/job1/there").len()), (1, 0));
    assert_eq!((t.w.borrow().jobs[0].state, t.state()["ended"].clone()), ("cancelled", json!([])));
    // The word is lost before the server had it: the bar comes back, for it would still go on.
    t.w.borrow_mut().jobs = vec![stopped()];
    t.d.home_mut().batch.checked = false;
    t.d.frames(4);
    t.s.on_fn(Method::Post, "api/files/batch/*", |_| Reply::Json(502, json!({"error": "no word"})));
    t.hit("copied-bar:close");
    assert_eq!(t.state()["ended"], json!([]));
    t.d.frames(12);
    assert_eq!((t.ended().1, t.d.home().error.as_deref()), (detail, Some("no word")));
    // The server started again and finished it: the bar says how it ended.
    t.w.borrow_mut().jobs[0].dead = false;
    t.w.borrow_mut().finish("job1");
    let w = t.w.clone();
    t.s.on_fn(Method::Post, "api/files/batch/*", move |r| w.borrow_mut().answer(r));
    t.hit("copied-bar:close");
    t.d.frames(8);
    assert_eq!(t.ended(), ("3 pictures copied to Keep".into(), String::new()));
}

/// A page with two of its three pictures there already, and the question open.
fn asked() -> T {
    asked_of(2)
}

fn asked_of(there: usize) -> T {
    let mut t = page(&["a", "b", "c"], World { there, quick: true, ..Default::default() });
    t.copy();
    t.d.frames(8);
    t.w.borrow_mut().quick = false;
    t.hit("copied-bar:choose");
    t
}

/// Skip after "Copy anyway" in another tab: these were copied, not skipped.
#[test]
fn kittest_card586_skip_too_late_never_says_skipped() {
    let mut t = asked();
    // Another tab answers while the question is open here.
    let there = |again: bool| Req {
        method: Method::Post,
        url: "api/files/batch/job1/there".into(),
        if_match: None,
        body: Some(json!({ "again": again }).to_string().into_bytes()),
        failed: false,
    };
    t.w.borrow_mut().answer(&there(true));
    t.hit("copy-there:skip");
    assert_eq!(t.d.home().error.as_deref(), Some("That was answered already."));
    assert_eq!(t.state()["ended"], json!([]), "nothing is said to be skipped");
}

/// Answered in another tab while the question is open here: it closes, and the bar asks no more.
#[test]
fn kittest_card586_answered_in_another_tab_asks_no_more() {
    let mut t = asked();
    t.w.borrow_mut().jobs[0].seen = true;
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().refresh(&ctx);
    t.d.frames(8);
    assert_eq!(t.state()["asking"], false);
    assert_eq!(t.ended(), ("1 picture copied to My files".into(), String::new()));
}

/// From now on the server hears what is sent about a copy, and its answer is lost.
fn lose_answers(t: &T) {
    let w = t.w.clone();
    t.s.on_fn(Method::Post, "api/files/batch/*", move |r| {
        w.borrow_mut().answer(r);
        Reply::Json(502, json!({"error": "no word"}))
    });
}

#[test]
fn kittest_card586_a_lost_copy_anyway_is_never_told_as_skipped() {
    let mut t = asked();
    lose_answers(&t);
    t.hit("copy-there:again");
    t.d.frames(12);
    assert_eq!(t.state()["running"][0]["title"], "Copying 0 of 2 to My files", "the server had heard it");
    assert_eq!(t.ended(), ("1 picture copied to My files".into(), String::new()));
    assert!(t.d.home().undo.waiting.is_empty());
}

/// "Copy anyway" was heard, its answer is lost, and that copy ends before the page asks again: no bar can tell of it,
/// so the words must not read as a refusal (a second try would copy everything twice). `bars`: left of the first round.
fn lost_and_ended(there: usize, bars: usize) {
    const LOOK: &str = "The connection was lost, so it isn't known whether copying began. Look in My files.";
    let mut t = asked_of(there);
    t.w.borrow_mut().quick = true;
    lose_answers(&t);
    t.hit("copy-there:again");
    t.d.frames(12);
    assert_eq!(t.w.borrow().jobs[1].state, "done", "control: the server copied them");
    assert_eq!(t.state()["ended"].as_array().unwrap().len(), bars, "control: {}", t.state());
    assert_eq!(t.d.home().error.as_deref(), Some(LOOK));
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().undo(&ctx);
    t.d.frames(3);
    assert!(t.d.home().note_text().is_some_and(|w| w.contains(LOOK)), "Ctrl+Z: {:?}", t.d.home().note_text());
}

#[test]
fn kittest_card586_a_lost_copy_anyway_that_ended_says_where_to_look() {
    lost_and_ended(3, 0);
}

#[test]
fn kittest_card586_a_lost_copy_anyway_that_ended_after_one_copied() {
    lost_and_ended(2, 1);
}

#[test]
fn kittest_card586_a_refused_copy_anyway_keeps_the_servers_words() {
    let mut t = asked();
    t.s.on_fn(Method::Post, "api/files/batch/*", |_| Reply::Json(507, json!({"error": "There is no room."})));
    t.hit("copy-there:again");
    assert_eq!(t.d.home().error.as_deref(), Some("There is no room."));
}

/// A lost Skip that was heard: the bar asks no more, and says only what it knows.
#[test]
fn kittest_card586_a_lost_skip_asks_no_more() {
    let mut t = asked();
    lose_answers(&t);
    t.hit("copy-there:skip");
    assert_eq!(t.state()["ended"][0]["action"], "Choose", "not known yet: it still asks");
    t.d.frames(12);
    assert_eq!(t.ended(), ("1 picture copied to My files".into(), String::new()));
    assert_eq!(t.d.home().error.as_deref(), Some("no word"), "nothing about copying");
}

/// How many were skipped is the server's word.
#[test]
fn kittest_card586_the_number_skipped_is_the_servers() {
    let mut t = asked();
    t.s.on(Method::Post, "api/files/batch/*", json!({"ok": true, "skipped": 1}));
    t.hit("copy-there:skip");
    assert_eq!(t.ended().1, "1 was already there and was skipped.");
}

/// The bar closed while "Copy anyway" is on its way: what is copied then has its bar all the same.
#[test]
fn kittest_card586_closed_before_copy_anyway_is_answered() {
    let mut t = asked();
    t.s.on_fn(Method::Post, "api/files/batch/*", |_| Reply::Hold);
    t.hit("copy-there:again");
    t.hit("copied-bar:close");
    assert_eq!(t.state()["ended"], json!([]));
    let w = t.w.clone();
    t.s.answer_held("api/files/batch/job1/there", |r| w.borrow_mut().answer(r));
    t.d.frames(3);
    assert_eq!(t.state()["running"][0]["title"], "Copying 0 of 2 to My files");
    assert!(t.has("copy-bar:cancel"));
    assert_eq!(t.sent("api/files/batch/job1/there"), [json!({"again": true})], "closing said nothing against it");
}

/// Until the server takes the copy, the ticks and the Undo of what was done before are kept.
#[test]
fn kittest_card586_a_refused_start_keeps_ticks_and_undo() {
    let mut t = page(&["a", "b"], World::default());
    let g = t.d.home_mut().undo.start("Favourite".into(), 1, false);
    t.d.home_mut().undo.answered(g, Some(undo::Step::Star { id: "a".into(), on: true }), 0.0);
    t.s.on_fn(Method::Post, "api/files/batch", |_| Reply::Hold);
    t.copy();
    assert_eq!(t.d.home().photos.alb.selected.len(), 2, "not answered yet");
    t.s.answer_held("api/files/batch", |_| Reply::Json(409, json!({"error": "The folder for the copies is gone."})));
    t.d.frames(3);
    assert_eq!(t.d.home().error.as_deref(), Some("The folder for the copies is gone."));
    assert_eq!((t.d.home().photos.alb.selected.len(), t.state()["running"].clone()), (2, json!([])));
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().undo(&ctx);
    t.d.frames(3);
    assert_eq!(t.sent("api/files/a/star"), [json!({"on": false})], "Ctrl+Z is for the star");
    // Accepted: the ticks go, but not ones made meanwhile.
    t.copy();
    t.d.home_mut().photos.alb.selected.remove("b");
    let w = t.w.clone();
    t.s.answer_held("api/files/batch", |r| w.borrow_mut().answer(r));
    t.d.frames(3);
    assert_eq!(t.d.home().photos.alb.selected.len(), 1);
}

/// The folder gets another name while the bar is up: the bar and Open folder follow it.
#[test]
fn kittest_card586_the_bar_follows_a_renamed_folder() {
    let mut t = page(&["a"], World::default());
    t.pick_all();
    t.hit(COPY);
    t.press("Keep");
    t.press("Copy here");
    assert_eq!(t.state()["running"][0]["title"], "Copying 0 of 1 to Keep");
    let named = |t: &T, name: &str| t.w.borrow_mut().jobs[0].folder = format!("bob/{name}");
    named(&t, "Kept");
    t.d.frames(8);
    assert_eq!(t.state()["running"][0]["title"], "Copying 0 of 1 to Kept");
    t.finish("job1");
    named(&t, "Later");
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().refresh(&ctx);
    t.d.frames(4);
    assert_eq!(t.ended().0, "1 picture copied to Later", "Drive's new list: the ended bar asks too");
    named(&t, "Last");
    t.s.on(Method::Get, "api/files", drive_list("Last"));
    t.hit("copied-bar:open");
    assert_eq!(t.d.home().photo_folder().as_deref(), Some("bob/Last"));
}

#[test]
fn why_it_stopped_is_read_from_the_servers_words() {
    let of = |v: Json| stop_of(&v);
    assert_eq!(of(json!({"needed": 5, "free": 2, "message": "x"})), CopyStop::NoRoom(5, 2));
    assert_eq!(of(json!({"message": "The disk is full, so the rest wasn't copied."})), CopyStop::DiskFull);
    assert_eq!(of(json!({"message": "The folder for the copies is gone. 2 copies were already in it."})), CopyStop::FolderGone);
    assert_eq!(
        of(json!({"message": "Starbase couldn't read who shares what a moment ago, so the rest wasn't copied. Try again."})),
        CopyStop::Unsure
    );
    assert_eq!(of(json!({"can_cancel": true, "message": "It stopped, and Starbase couldn't save that."})), CopyStop::Stalled);
    assert_eq!(of(json!({"message": "Something else."})), CopyStop::Other("Something else.".into()));
}

/// Copies begun, cancelled, answered and closed in any order, while answers come late, in another order, or are
/// lost: every copy the server knows is on one bar at most, nothing hangs, and none is started twice.
#[test]
fn kittest_card586_any_order_ends_with_one_bar_for_each_copy() {
    // A thread for each: the harness draws a second home screen of the same thread before its fonts are in.
    for round in 0..24 {
        std::thread::spawn(move || any_order(round)).join().unwrap_or_else(|_| panic!("round {round}"));
    }
}

fn any_order(round: u64) {
    let mut seed = 586 + round;
    let mut rnd = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let mut t = page(&["a", "b", "c"], World::default());
    for p in ["api/files/batch", "api/files/batch/*"] {
        for m in [Method::Get, Method::Post] {
            t.s.on_fn(m, p, |_| Reply::Hold);
        }
    }
    let mut log = Vec::new();
    let mut started = 0;
    for _ in 0..40 {
        let step = rnd(9);
        log.push(step);
        match step {
            0 if started < 5 && !t.d.home().copies.window_open() => {
                // A bar that went away under a click let it through to a picture, which opened.
                t.d.home_mut().photos.viewer = None;
                t.d.frames(2);
                t.w.borrow_mut().there = rnd(3) as usize;
                started += 1;
                t.copy();
            }
            1 | 2 => {
                let running: Vec<String> = t.w.borrow().jobs.iter().filter(|j| j.state == "running").map(|j| j.id.clone()).collect();
                if !running.is_empty() {
                    t.w.borrow_mut().finish(&running[rnd(running.len() as u64) as usize]);
                }
            }
            3 => {
                if let Some(c) = ["copy-bar:cancel", "copy-bar:cancel0", "copy-bar:cancel1"].iter().find(|c| t.has(c)) {
                    t.hit(c);
                }
            }
            4 if t.has("copied-bar:choose") && !t.d.home().copies.window_open() => {
                t.hit("copied-bar:choose");
                if t.has("copy-there:again") && t.d.home().copies.window_open() {
                    t.hit(["copy-there:again", "copy-there:skip"][rnd(2) as usize]);
                }
            }
            5 if t.has("copied-bar:close") => t.hit("copied-bar:close"),
            // One answer of those that wait, or every other one; now and then the word is lost on its way back.
            _ => {
                let (pick, lose, n) = (rnd(3), rnd(8) == 0, std::cell::Cell::new(0));
                let w = t.w.clone();
                t.s.answer_held("api/files/batch", |r| {
                    n.set(n.get() + 1);
                    if n.get() % 3 != pick {
                        return Reply::Hold;
                    }
                    let a = w.borrow_mut().answer(r);
                    if lose { Reply::Json(502, json!({"error": "no word"})) } else { a }
                });
                t.d.frames(1 + rnd(6) as usize);
            }
        }
    }
    // Everything is answered from now on, and the server ends its work.
    for p in ["api/files/batch", "api/files/batch/*"] {
        for m in [Method::Get, Method::Post] {
            let w = t.w.clone();
            t.s.on_fn(m, p, move |r| w.borrow_mut().answer(r));
        }
    }
    let w = t.w.clone();
    for _ in 0..3 {
        t.s.answer_held("api/files/batch", |r| w.borrow_mut().answer(r));
        t.d.frames(30);
        let running: Vec<String> = w.borrow().jobs.iter().filter(|j| j.state == "running").map(|j| j.id.clone()).collect();
        running.iter().for_each(|id| w.borrow_mut().finish(id));
    }
    t.d.frames(30);
    let why = format!("round {round}, steps {log:?}: {} server {:?}", t.state(), w.borrow().jobs);
    let mut ids: Vec<&str> = t.d.home().copies.jobs.iter().map(|j| j.id.as_str()).collect();
    assert!(t.d.home().copies.jobs.iter().all(|j| !j.running()), "a bar hangs: {why}");
    ids.sort_unstable();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "two bars for one copy: {why}");
    // Who is asked nothing any more has answered or closed it; what is open is on a bar.
    for j in w.borrow().jobs.iter().filter(|j| j.state == "done" && !j.seen && j.there > 0) {
        assert!(ids.contains(&j.id.as_str()), "the question of {} is lost: {why}", j.id);
    }
    assert!(t.d.home().copies.jobs.iter().all(|j| !j.hidden), "a closed bar is kept: {why}");
    assert!(t.d.home().undo.waiting.is_empty(), "Undo waits for a copy: {why}");
    let first = w.borrow().jobs.iter().filter(|j| !j.again).count();
    assert!(first <= started, "a copy was begun twice: {why}");
}
