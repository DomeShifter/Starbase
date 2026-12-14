//! Docs' Share button and the server calls behind it. The window itself is the ONE shared Share
//! window (`starbase_design::ui::share_dialog`, card 159): this file only fetches who has access
//! (`GET api/files/<id>/sharing`, `GET api/users`), sends what changed (`POST …/sharing`, only the
//! changed people and General access), copies the link and shows "Shared with …" with Undo.
//! A document not saved yet is saved first; the window opens once the server has given it an id.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{Map, Value as Json, json};
use starbase_design::Role;
use starbase_design::ui::share_dialog::{Kind, ShareDialog, ShareEvent, ShareOut, SharePerson};
use wordcraft_ui_egui::WordApp;

use crate::server::{Link, api, fetch};

/// The message bar's owner name, so its Undo comes back here.
const BAR: &str = "stardocs-share";

enum Reply {
    Loaded { people: Vec<SharePerson>, link: Option<Role>, you: Role },
    Users(Vec<SharePerson>),
    Saved,
    Undone,
    Error(String),
}

#[derive(Default)]
pub struct Share {
    inbox: Rc<RefCell<Vec<Reply>>>,
    /// Share was pressed on a document not saved yet: it is being saved, and the window opens once
    /// the server has given it an id.
    pending: bool,
    id: String,
    dialog: Option<ShareDialog>,
    /// Everyone with an account, until the sharing answer is in too.
    users: Option<Vec<SharePerson>>,
    loaded: Option<(Vec<SharePerson>, Option<Role>, Role)>,
    /// The reverse of the last save, for the message bar's Undo.
    undo: Option<ShareEvent>,
    out: ShareOut,
    /// The signed-in username, for "(you)" after your own name.
    me: String,
}

fn call(
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: &'static str,
    url: String,
    body: Option<Json>,
    then: impl FnOnce(Json) -> Reply + 'static,
) {
    let (inbox, ctx) = (inbox.clone(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let bytes = body.map(|b| serde_json::to_vec(&b).unwrap_or_default());
        let reply = match fetch(method, &url, None, bytes.as_deref()).await {
            Ok((s, _, bytes)) => {
                let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
                if s < 400 { then(v) } else { Reply::Error(v["error"].as_str().map_or(format!("The server said {s}."), str::to_string)) }
            }
            Err(e) => Reply::Error(e),
        };
        inbox.borrow_mut().push(reply);
        ctx.request_repaint();
    });
}

fn person(p: &Json, me: &str) -> SharePerson {
    let username = p["username"].as_str().unwrap_or("");
    starbase_design::ui::know_person(username, p["colour"].as_str().unwrap_or(""));
    SharePerson {
        username: username.into(),
        name: p["name"].as_str().unwrap_or("").into(),
        colour: p["colour"].as_str().unwrap_or("").into(),
        role: p["role"].as_str().and_then(Role::parse),
        you: !me.is_empty() && username == me,
    }
}

/// The body `POST …/sharing` takes: only what changed.
fn body(e: &ShareEvent) -> Option<Json> {
    let ShareEvent::Save { people, link } = e else { return None };
    let mut map = Map::new();
    for (u, w) in people {
        map.insert(u.clone(), json!(w));
    }
    let mut b = json!({ "people": map });
    if let Some(l) = link {
        b["link"] = json!(l);
    }
    Some(b)
}

impl Share {
    /// The Share button: opens the window, saving the document first if the server hasn't got it yet.
    pub fn ask(&mut self, app: &mut WordApp, link: &Link, ctx: &egui::Context) {
        if link.id().is_none() {
            self.pending = true;
            link.save_now(app);
        } else {
            self.start(link, ctx);
        }
    }

    fn start(&mut self, link: &Link, ctx: &egui::Context) {
        let Some(id) = link.id() else { return };
        let name = link.name();
        let name = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s).to_string();
        let mut d = ShareDialog::new(Kind::Doc, &name);
        d.link_url = link_url(&id);
        self.dialog = Some(d);
        self.id = id;
        self.me = link.me().map(|(_, username, _)| username).unwrap_or_default();
        self.fetch(ctx);
    }

    fn fetch(&mut self, ctx: &egui::Context) {
        self.users = None;
        self.loaded = None;
        let me = self.me.clone();
        let me2 = me.clone();
        call(&self.inbox, ctx, "GET", api(&format!("api/files/{}/sharing", self.id)), None, move |v| Reply::Loaded {
            people: v["people"].as_array().into_iter().flatten().map(|p| person(p, &me)).collect(),
            link: v["link"].as_str().and_then(Role::parse),
            you: Role::or_viewer(v["you"].as_str()),
        });
        call(&self.inbox, ctx, "GET", api("api/users"), None, move |v| {
            Reply::Users(
                v.as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| person(&json!({"role": null, "username": p["username"], "name": p["name"], "colour": p["colour"]}), &me2))
                    .collect(),
            )
        });
    }

    /// Every frame: the pending first save, and the server's replies.
    pub fn logic(&mut self, link: Option<&Link>, ctx: &egui::Context) {
        if self.pending
            && let Some(link) = link
            && link.id().is_some()
        {
            self.pending = false;
            self.start(link, ctx);
        }
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            match r {
                Reply::Loaded { people, link, you } => self.loaded = Some((people, link, you)),
                Reply::Users(u) => self.users = Some(u),
                Reply::Saved => {
                    if let Some(mut d) = self.dialog.take() {
                        let (words, undo) = d.saved();
                        self.undo = Some(undo);
                        starbase_design::ui::message_bar::say(ctx, BAR, &words, Some("Undo"));
                    }
                }
                Reply::Undone => starbase_design::ui::message_bar::say(ctx, BAR, "Sharing restored", None),
                Reply::Error(e) => match self.dialog.as_mut() {
                    Some(d) => d.failed(&e),
                    None => starbase_design::ui::message_bar::say(ctx, BAR, &e, None),
                },
            }
        }
        if let Some(d) = self.dialog.as_mut()
            && !d.loaded
            && let (Some(users), Some(_)) = (&self.users, &self.loaded)
        {
            let users = users.clone();
            let (people, link, you) = self.loaded.take().unwrap_or_default();
            d.load(people, users, link, you);
        }
    }

    /// The window is showing.
    pub fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// Whether the Share button is waiting for the first save.
    pub fn waiting(&self) -> bool {
        self.pending
    }

    /// The window's state and where its parts are, for the test hook ("shareDialog").
    pub fn state(&self) -> Json {
        let Some(d) = &self.dialog else { return Json::Null };
        let r = |r: &egui::Rect| json!([r.min.x, r.min.y, r.width(), r.height()]);
        let o = &self.out;
        json!({
            "loaded": d.loaded, "busy": d.busy, "error": d.error, "discard": d.discard,
            "search": d.search, "addAs": starbase_design::ui::share_dialog::role_word(Some(d.add_as)), "status": o.status_text, "chips": o.chips.iter().map(|(u, x)| json!({"user": u, "rect": r(x)})).collect::<Vec<_>>(),
            "fileId": self.id, "you": self.me, "note": o.note.map(|x| r(&x)), "copy": o.copy.map(|x| r(&x)),
            "accessLine": d.access_line(), "summary": d.summary(), "general": starbase_design::ui::share_dialog::link_word(d.link),
            "rows": o.rows.iter().map(|(u, t, m)| json!({"user": u, "hasAccess": d.ticked(u), "role": starbase_design::ui::share_dialog::role_word(d.shown_role(u)), "action": r(t), "menu": r(m)})).collect::<Vec<_>>(),
            "options": o.options.iter().map(|(u, w, x)| json!({"user": u, "word": w, "rect": r(x)})).collect::<Vec<_>>(),
            "generalOptions": o.general_options.iter().map(|(w, x)| json!({"word": w, "rect": r(x)})).collect::<Vec<_>>(),
        })
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let bar = starbase_design::ui::message_bar::show_editor(ctx);
        if let Some(b) = bar.action {
            crate::shell::target(ctx, "share: undo", b);
        }
        if starbase_design::ui::message_bar::take_action(ctx, BAR)
            && let Some(undo) = self.undo.take()
            && let Some(b) = body(&undo)
        {
            call(&self.inbox, ctx, "POST", api(&format!("api/files/{}/sharing", self.id)), Some(b), |_| Reply::Undone);
        }
        let Some(d) = self.dialog.as_mut() else { return };
        self.out = d.show(ctx, look, "stardocs_share");
        let o = &self.out;
        for (name, rect) in [
            ("share: dialog", o.dialog),
            ("share: search", o.search),
            ("share: general", o.general),
            ("share: link settings", o.link_settings),
            ("share: copy link", o.copy),
            ("share: shared note", o.note),
            ("share: cancel", o.buttons.first().copied().filter(|_| o.buttons.len() == 2)),
            ("share: close", o.buttons.first().copied().filter(|_| !d.loaded)),
            ("share: save", o.buttons.get(1).copied().filter(|_| d.loaded)),
            ("share: keep editing", o.discard.first().copied()),
            ("share: discard", o.discard.get(1).copied()),
        ] {
            if let Some(r) = rect {
                crate::shell::target(ctx, name, r);
            }
        }
        for (u, tick, menu) in &o.rows {
            crate::shell::target(ctx, &format!("share: add {u}"), *tick);
            crate::shell::target(ctx, &format!("share: role {u}"), *menu);
        }
        let mut retry = false;
        match o.event.clone() {
            Some(ShareEvent::Close) => self.dialog = None,
            Some(ShareEvent::Retry) => {
                let name = d.name.clone();
                *d = ShareDialog::new(Kind::Doc, &name);
                d.link_url = link_url(&self.id);
                retry = true;
            }
            Some(ShareEvent::CopyLink) => {
                let ok = copy_text(&d.link_url);
                d.copied(ok, ctx.input(|i| i.time));
            }
            Some(save @ ShareEvent::Save { .. }) => {
                if let Some(b) = body(&save) {
                    call(&self.inbox, ctx, "POST", api(&format!("api/files/{}/sharing", self.id)), Some(b), |_| Reply::Saved);
                }
            }
            None => {}
        }
        if retry {
            self.fetch(ctx);
        }
    }
}

/// The address Copy link copies: this page with the document's id (the reader signs in first).
fn link_url(id: &str) -> String {
    let base = web_sys::window().and_then(|w| w.location().href().ok()).unwrap_or_default();
    let base = base.split(['?', '#']).next().unwrap_or("").to_string();
    format!("{base}?file={id}")
}

/// Copies `text`. Browsers offer the clipboard API only on https (or localhost), so on a plain
/// http address this falls back to the old way: a hidden text box, selected, and "copy".
fn copy_text(text: &str) -> bool {
    use wasm_bindgen::JsCast as _;
    let Some(w) = web_sys::window() else { return false };
    let nav = w.navigator();
    let has_api = js_sys::Reflect::get(&nav, &"clipboard".into()).is_ok_and(|c| !c.is_undefined() && !c.is_null());
    if has_api {
        let _ = nav.clipboard().write_text(text);
        return true;
    }
    let Some(doc) = w.document() else { return false };
    let Ok(area) = doc.create_element("textarea") else { return false };
    let Ok(area) = area.dyn_into::<web_sys::HtmlTextAreaElement>() else { return false };
    area.set_value(text);
    let _ = area.set_attribute("style", "position:fixed;top:0;left:0;opacity:0");
    let Some(body) = doc.body() else { return false };
    if body.append_child(&area).is_err() {
        return false;
    }
    area.select();
    let done = doc.dyn_ref::<web_sys::HtmlDocument>().is_some_and(|d| d.exec_command("copy").unwrap_or(false));
    area.remove();
    done
}
