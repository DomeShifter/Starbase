//! Slides' Share window: the server calls behind it. The window itself is the ONE shared Share
//! window (`starbase_design::ui::share_dialog`, card 159): this file only fetches who has access
//! (`GET api/files/<id>/sharing`, `GET api/users`), sends what changed (`POST …/sharing`, only the
//! changed people and General access), copies the link and shows "Shared with …" with Undo.
//! Slides opens it only for a presentation already on the server.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{Value as Json, json};
use starbase_design::ui::share_dialog::{Kind, ShareDialog, ShareEvent, ShareOut, SharePerson};
use starbase_design::ui::share_wire::{ShareLoaded, share_person};

use crate::server::{api, fetch};

/// The message bar's owner name, so its Undo comes back here.
const BAR: &str = "starslides-share";

enum Reply {
    Loaded(ShareLoaded),
    Users(Vec<SharePerson>),
    Saved,
    Undone,
    Error(String),
}

#[derive(Default)]
pub struct Share {
    inbox: Rc<RefCell<Vec<Reply>>>,
    id: String,
    dialog: Option<ShareDialog>,
    /// Everyone with an account, until the sharing answer is in too.
    users: Option<Vec<SharePerson>>,
    loaded: Option<ShareLoaded>,
    /// The body that reverses the last save (quiet), for the message bar's Undo.
    undo: Option<Json>,
    out: ShareOut,
    /// The signed-in username, for "(you)" after your own name.
    me: String,
    /// Card 355 S6b: "Ada shared Budget.xlsx with you", asked for once on load.
    notices: starbase_design::ui::share_notice_editor::EditorNotices,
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

fn origin() -> String {
    web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default()
}

impl Share {
    /// The Share button: opens the window for file `id`; `me` is the signed-in username.
    pub fn start(&mut self, id: &str, name: &str, me: &str, ctx: &egui::Context) {
        let name = name.rsplit_once('.').map_or(name, |(s, _)| s).to_string();
        let mut d = ShareDialog::new(Kind::Slides, &name);
        d.link_url = link_url(id);
        self.dialog = Some(d);
        self.id = id.to_string();
        self.me = me.to_string();
        self.fetch(ctx);
    }

    fn fetch(&mut self, ctx: &egui::Context) {
        self.users = None;
        self.loaded = None;
        let me = self.me.clone();
        let me2 = me.clone();
        call(&self.inbox, ctx, "GET", api(&format!("api/files/{}/sharing", self.id)), None, move |v| {
            Reply::Loaded(ShareLoaded::from_reply(&v, &me, &origin(), false))
        });
        call(&self.inbox, ctx, "GET", api("api/users"), None, move |v| {
            Reply::Users(
                v.as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| share_person(&json!({"role": null, "username": p["username"], "name": p["name"], "colour": p["colour"]}), &me2))
                    .collect(),
            )
        });
    }

    /// Every frame: the server's replies.
    pub fn logic(&mut self, ctx: &egui::Context) {
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            match r {
                Reply::Loaded(l) => self.loaded = Some(l),
                Reply::Users(u) => self.users = Some(u),
                Reply::Saved => {
                    if let Some(mut d) = self.dialog.take() {
                        let public = d.extras_undo();
                        let (words, undo) = d.saved();
                        // Undo is quiet: re-adding someone must not tell them "shared with you" again.
                        self.undo = undo.to_body(public, true);
                        let words = if words.is_empty() { "Sharing saved".to_string() } else { words };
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
            let l = self.loaded.take().unwrap_or_default();
            d.load(l.people, users, l.link, l.you);
            d.load_extras(l.public);
        }
    }

    /// Card 355 S6b: the share notice. Every frame, after [`Share::ui`] drew the message bar;
    /// `on_server`: a signed-in server document is open.
    pub fn notices(&mut self, ctx: &egui::Context, on_server: bool) {
        use starbase_design::ui::share_notice_editor::{Done, open_tab, page_root};
        let send = |method: &'static str, route: &str, body: Option<Vec<u8>>, done: Done| {
            let (url, ctx) = (api(route), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                done(fetch(method, &url, None, body.as_deref()).await.ok().map(|(s, _, b)| (s, b)));
                ctx.request_repaint();
            });
        };
        self.notices.frame(ctx, on_server, &page_root(), &send, &open_tab);
    }

    /// The share notice's state for the test hook.
    pub fn notice_state(&self) -> Json {
        self.notices.snapshot()
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        self.logic(ctx);
        let look = crate::dialog_kit::look();
        let bar = starbase_design::ui::message_bar::show_editor(ctx);
        if let Some(b) = bar.action {
            crate::shell::target(ctx, "share: undo", b);
        }
        if starbase_design::ui::message_bar::take_action(ctx, BAR)
            && let Some(b) = self.undo.take()
        {
            call(&self.inbox, ctx, "POST", api(&format!("api/files/{}/sharing", self.id)), Some(b), |_| Reply::Undone);
        }
        let Some(d) = self.dialog.as_mut() else { return };
        self.out = d.show(ctx, look, "starslides_share");
        let o = &self.out;
        for (name, rect) in [
            ("share: dialog", o.dialog),
            ("share: search", o.search),
            ("share: general", o.general),
            ("share: link settings", o.link_settings),
            ("share: copy link", o.copy),
            ("public:on", o.extras.public_switch),
            ("public:expires", o.extras.expires),
            ("public:password", o.extras.password),
            ("public:remove_password", o.extras.remove_password),
            ("public:view_only", o.extras.view_only),
            ("Copy public link", o.extras.copy_public),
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
                *d = ShareDialog::new(Kind::Slides, &name);
                d.link_url = link_url(&self.id);
                retry = true;
            }
            Some(ShareEvent::CopyLink) => {
                let ok = copy_text(&d.link_url);
                d.copied(ok, ctx.input(|i| i.time));
            }
            Some(save @ ShareEvent::Save { .. }) => {
                if let Some(b) = save.to_body(d.public_change(), false) {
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
/// It is newer than what was copied on a slide, so the next paste is this text (card 430).
fn copy_text(text: &str) -> bool {
    use wasm_bindgen::JsCast as _;
    let Some(w) = web_sys::window() else { return false };
    let nav = w.navigator();
    let has_api = js_sys::Reflect::get(&nav, &"clipboard".into()).is_ok_and(|c| !c.is_undefined() && !c.is_null());
    if has_api {
        let _ = nav.clipboard().write_text(text);
        starbase_clipboard::forget();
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
    if done {
        starbase_clipboard::forget();
    }
    done
}
