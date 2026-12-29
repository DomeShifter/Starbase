//! Who else has the open file open (card 661), for the apps without a live room (Docs, Slides): one line (a
//! WebSocket) to the server's `/api/here`, whose messages are described in the server's `here.rs`. The page says which
//! file it shows, and now and then that it holds a change that isn't saved; the server says who else is here. Nothing
//! else depends on it: without the line there are just no circles.
//!
//! [`Line`] decides, without a browser; [`tick`] carries it out with one. The parts of the window: [`circles`] and
//! [`bar`].

use std::cell::RefCell;

use serde_json::{Value, json};

use crate::people::SameNames;
use crate::reconnect::{load_retry_secs, spread};
use crate::ui::people_here::{EDITING, Here, people_here, shown_name};
use crate::ui::{Look, message_bar};

/// The server says something at least every 30 s; after this long without a word the line is dead (seconds).
const SILENT: f64 = 75.0;
/// How often "I hold a change that isn't saved" is said again. The server believes it for 60 s.
const TYPING_EVERY: f64 = 25.0;
/// The wait after a refusal, and once quick tries didn't help (a server or a proxy without this address).
const SLOW: f64 = 120.0;
const QUICK_TRIES: u32 = 6;

/// How the socket is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sock {
    None,
    Opening,
    Open,
    Closed,
}

/// What to do with the socket now.
#[derive(Debug, PartialEq)]
pub enum Step {
    Nothing,
    Connect,
    Close,
    Send(String),
}

/// The line of one page.
#[derive(Default)]
pub struct Line {
    file: Option<String>,
    /// Whose page this is, once that is known; empty when nobody signs in.
    me: Option<String>,
    people: Vec<Here>,
    /// The hello was sent on this socket.
    greeted: bool,
    heard_at: f64,
    said_at: Option<f64>,
    fails: u32,
    /// No new try before this.
    next: f64,
    /// The server turned this page away: the network coming back changes nothing about that.
    refused: bool,
    /// Who was editing when the words about it were closed (usernames).
    closed_for: Vec<String>,
}

impl Line {
    /// Everybody else with the file open, as the server gave them (by name).
    pub fn people(&self) -> &[Here] {
        &self.people
    }

    /// What to do now (seconds). `page`: this page's own id; `me`: whose page it is, empty when nobody signs in,
    /// `None` while that isn't known yet: a hello without it would be turned away. `unsaved`: it holds a change the
    /// server doesn't have.
    pub fn step(&mut self, now: f64, sock: Sock, file: Option<&str>, page: &str, me: Option<&str>, unsaved: bool) -> Step {
        if self.file.as_deref() != file || self.me.as_deref() != me {
            *self = Self { file: file.map(String::from), me: me.map(String::from), ..Self::default() };
            if sock != Sock::None {
                return Step::Close;
            }
        }
        let (Some(file), Some(me)) = (file, me) else { return Step::Nothing };
        match sock {
            Sock::None if now >= self.next => {
                (self.greeted, self.refused, self.said_at, self.heard_at) = (false, false, None, now);
                Step::Connect
            }
            Sock::None => Step::Nothing,
            Sock::Opening | Sock::Open if now - self.heard_at < SILENT => {
                if sock == Sock::Opening {
                    return Step::Nothing;
                }
                if !std::mem::replace(&mut self.greeted, true) {
                    return Step::Send(json!({"here": 1, "file": file, "page": page, "as": me}).to_string());
                }
                if unsaved && self.said_at.is_none_or(|at| now - at >= TYPING_EVERY) {
                    self.said_at = Some(now);
                    return Step::Send(json!({"typing": true}).to_string());
                }
                Step::Nothing
            }
            _ => {
                self.lost(now);
                Step::Close
            }
        }
    }

    /// The line is gone: who is here isn't known any more.
    fn lost(&mut self, now: f64) {
        self.people.clear();
        self.fails += 1;
        let wait = if self.fails > QUICK_TRIES { SLOW } else { spread(load_retry_secs(self.fails)) };
        self.next = self.next.max(now + wait);
    }

    /// The browser says the network is back: the next try is now, as with a kept save.
    pub fn online(&mut self) {
        if !self.refused {
            (self.next, self.fails) = (0.0, 0);
        }
    }

    /// The server said `text`. True: what shows is different now.
    pub fn heard(&mut self, now: f64, text: &str) -> bool {
        self.heard_at = now;
        let Ok(v) = serde_json::from_str::<Value>(text) else { return false };
        if let Some(people) = v["people"].as_array() {
            self.fails = 0;
            let people: Vec<Here> = people.iter().map(person).collect();
            if !people.iter().any(|p| p.can == EDITING) {
                self.closed_for.clear();
            }
            let news = people != self.people;
            self.people = people;
            return news;
        }
        // No access, somebody else signed in, or a page too old for this server: the line closes, and quick tries
        // would only be told the same.
        if ["no_access", "other_person", "old"].iter().any(|k| v[k] == true) {
            (self.next, self.refused) = (now + SLOW, true);
            return !std::mem::take(&mut self.people).is_empty();
        }
        false
    }

    /// How long until [`Self::step`] has something to do by itself (seconds).
    pub fn wait(&self, now: f64, sock: Sock, unsaved: bool) -> Option<f64> {
        self.file.as_ref().and(self.me.as_ref())?;
        let at = match sock {
            Sock::None => self.next,
            Sock::Open if unsaved => self.said_at.map_or(now, |at| at + TYPING_EVERY).min(self.heard_at + SILENT),
            _ => self.heard_at + SILENT,
        };
        Some((at - now).max(0.0))
    }

    /// What the line under the toolbar says while somebody else is editing, unless it was closed. For who may edit only.
    pub fn words(&self) -> Option<String> {
        let news = self.editing().any(|p| !self.closed_for.contains(&p.username));
        news.then(|| editing_too(&self.people)).flatten()
    }

    /// Its ×: it stays away until somebody it didn't name edits too, or nobody has been editing in between.
    pub fn close(&mut self) {
        self.closed_for = self.editing().map(|p| p.username.clone()).collect();
    }

    fn editing(&self) -> impl Iterator<Item = &Here> {
        self.people.iter().filter(|p| p.can == EDITING)
    }
}

fn person(v: &Value) -> Here {
    let of = |key: &str| v[key].as_str().unwrap_or_default().to_string();
    let can = if v["typing"] == true { EDITING.to_string() } else { of("can") };
    Here { username: of("username"), name: of("name"), colour: of("colour"), can }
}

/// "Ada is editing this too. …", when somebody is.
fn editing_too(people: &[Here]) -> Option<String> {
    let same = SameNames::of_people(people.iter().map(|p| (p.name.as_str(), p.username.as_str())));
    let editing: Vec<&Here> = people.iter().filter(|p| p.can == EDITING).collect();
    // Without sign-in nobody can tell who it is, or whether it is another tab of your own.
    let who = if editing.iter().any(|p| p.username.is_empty()) {
        return Some("This is also being edited in another tab or by someone else. If you both type, one of you may get a copy.".into());
    } else {
        editing.iter().map(|p| shown_name(p, &same)).collect::<Vec<_>>()
    };
    Some(match &who[..] {
        [] => return None,
        [a] => format!("{a} is editing this too. If you both type, one of you may get a copy."),
        [a, b] => format!("{a} and {b} are editing this too. If you all type, some of you may get a copy."),
        [a, rest @ ..] => format!("{a} and {} others are editing this too. If you all type, some of you may get a copy.", rest.len()),
    })
}

thread_local! {
    static LINE: RefCell<Line> = RefCell::default();
}

/// This page's line.
pub fn with<T>(f: impl FnOnce(&mut Line) -> T) -> T {
    LINE.with(|l| f(&mut l.borrow_mut()))
}

/// The circles in an app's header (its `Part::Extras`). Says where each stands, for the tests.
pub fn circles(ui: &mut egui::Ui, look: &Look) -> Vec<(String, egui::Rect)> {
    let people = with(|l| l.people().to_vec());
    let at = people_here(ui, look, &people, crate::avatar_pic::picture);
    if !at.is_empty() {
        ui.add_space(8.0);
    }
    at
}

/// The line under the toolbar (`top`: its bottom edge) while somebody else is editing too; `may_edit`: the person
/// here can type as well. Says where it and its × are.
pub fn bar(ctx: &egui::Context, look: &Look, may_edit: bool, top: f32) -> Vec<(String, egui::Rect)> {
    let Some(words) = with(|l| l.words()).filter(|_| may_edit) else { return Vec::new() };
    let out = message_bar::editing_bar(ctx, look, &words, top);
    if out.closed {
        with(Line::close);
        ctx.request_repaint();
    }
    [("here:bar", out.bar), ("here:bar-close", out.close)].into_iter().filter_map(|(n, r)| Some((n.to_string(), r?))).collect()
}

/// Who is here and what the line under the toolbar says, for the apps' test hooks.
pub fn test_state() -> Value {
    with(|l| {
        let people: Vec<Value> = l.people().iter().map(|p| json!([p.name, p.can])).collect();
        json!({"people": people, "words": l.words()})
    })
}

#[cfg(target_arch = "wasm32")]
pub use web::tick;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Duration;

    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::prelude::Closure;
    use web_sys::{Event, MessageEvent, WebSocket};

    use super::{Sock, Step, with};

    struct Socket {
        ws: WebSocket,
        how: Rc<Cell<Sock>>,
        _handlers: [Closure<dyn FnMut(Event)>; 3],
    }

    impl Drop for Socket {
        fn drop(&mut self) {
            self.ws.set_onopen(None);
            self.ws.set_onclose(None);
            self.ws.set_onmessage(None);
            let _ = self.ws.close();
        }
    }

    thread_local! {
        static SOCKET: RefCell<Option<Socket>> = const { RefCell::new(None) };
        /// How often the network had come back when that was last looked at.
        static BACK: Cell<u32> = const { Cell::new(0) };
        /// This page's own id, until it is loaded again: how the server knows a page that comes back.
        static PAGE: String = format!("{:x}{:x}", js_sys::Math::random().to_bits(), js_sys::Math::random().to_bits());
    }

    fn now() -> f64 {
        js_sys::Date::now() / 1000.0
    }

    fn connect(ctx: &egui::Context) -> Option<Socket> {
        let href = web_sys::window()?.location().href().ok()?;
        let url = web_sys::Url::new_with_base(&crate::browser_file::api("api/here"), &href).ok()?;
        url.set_protocol(if url.protocol() == "https:" { "wss:" } else { "ws:" });
        let ws = WebSocket::new(&url.href()).ok()?;
        let how = Rc::new(Cell::new(Sock::Opening));
        let turns = |to: Sock| {
            let (how, ctx) = (how.clone(), ctx.clone());
            Closure::<dyn FnMut(Event)>::new(move |_| {
                how.set(to);
                ctx.request_repaint();
            })
        };
        let (opened, closed) = (turns(Sock::Open), turns(Sock::Closed));
        // Read as it comes, not when the page is next drawn: a tab in the background isn't.
        let ctx = ctx.clone();
        let message = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let text = e.dyn_into::<MessageEvent>().ok().and_then(|m| m.data().as_string());
            if text.is_some_and(|t| with(|l| l.heard(now(), &t))) {
                ctx.request_repaint();
            }
        });
        ws.set_onopen(Some(opened.as_ref().unchecked_ref()));
        ws.set_onclose(Some(closed.as_ref().unchecked_ref()));
        ws.set_onmessage(Some(message.as_ref().unchecked_ref()));
        Some(Socket { ws, how, _handlers: [opened, closed, message] })
    }

    /// Every frame of an app that shows who is here. `file`: the server's file on this page, if there is one;
    /// `no_accounts`: it said that nobody signs in there; `unsaved`: the page holds a change the server doesn't have.
    pub fn tick(ctx: &egui::Context, file: Option<&str>, no_accounts: bool, unsaved: bool) {
        let me = crate::page_person::current().or_else(|| no_accounts.then(String::new));
        let woken = ctx.clone();
        let back = crate::saved::times_back_online(move || woken.request_repaint());
        if BACK.replace(back) != back {
            with(super::Line::online);
        }
        SOCKET.with(|socket| {
            let mut socket = socket.borrow_mut();
            let mut how = socket.as_ref().map_or(Sock::None, |s| s.how.get());
            match PAGE.with(|page| with(|l| l.step(now(), how, file, page, me.as_deref(), unsaved))) {
                Step::Nothing => {}
                Step::Connect => {
                    *socket = connect(ctx);
                    if socket.is_none() {
                        with(|l| l.lost(now()));
                    }
                }
                Step::Close => *socket = None,
                Step::Send(text) => drop(socket.as_ref().map(|s| s.ws.send_with_str(&text))),
            }
            how = socket.as_ref().map_or(Sock::None, |s| s.how.get());
            if let Some(wait) = with(|l| l.wait(now(), how, unsaved)) {
                ctx.request_repaint_after(Duration::from_secs_f64(wait.max(0.05)));
            }
        });
    }
}
