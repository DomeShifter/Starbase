//! A [`Store`] that lets loads recover by themselves after a short outage (card 289): a read
//! (GET) the server couldn't answer waits and is asked again (1, 2, 4, 8, then every 15 s, one
//! probe at a time: starbase_design::reconnect), and its answer goes to the screen that asked as
//! if nothing had happened. Saves and other changes (POST, PUT, DELETE) pass straight through and
//! keep their own handling. It also reads `build.json` now and then, so an open page notices
//! that the server was updated.

use std::cell::RefCell;
use std::rc::Rc;

use starbase_design::browser_file::changed;
use starbase_design::reconnect::{Reconnect, VERSION_EVERY, VersionWatch, retryable};

use crate::store::{Answer, Done, Method, Pasted, Store};

/// A load waiting for the server.
struct Load {
    url: String,
    if_match: Option<String>,
    done: Done,
}

#[derive(Default)]
struct State {
    link: Reconnect<Load>,
    version: VersionWatch,
    version_at: f64,
    version_busy: bool,
    ctx: Option<egui::Context>,
}

/// Wraps the server's store (web.rs) with retries for loads.
pub(crate) struct Retrying {
    inner: Rc<dyn Store>,
    state: Rc<RefCell<State>>,
    /// Seconds, from any start (tests drive their own clock).
    clock: Rc<dyn Fn() -> f64>,
}

impl Retrying {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the web app's; tests use with_clock"))]
    pub(crate) fn new(inner: Rc<dyn Store>) -> Retrying {
        Retrying::with_clock(inner, Rc::new(|| gridcraft_ui_egui::monotonic_ms() / 1000.0))
    }

    pub(crate) fn with_clock(inner: Rc<dyn Store>, clock: Rc<dyn Fn() -> f64>) -> Retrying {
        Retrying { inner, state: Rc::default(), clock }
    }

    fn send(&self, ctx: &egui::Context, load: Load, probe: bool) {
        send(self.inner.clone(), self.state.clone(), self.clock.clone(), ctx.clone(), load, probe);
    }

    fn ask_version(&self, ctx: &egui::Context) {
        {
            let mut s = self.state.borrow_mut();
            if s.version_busy {
                return;
            }
            s.version_busy = true;
            s.version_at = (self.clock)() + VERSION_EVERY;
        }
        let state = self.state.clone();
        self.inner.call(
            ctx,
            Method::Get,
            "build.json",
            None,
            Box::new(move |answer| {
                let mut s = state.borrow_mut();
                s.version_busy = false;
                if let Ok((200, body)) = answer {
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    s.version.seen(v["commit"].as_str().unwrap_or(""));
                }
            }),
        );
    }
}

fn send(inner: Rc<dyn Store>, state: Rc<RefCell<State>>, clock: Rc<dyn Fn() -> f64>, ctx: egui::Context, load: Load, probe: bool) {
    let Load { url, if_match, done } = load;
    let (inner2, ctx2, url2, if2) = (inner.clone(), ctx.clone(), url.clone(), if_match.clone());
    inner.call_if(
        &ctx,
        Method::Get,
        &url,
        None,
        if_match,
        Box::new(move |answer| {
            if retryable(&answer.as_ref().map(|a| a.0).map_err(Clone::clone)) {
                let wait = state.borrow_mut().link.failed(Load { url: url2, if_match: if2, done }, clock(), probe);
                ctx2.request_repaint_after(std::time::Duration::from_secs_f64(wait + 0.01));
                ctx2.request_repaint();
                return;
            }
            let (back, was) = state.borrow_mut().link.answered();
            done(answer);
            if was {
                // Back after an outage: perhaps an update; ask which build runs now.
                state.borrow_mut().version_at = 0.0;
                ctx2.request_repaint();
            }
            for load in back {
                send(inner2.clone(), state.clone(), clock.clone(), ctx2.clone(), load, false);
            }
        }),
    );
}

/// A change is done only when the server itself says so (`changed`), not a page before it.
fn own_yes(answer: Answer) -> Answer {
    changed(answer.map(|(status, body)| (status, (), body))).map(|(status, (), body)| (status, body))
}

impl Store for Retrying {
    fn call(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
        self.call_if(ctx, method, url, body, None, done);
    }

    fn call_if(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, if_match: Option<String>, done: Done) {
        self.state.borrow_mut().ctx = Some(ctx.clone());
        if method != Method::Get || body.is_some() {
            let done = if method == Method::Get { done } else { Box::new(move |a: Answer| done(own_yes(a))) };
            return self.inner.call_if(ctx, method, url, body, if_match, done);
        }
        self.send(ctx, Load { url: url.to_string(), if_match, done }, false);
    }

    fn poll(&self) {
        self.inner.poll();
        let now = (self.clock)();
        let (ctx, due, ask) = {
            let mut s = self.state.borrow_mut();
            let Some(ctx) = s.ctx.clone() else { return };
            let due = s.link.due(now);
            if let Some(left) = s.link.wait_left(now) {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left + 0.01));
            }
            let ask = !s.link.reconnecting() && now >= s.version_at;
            (ctx, due, ask)
        };
        if let Some(load) = due {
            self.send(&ctx, load, true);
        }
        if ask {
            self.ask_version(&ctx);
        }
    }

    fn reconnecting(&self) -> bool {
        self.state.borrow().link.reconnecting()
    }

    fn updated(&self) -> bool {
        self.state.borrow().version.offer()
    }

    fn dismiss_update(&self) {
        self.state.borrow_mut().version.dismiss();
    }

    fn open(&self, id: &str, name: &str) -> Result<(), String> {
        self.inner.open(id, name)
    }
    fn open_here(&self, id: &str, name: &str) -> Result<(), String> {
        self.inner.open_here(id, name)
    }
    fn pick_files(&self, got: crate::store::GotFile) {
        self.inner.pick_files(got);
    }
    fn pick_one(&self, got: crate::store::GotFile) {
        self.inner.pick_one(got);
    }
    fn pick_folder(&self, got: crate::store::GotFile) {
        self.inner.pick_folder(got);
    }
    fn pick_media(&self, got: crate::store::GotFile) {
        self.inner.pick_media(got);
    }
    fn paste_pictures(&self, from_key: bool, got: Box<dyn FnOnce(Pasted)>) {
        self.inner.paste_pictures(from_key, got);
    }
    fn clip_mark(&self, ctx: &egui::Context, text: &str, refused: Option<starbase_design::copy_out::Taken>) {
        self.inner.clip_mark(ctx, text, refused);
    }
    fn paste_catch(&self, on: bool) {
        self.inner.paste_catch(on);
    }
    fn can_read_clipboard(&self) -> bool {
        self.inner.can_read_clipboard()
    }
    fn takes_pieces(&self) -> bool {
        self.inner.takes_pieces()
    }
    fn download(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.download(name, bytes)
    }
    fn setting(&self, key: &str) -> Option<String> {
        self.inner.setting(key)
    }
    fn set_setting(&self, key: &str, value: &str) {
        self.inner.set_setting(key, value);
    }
    fn start_dir(&self) -> Option<String> {
        self.inner.start_dir()
    }
    fn start_app(&self) -> Option<String> {
        self.inner.start_app()
    }
    fn take_binned(&self) -> Option<starbase_design::drive::Binned> {
        self.inner.take_binned()
    }
    fn start_new(&self) -> Option<String> {
        self.inner.start_new()
    }
    fn has_slides(&self) -> bool {
        self.inner.has_slides()
    }
    fn opens_any_file(&self) -> bool {
        self.inner.opens_any_file()
    }
    fn has_photos(&self) -> bool {
        self.inner.has_photos()
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn server(&self) -> Option<starbase_connect::Server> {
        self.inner.server()
    }
}
