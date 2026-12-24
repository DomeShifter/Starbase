//! Card 312: the Duplicates page asks what Keep would do only for the groups on screen (and one
//! screen below), at most 2 at a time, on both tabs, and asks nothing more once it is left. It
//! asked for all 100 at once: All photos then waited for the browser's few connections.
use super::super::{PhotoMode, StartsOn, albums::Tab};
use crate::store::{Backend, Done, Method, Store};
use serde_json::{Value as Json, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A server with 100 groups per tab that keeps every preview answer back until told.
#[derive(Default)]
struct Server {
    /// Exact groups as an older server sends them (no v3 part, no stamp).
    old: Cell<bool>,
    urls: RefCell<Vec<String>>,
    /// Every preview asked for: its group's number.
    asked: RefCell<Vec<usize>>,
    held: RefCell<Vec<(usize, Done)>>,
    keeps: RefCell<Vec<Json>>,
}

impl Server {
    fn groups(&self, exact: bool) -> Json {
        let v3 = |g: usize, i: usize| {
            json!({"version": 0, "version_best": format!("g{g}p0"), "default": if i == 0 { "keep" } else { "bin" },
                "default_reason": if i == 0 { "best" } else { "lesser" }, "hard": null, "mine": true, "has": {}})
        };
        let groups: Vec<Json> = (0..100)
            .map(|g| {
                let photos: Vec<Json> = (0..2)
                    .map(|i| {
                        let mut p = json!({"id": format!("g{g}p{i}"), "name": format!("{g}-{i}.jpg"), "size": 1000, "where": format!("F{i}"),
                            "can_bin": true, "pixels": [4000, 3000], "best": i == 0, "ticked": i > 0});
                        if !self.old.get() {
                            p["v3"] = v3(g, i);
                        }
                        p
                    })
                    .collect();
                let mut j = json!({"key": format!("k{g}"), "kind": "Smaller copies", "wasted": 1000, "photos": photos});
                if !(exact && self.old.get()) {
                    j["stamp"] = json!(format!("s{g}"));
                }
                j
            })
            .collect();
        json!({"enabled": true, "ai_tags": "on", "wasted": 100_000, "free": 100_000, "offset": 0, "hidden_offset": 0, "total": 100, "groups": groups, "hidden": []})
    }
}

impl Store for Server {
    fn call(&self, _: &egui::Context, _: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
        let body: Json = body.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        self.urls.borrow_mut().push(url.to_string());
        if url == "api/photos/duplicates/preview" {
            let g = body["keep"].as_str().unwrap()[1..].split('p').next().unwrap().parse().unwrap();
            self.asked.borrow_mut().push(g);
            self.held.borrow_mut().push((g, done));
        } else if url == "api/photos/duplicates/keep" {
            self.keeps.borrow_mut().push(body);
        } else if url.starts_with("api/photos/duplicates?") || url.starts_with("api/photos/lookalikes?") {
            done(Ok((200, serde_json::to_vec(&self.groups(url.contains("duplicates"))).unwrap())));
        }
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
    fn has_photos(&self) -> bool {
        true
    }
}

struct Rig {
    ctx: egui::Context,
    server: Rc<Server>,
    store: Backend,
    pm: PhotoMode,
    t: f64,
    events: Vec<egui::Event>,
}

impl Rig {
    /// Photos opened on Duplicates, `tab` 0 Exact copies or 1 Look-alikes.
    fn new(tab: usize, old: bool) -> Rig {
        let server = Rc::new(Server { old: Cell::new(old), ..Default::default() });
        let mut pm = PhotoMode { on: true, newest_first: StartsOn(true), ..Default::default() };
        pm.go(Tab::Duplicates);
        pm.dups.tab = tab;
        let mut r = Rig { ctx: egui::Context::default(), store: Backend(server.clone()), server, pm, t: 10.0, events: Vec::new() };
        r.frames(8);
        let n = if tab == 0 { r.pm.dups.exact.len() } else { r.pm.dups.look.groups.len() };
        assert_eq!(n, 100, "the tab lists its 100 groups");
        r
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.t += 0.016;
            let input = egui::RawInput {
                time: Some(self.t),
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0))),
                events: std::mem::take(&mut self.events),
                ..Default::default()
            };
            let (pm, store) = (&mut self.pm, &self.store);
            let mut out = self.ctx.run_ui(input, |ui| {
                pm.logic(&ui.ctx().clone(), store, Some("ada".into()));
                pm.tab_ui(ui, store, "ada");
            });
            out.textures_delta.clear();
        }
    }
    fn out(&self) -> usize {
        self.server.held.borrow().len()
    }
    /// The oldest preview held back is answered (`ok`) or fails; returns its group.
    fn answer(&mut self, ok: bool) -> usize {
        let (g, done) = self.server.held.borrow_mut().remove(0);
        let copy = |i: usize| json!({"id": format!("g{g}p{i}"), "folder": format!("F{i}"), "d": {"taken": "2019-06-01T14:03:00"}});
        let v = json!({"copies": [copy(0), copy(1)], "new": {}, "added": [], "etag": format!("e{g}"), "writable": true});
        done(if ok { Ok((200, serde_json::to_vec(&v).unwrap())) } else { Err("no answer".into()) });
        self.frames(3);
        g
    }
    /// Answers until nothing is out any more; returns the most that were out at once.
    fn answer_all(&mut self) -> usize {
        let mut most = self.out();
        while self.out() > 0 {
            self.answer(true);
            most = most.max(self.out());
        }
        most
    }
    fn asked(&self) -> Vec<usize> {
        self.server.asked.borrow().clone()
    }
}

#[test]
fn previews_only_for_groups_on_screen_and_two_at_a_time_on_both_tabs() {
    for tab in [0, 1] {
        let mut r = Rig::new(tab, false);
        r.frames(10);
        assert_eq!(r.asked(), vec![0, 1], "tab {tab}: the two topmost groups first, the rest waits");
        assert_eq!(r.answer_all(), 2, "tab {tab}: never more than 2 out");
        let asked = r.asked();
        assert!(asked.len() > 2 && asked.len() < 20, "tab {tab}: what is on screen and one screen below, not all 100: {asked:?}");
        assert_eq!(asked, (0..asked.len()).collect::<Vec<_>>(), "tab {tab}: from the top down, each once");
        // Far down the list: the groups there are asked for, those passed on the way need not be.
        r.events.push(egui::Event::PointerMoved(egui::pos2(640.0, 500.0)));
        r.frames(1);
        let wheel = |y: f32| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Default::default(),
        };
        r.events.push(wheel(-1_000_000.0));
        r.frames(120);
        assert!(r.out() <= 2, "tab {tab}: scrolling asks for no more than 2 at once");
        r.answer_all();
        let asked = r.asked();
        assert!(asked.contains(&99), "tab {tab}: the last group is on screen now, so it is asked for: {asked:?}");
        assert!(asked.len() < 60, "tab {tab}: the groups scrolled past are not all asked for: {}", asked.len());
    }
}

#[test]
fn leaving_the_page_asks_for_no_more_previews_and_coming_back_counts_those_still_out() {
    for tab in [0, 1] {
        let mut r = Rig::new(tab, false);
        assert_eq!(r.out(), 2, "tab {tab}");
        r.pm.go(Tab::Photos);
        r.server.urls.borrow_mut().clear();
        r.frames(5);
        assert!(
            r.server.urls.borrow().iter().any(|u| u.starts_with("api/photos?all=1&months=1")),
            "tab {tab}: All photos asks for its months at once"
        );
        // Back on Duplicates while the two are still out: they count, nothing more is sent.
        r.pm.go(Tab::Duplicates);
        r.frames(8);
        assert_eq!(r.asked().len(), 2, "tab {tab}: two are still out");
        r.pm.go(Tab::Photos);
        r.frames(2);
        r.answer(true);
        r.answer(true);
        r.frames(8);
        assert_eq!(r.asked().len(), 2, "tab {tab}: nothing is asked for a page that is not open");
        r.pm.go(Tab::Duplicates);
        r.frames(8);
        assert_eq!(r.out(), 2, "tab {tab}: open again, it asks again");
    }
}

#[test]
fn a_preview_that_fails_makes_room_for_the_next() {
    let mut r = Rig::new(0, false);
    assert_eq!(r.asked(), [0, 1]);
    r.answer(false);
    assert_eq!((r.asked(), r.out()), (vec![0, 1, 2], 2), "the next one went out in its place");
    r.answer_all();
    let asked = r.asked();
    assert_eq!(asked.iter().filter(|g| **g == 0).count(), 1, "a failed one is not asked for again by itself, as before");
}

/// Keep reads the ticks, never the preview: the same request before the preview is there and after.
#[test]
fn keep_sends_the_same_before_and_after_the_preview() {
    for tab in [0, 1] {
        let mut r = Rig::new(tab, false);
        let keep = |r: &mut Rig| {
            let (ctx, store) = (r.ctx.clone(), Backend(r.server.clone()));
            assert!(r.pm.dup_act(&ctx, &store, tab == 0, super::super::dupcard::Act::Keep(0)).is_none());
            r.server.keeps.borrow_mut().pop().expect("a Keep was sent")
        };
        let before = keep(&mut r);
        r.answer_all();
        let g = if tab == 0 { &r.pm.dups.exact[0] } else { &r.pm.dups.look.groups[0] };
        assert!(g.preview.is_some(), "tab {tab}: the preview came");
        assert_eq!(before, keep(&mut r), "tab {tab}");
        assert_eq!(before["bin"], json!(["g0p1"]), "tab {tab}: the ticked copy, nothing else");
    }
}

/// An older server's Exact groups send the preview's etag with Keep, also from "Keep best in N
/// groups": every group still gets its preview, two at a time.
#[test]
fn an_older_servers_groups_all_get_the_etag_keep_sends() {
    let mut r = Rig::new(0, true);
    assert_eq!(r.answer_all(), 2, "never more than 2 out");
    let (body, _, _) = r.pm.dups.many().unwrap();
    let etags: Vec<&str> = body["groups"].as_array().unwrap().iter().filter_map(|g| g["etag"].as_str()).collect();
    assert_eq!(etags.len(), 100, "each group's own etag goes with Keep");
}

/// Ticks changed while an answer is out or the new question still waits its turn: the late answer
/// to the old question is dropped, and the new one is asked.
#[test]
fn an_answer_to_older_ticks_is_dropped() {
    for tab in [0, 1] {
        let mut r = Rig::new(tab, false);
        // Copy 0 is no longer the best one: another question about group 0. Both places are taken.
        let list = if tab == 0 { &mut r.pm.dups.exact } else { &mut r.pm.dups.look.groups };
        Rc::make_mut(list)[0].make_best(1);
        r.frames(3);
        assert_eq!(r.answer(true), 0, "tab {tab}: the late answer");
        let first = |r: &Rig| if tab == 0 { r.pm.dups.exact[0].preview.clone() } else { r.pm.dups.look.groups[0].preview.clone() };
        assert!(first(&r).is_none(), "tab {tab}: an answer about other ticks is not shown");
        r.answer_all();
        assert_eq!(r.asked().iter().filter(|g| **g == 0).count(), 2, "tab {tab}: asked again for the new ticks");
        assert!(first(&r).is_some(), "tab {tab}: and that answer is shown");
    }
}
