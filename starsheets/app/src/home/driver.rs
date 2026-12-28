//! One shared test driver for the home screen (Drive and Photos), test-only.
//!
//! - [`FakeServer`]: answers by ROUTE (method + address), never by how many calls came before, so a
//!   new start-up load does not shift what a test sees. Answers are set per route; every request is
//!   recorded for checks; `set_down` makes the server unreachable until `set_up`.
//! - [`Driver`]: the whole home screen in a kittest harness with the app's real fonts and theme,
//!   the real [`Retrying`] store in front of the fake (as the web app has), and a test clock for it.
//!
//! Use:
//! ```ignore
//! let server = FakeServer::new();
//! server.on(Method::Get, "api/files", json!({"files": [], "folders": ["Trips"]}));
//! let mut d = Driver::drive(&server);
//! d.click("New");
//! d.expect_text("New folder");
//! ```

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::Value as Json;

use super::{Home, View};
use crate::retrying::Retrying;
use crate::store::{Answer, Backend, Done, Method, Store};

/// What a route answers.
pub(crate) enum Reply {
    /// A status and a JSON body.
    Json(u16, Json),
    /// A status and raw bytes.
    Bytes(u16, Vec<u8>),
    /// The request does not reach the server (the error text the store would give).
    Fail(String),
    /// No answer yet: kept until [`FakeServer::answer_held`].
    Hold,
}

/// One request the app made.
#[derive(Clone, Debug)]
pub(crate) struct Req {
    pub method: Method,
    pub url: String,
    pub if_match: Option<String>,
    pub body: Option<Vec<u8>>,
    /// It was answered with a failure (server down or a `Reply::Fail` route).
    pub failed: bool,
}

impl Req {
    /// The address without its `?query`.
    pub fn path(&self) -> &str {
        self.url.split('?').next().unwrap_or("")
    }
    /// One query value, `%20` decoded.
    pub fn query(&self, key: &str) -> Option<String> {
        let q = self.url.split_once('?')?.1;
        q.split('&').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('=')).map(|v| v.replace("%20", " "))
    }
}

/// Routes are matched without the query, so a `?` here would never match, silently.
fn path_only(path: &str) {
    assert!(!path.contains('?'), "FakeServer: {path:?} has a query, but paths are compared without it: name the path only and check Req::query()");
}

type Handler = Rc<dyn Fn(&Req) -> Reply>;

struct Route {
    method: Method,
    /// Exact path, or a prefix when it ends in `*`.
    path: String,
    answer: Handler,
}

impl Route {
    fn matches(&self, r: &Req) -> bool {
        self.method == r.method
            && match self.path.strip_suffix('*') {
                Some(p) => r.path().starts_with(p),
                None => r.path() == self.path,
            }
    }
}

pub(crate) const DOWN: &str = "the file server can't be reached";

/// A files server that answers by route. Unrouted requests get 200 `{}` and are listed in
/// [`FakeServer::unrouted`], so a test can see what it did not plan for.
#[derive(Default)]
pub(crate) struct FakeServer {
    routes: RefCell<Vec<Route>>,
    log: RefCell<Vec<Req>>,
    held: RefCell<Vec<(Req, Done)>>,
    down: RefCell<Option<String>>,
    up_while_down: RefCell<Vec<String>>,
    settings: RefCell<HashMap<String, String>>,
    photos: Cell<bool>,
    start_app: RefCell<Option<String>>,
    /// The file picker that is open: a test hands it files, now or later.
    pub picker: RefCell<Option<crate::store::GotFile>>,
    /// That picker takes one file only.
    pub picks_one: Cell<bool>,
    start_dir: RefCell<Option<String>>,
    binned: RefCell<Option<starbase_design::drive::Binned>>,
}

impl FakeServer {
    /// An empty Drive: `GET api/files` lists nothing; everything else answers `{}`.
    pub fn new() -> Rc<FakeServer> {
        let s = Rc::new(FakeServer::default());
        s.on(Method::Get, "api/files", serde_json::json!({"files": [], "folders": []}));
        s
    }

    /// `method path` answers 200 with `body` from now on (a later route for the same path wins).
    pub fn on(&self, method: Method, path: &str, body: Json) {
        self.on_fn(method, path, move |_| Reply::Json(200, body.clone()));
    }

    /// `method path` answers whatever `f` says for each request (a stateful server).
    pub fn on_fn(&self, method: Method, path: &str, f: impl Fn(&Req) -> Reply + 'static) {
        path_only(path);
        self.routes.borrow_mut().push(Route { method, path: path.into(), answer: Rc::new(f) });
    }

    /// Unreachable from now on (every request fails), except paths given to [`Self::up_while_down`].
    pub fn set_down(&self) {
        *self.down.borrow_mut() = Some(DOWN.into());
    }

    /// Reachable again.
    pub fn set_up(&self) {
        *self.down.borrow_mut() = None;
    }

    pub fn is_down(&self) -> bool {
        self.down.borrow().is_some()
    }

    /// `path` (exact, or prefix with `*`) still answers while the server is down.
    pub fn up_while_down(&self, path: &str) {
        path_only(path);
        self.up_while_down.borrow_mut().push(path.into());
    }

    pub fn with_photos(&self, on: bool) {
        self.photos.set(on);
    }

    /// Drive opened at `?dir=`.
    pub fn with_start_dir(&self, dir: &str) {
        *self.start_dir.borrow_mut() = Some(dir.into());
    }

    /// Drive opened by a Move to bin in Sheets or Docs.
    pub fn with_binned(&self, b: starbase_design::drive::Binned) {
        *self.binned.borrow_mut() = Some(b);
    }

    pub fn with_start_app(&self, app: &str) {
        *self.start_app.borrow_mut() = Some(app.into());
    }

    /// Every request so far, in order.
    pub fn requests(&self) -> Vec<Req> {
        self.log.borrow().clone()
    }

    /// Requests matching `method` and `path` (exact, or prefix with `*`).
    pub fn sent(&self, method: Method, path: &str) -> Vec<Req> {
        path_only(path);
        let probe = Route { method, path: path.into(), answer: Rc::new(|_| Reply::Hold) };
        self.log.borrow().iter().filter(|r| probe.matches(r)).cloned().collect()
    }

    /// Requests that were not GETs.
    pub fn writes(&self) -> Vec<Req> {
        self.log.borrow().iter().filter(|r| r.method != Method::Get).cloned().collect()
    }

    /// How many requests failed (server down or a failing route).
    pub fn failed(&self) -> usize {
        self.log.borrow().iter().filter(|r| r.failed).count()
    }

    /// Requests no route was set for.
    pub fn unrouted(&self) -> Vec<Req> {
        let routes = self.routes.borrow();
        self.log.borrow().iter().filter(|r| !routes.iter().any(|x| x.matches(r))).cloned().collect()
    }

    /// Answers every held request whose path starts with `prefix`; returns how many. One answered with
    /// `Reply::Hold` stays held.
    pub fn answer_held(&self, prefix: &str, reply: impl Fn(&Req) -> Reply) -> usize {
        path_only(prefix);
        let held: Vec<_> = std::mem::take(&mut *self.held.borrow_mut());
        let mut n = 0;
        for (req, done) in held {
            let got = if req.path().starts_with(prefix) { answer(reply(&req)) } else { None };
            match got {
                Some(a) => {
                    n += 1;
                    done(a);
                }
                None => self.held.borrow_mut().push((req, done)),
            }
        }
        n
    }
}

fn answer(r: Reply) -> Option<Answer> {
    match r {
        Reply::Json(st, j) => Some(Ok((st, j.to_string().into_bytes()))),
        Reply::Bytes(st, b) => Some(Ok((st, b))),
        Reply::Fail(e) => Some(Err(e)),
        Reply::Hold => None,
    }
}

impl Store for FakeServer {
    fn call(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
        self.call_if(ctx, method, url, body, None, done);
    }
    fn call_if(&self, _: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, if_match: Option<String>, done: Done) {
        let mut req = Req { method, url: url.into(), if_match, body, failed: false };
        let down = self.down.borrow().clone().filter(|_| {
            !self.up_while_down.borrow().iter().any(|p| match p.strip_suffix('*') {
                Some(p) => req.path().starts_with(p),
                None => req.path() == p,
            })
        });
        let reply = match down {
            Some(e) => Reply::Fail(e),
            None => {
                // The newest route for this request wins; cloned out so a handler may add routes.
                let h = self.routes.borrow().iter().rev().find(|r| r.matches(&req)).map(|r| r.answer.clone());
                h.map_or(Reply::Json(200, serde_json::json!({})), |h| h(&req))
            }
        };
        req.failed = matches!(reply, Reply::Fail(_));
        self.log.borrow_mut().push(req.clone());
        match answer(reply) {
            Some(a) => done(a),
            None => self.held.borrow_mut().push((req, done)),
        }
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, got: crate::store::GotFile) {
        *self.picker.borrow_mut() = Some(got);
        self.picks_one.set(false);
    }
    fn pick_one(&self, got: crate::store::GotFile) {
        self.pick_files(got);
        self.picks_one.set(true);
    }
    fn pick_folder(&self, got: crate::store::GotFile) {
        self.pick_files(got);
    }
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, key: &str) -> Option<String> {
        self.settings.borrow().get(key).cloned()
    }
    fn set_setting(&self, key: &str, value: &str) {
        self.settings.borrow_mut().insert(key.into(), value.into());
    }
    fn has_photos(&self) -> bool {
        self.photos.get()
    }
    fn start_app(&self) -> Option<String> {
        self.start_app.borrow().clone()
    }
    fn start_dir(&self) -> Option<String> {
        self.start_dir.borrow().clone()
    }
    fn take_binned(&self) -> Option<starbase_design::drive::Binned> {
        self.binned.borrow_mut().take()
    }
}

/// The app's real fonts and house theme on `ctx`, as web.rs/native.rs set them up before the first
/// frame (tests with egui's default fonts panicked "No glyph for ●").
pub(crate) fn real_fonts(ctx: &egui::Context) {
    crate::fonts::install();
    let mut defs = gridcraft_ui_egui::theme::font_definitions();
    starbase_design::fonts::add_shared_faces(&mut defs);
    ctx.set_fonts(defs);
    crate::theme::install(ctx);
}

/// The whole home screen against a [`FakeServer`].
pub(crate) struct Driver {
    pub h: Harness<'static, Home>,
    pub server: Rc<FakeServer>,
    clock: Rc<Cell<f64>>,
}

impl Driver {
    /// The home screen built, not yet stepped.
    pub fn new(server: &Rc<FakeServer>) -> Driver {
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        let store = Retrying::with_clock(server.clone(), Rc::new(move || c.get()));
        let home = Home::with_store(Backend(Rc::new(store)));
        let h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |ui, home: &mut Home| {
                // As web.rs runs it: answers are applied in logic, before the frame.
                home.frame_for_test(ui);
            },
            home,
        );
        real_fonts(&h.ctx);
        Driver { h, server: server.clone(), clock }
    }

    /// Drive open after its first list (6 frames, as a page load).
    pub fn drive(server: &Rc<FakeServer>) -> Driver {
        let mut d = Driver::new(server);
        d.frames(6);
        d
    }

    /// Drive open in `folder` (a path in the list, e.g. "ada/Trips").
    pub fn at_folder(server: &Rc<FakeServer>, folder: &str) -> Driver {
        let mut d = Driver::drive(server);
        d.h.state_mut().go_folder(folder);
        d.frames(4);
        d
    }

    /// Photos open (the server has Photos).
    pub fn photos(server: &Rc<FakeServer>) -> Driver {
        server.with_photos(true);
        let mut d = Driver::drive(server);
        let store = d.h.state().store.clone();
        d.h.state_mut().photos.set_on(&store, true);
        d.frames(4);
        d
    }

    pub fn home(&self) -> &Home {
        self.h.state()
    }

    pub fn home_mut(&mut self) -> &mut Home {
        self.h.state_mut()
    }

    /// Exactly `n` frames (for screens that keep redrawing on purpose).
    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.h.step();
        }
    }

    /// Frames until nothing asks for an immediate redraw. If it never settles, fails naming `what`
    /// was being waited for, where the home screen is, and kittest's list of what kept redrawing
    /// (file:line of each repaint request).
    pub fn idle(&mut self, what: &str) {
        if let Err(e) = self.h.try_run() {
            let home = self.h.state();
            let view = match &home.view {
                Some(View::Mine(p)) => format!("Drive {p:?}"),
                Some(_) => "another Drive view".into(),
                None => "no view yet".into(),
            };
            panic!(
                "Driver::idle({what}): the screen never stopped redrawing ({view}, loading={}, photos={}, held requests={}).\n{e}",
                home.loading,
                home.photos.on,
                self.server.held.borrow().len()
            );
        }
    }

    /// The test clock (seconds), as the retrying store sees it.
    pub fn now(&self) -> f64 {
        self.clock.get()
    }

    /// Sets the test clock to `t` seconds and lets the screen settle (3 settles, as a few frames).
    pub fn at_time(&mut self, t: f64) {
        self.clock.set(t);
        for _ in 0..3 {
            self.idle(&format!("clock at {t} s"));
        }
    }

    /// Sets the test clock only, for a screen that has work to do at `t` (at_time waits for rest).
    pub fn clock_to(&mut self, t: f64) {
        self.clock.set(t);
    }

    /// Clicks the one widget labelled `label` (fails if none or several), then one frame.
    pub fn click(&mut self, label: &str) {
        self.h.get_by_label(label).click();
        self.h.step();
    }

    /// Clicks the last-drawn widget labelled `label` (a menu row over a page link of the same name).
    pub fn click_last(&mut self, label: &str) {
        self.h.get_all_by_label(label).last().unwrap_or_else(|| panic!("no widget labelled {label:?}")).click();
        self.h.step();
    }

    /// A real pointer press and release at `at` (for places with no label, e.g. empty page).
    pub fn click_at(&mut self, at: egui::Pos2) {
        self.h.event(egui::Event::PointerMoved(at));
        self.h.step();
        for pressed in [true, false] {
            self.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            self.h.step();
        }
    }

    /// Types `text` into whatever has focus, then one frame.
    pub fn type_text(&mut self, text: &str) {
        self.h.event(egui::Event::Text(text.into()));
        self.h.step();
    }

    /// Presses and releases `key`, then one frame.
    pub fn key(&mut self, key: egui::Key) {
        self.h.key_press(key);
        self.h.step();
    }

    /// How many widgets are labelled exactly `text`.
    pub fn count_text(&self, text: &str) -> usize {
        self.h.query_all_by_label(text).count()
    }

    /// Something labelled `text` is shown (exactly, or containing it).
    pub fn expect_text(&self, text: &str) {
        assert!(self.h.query_by_label_contains(text).is_some(), "expected {text:?} on screen");
    }

    /// Nothing labelled with `text` is shown.
    pub fn expect_no_text(&self, text: &str) {
        assert!(self.h.query_by_label_contains(text).is_none(), "{text:?} should not be on screen");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn answers_by_route_not_by_call_count() {
        let s = FakeServer::new();
        s.on(Method::Get, "api/photos/info/*", json!({"etag": "e1"}));
        let ctx = egui::Context::default();
        let got = Rc::new(RefCell::new(Vec::new()));
        for url in ["api/photos/info/p1", "api/files", "api/photos/info/p2?x=1", "api/nothing"] {
            let g = got.clone();
            s.call(&ctx, Method::Get, url, None, Box::new(move |a| g.borrow_mut().push(String::from_utf8(a.unwrap().1).unwrap())));
        }
        assert_eq!(*got.borrow(), [r#"{"etag":"e1"}"#, r#"{"files":[],"folders":[]}"#, r#"{"etag":"e1"}"#, "{}"]);
        assert_eq!(s.sent(Method::Get, "api/photos/info/*").len(), 2);
        assert_eq!(s.unrouted().iter().map(|r| r.url.clone()).collect::<Vec<_>>(), ["api/nothing"]);
        s.set_down();
        s.up_while_down("build.json");
        let fails = Rc::new(Cell::new(0));
        for url in ["api/files", "build.json"] {
            let f = fails.clone();
            s.call(&ctx, Method::Get, url, None, Box::new(move |a| f.set(f.get() + usize::from(a.is_err()))));
        }
        assert_eq!((fails.get(), s.failed()), (1, 1), "down: api/files fails, build.json still answers");
    }

    /// Each would otherwise match nothing, and a "was not sent" check would pass for nothing.
    #[test]
    fn fake_server_refuses_a_path_with_a_query() {
        let refused = |what: &str, f: &dyn Fn(&FakeServer)| {
            let s = FakeServer::new();
            let e = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&s))).expect_err(what);
            let said = e.downcast_ref::<String>().cloned().unwrap_or_default();
            assert!(said.contains("api/bin?drive=1") && said.contains("name the path only"), "{what}: {said}");
        };
        refused("on", &|s| s.on(Method::Get, "api/bin?drive=1", json!({})));
        refused("sent", &|s| drop(s.sent(Method::Get, "api/bin?drive=1")));
        refused("up_while_down", &|s| s.up_while_down("api/bin?drive=1"));
        refused("answer_held", &|s| drop(s.answer_held("api/bin?drive=1", |_| Reply::Hold)));
    }

    #[test]
    fn the_real_fonts_draw_the_dot_the_test_fonts_lacked() {
        // The harness runs one frame as it is built: draw nothing until the real fonts are in.
        let ready = Cell::new(false);
        let mut h = Harness::builder().build_ui(|ui| {
            if ready.get() {
                ui.label("● Saved");
            }
        });
        real_fonts(&h.ctx);
        ready.set(true);
        h.run();
        h.get_by_label("● Saved");
    }
}
