//! The Share window for Sheets and Drive (and Notes, Kanban: the same Drive item path), card 159
//! step B: the shared window from the design crate (`ui::share_dialog`, the one Docs uses), with
//! the owner-only Public link and "Remove location when sharing" (`ui::share_public`). This file
//! only fetches, saves and copies; the window itself is shared.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::{Map, Value as Json, json};
use starbase_design::Role;
use starbase_design::ui::share_dialog::{Kind, ShareDialog, ShareEvent, ShareOut, SharePerson};
use starbase_design::ui::share_public::{PublicLink, PublicSave};

use crate::files::{Method, fetch};
use crate::house;

/// Asks for the Share dialog (the Share button sets it in egui memory).
pub const REQUEST: &str = "starsheets_share_request";
/// Set when the Share dialog saved a change: the home screen lists again (its "Sharing" view and
/// the shared marks then show the change at once).
pub const SAVED: &str = "starsheets_share_saved";
/// Asks for the Share dialog for something on the home screen: (sharing url, page link, name).
const ITEM_REQUEST: &str = "starsheets_share_item";
/// The message bar owner for "Shared with … · Undo".
const BAR: &str = "starsheets-share";

/// Opens the Share dialog for a file (by id) or a folder (by path) from the home screen.
/// `link_dir`: what a folder's link names it by (card 252: its id and own name, never its path;
/// `Home::folder_link`); unused for a file.
pub fn share_item(ctx: &egui::Context, folder: bool, key: &str, link_dir: &str, name: &str) {
    let (url, link) = if folder {
        (format!("api/folders/sharing?path={}", crate::files::enc(key)), format!("?dir={}", crate::files::enc(link_dir)))
    } else {
        (format!("api/files/{key}/sharing"), format!("?file={key}"))
    };
    ctx.data_mut(|m| m.insert_temp(egui::Id::unique(ITEM_REQUEST), (url, link, name.to_string())));
}

thread_local! {
    /// Whether the open file can be shared (signed in, and it's on the server).
    static SHAREABLE: Cell<bool> = const { Cell::new(false) };
}

pub fn can_share() -> bool {
    SHAREABLE.with(Cell::get)
}

struct Loaded {
    people: Vec<SharePerson>,
    link: Option<Role>,
    you: Role,
    keep_location: bool,
    public: Option<PublicLink>,
}

enum Reply {
    Loaded(Loaded),
    Users(Vec<SharePerson>),
    Saved,
    Undone,
    Error(String),
}

#[derive(Default)]
pub struct Share {
    inbox: Rc<RefCell<Vec<Reply>>>,
    /// Where its sharing is read and saved, and the link people are given ("?file=…").
    url: String,
    page: String,
    kind: Option<Kind>,
    /// A Drive item whose photos may carry a location (folders and images).
    location: bool,
    dialog: Option<ShareDialog>,
    users: Option<Vec<SharePerson>>,
    loaded: Option<Loaded>,
    undo: Option<Json>,
    undo_url: String,
    out: ShareOut,
    /// Share was pressed on a spreadsheet not saved yet: it is being saved, and the dialog opens
    /// once it is on the server.
    pending: bool,
}

fn call(
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: Method,
    url: String,
    body: Option<Json>,
    then: impl FnOnce(Json) -> Reply + 'static,
) {
    let (inbox, ctx) = (inbox.clone(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let reply = match fetch(method, &url, body.map(|b| serde_json::to_vec(&b).unwrap_or_default()), None).await {
            Ok((s, _, bytes)) => {
                let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
                if s < 400 { then(v) } else { Reply::Error(crate::home::said(&v, s)) }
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

fn public_url(token: &str) -> String {
    if token.is_empty() {
        return String::new();
    }
    let origin = web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default();
    format!("{origin}/api/public/{token}")
}

fn loaded(v: Json, me: &str, folder: bool) -> Reply {
    let p = &v["public"];
    Reply::Loaded(Loaded {
        people: v["people"].as_array().into_iter().flatten().map(|x| person(x, me)).collect(),
        link: v["link"].as_str().and_then(Role::parse),
        you: Role::or_viewer(v["you"].as_str()),
        keep_location: v["keep_location"].as_bool().unwrap_or(false),
        public: (!folder).then(|| PublicLink {
            on: p["on"].as_bool().unwrap_or(false),
            expires: p["expires"].as_str().unwrap_or("").into(),
            no_download: p["no_download"].as_bool().unwrap_or(false),
            has_password: p["has_password"].as_bool().unwrap_or(false),
            url: public_url(p["token"].as_str().unwrap_or("")),
        }),
    })
}

/// The POST body: only what changed (the server keeps the rest, card 159 step A0).
fn body(e: &ShareEvent, public: Option<PublicSave>, keep_location: Option<bool>) -> Option<Json> {
    let ShareEvent::Save { people, link } = e else { return None };
    let mut map = Map::new();
    for (u, w) in people {
        map.insert(u.clone(), json!(w));
    }
    let mut b = json!({ "people": map });
    if let Some(l) = link {
        b["link"] = json!(l);
    }
    if let Some(k) = keep_location {
        b["keep_location"] = json!(k);
    }
    if let Some(p) = public {
        let mut o = json!({ "on": p.on, "expires": p.expires, "no_download": p.no_download });
        if let Some(pw) = p.password {
            o["password"] = json!(pw);
        }
        b["public"] = o;
    }
    Some(b)
}

fn is_image(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".heic", ".heif", ".webp", ".tif", ".tiff", ".gif", ".avif"].iter().any(|e| n.ends_with(e))
}

impl Share {
    pub fn logic(&mut self, app: &gridcraft_ui_egui::SheetApp, ctx: &egui::Context, files: &crate::files::Files) {
        let file = files.linked().filter(|(doc, _)| app.session.active().is_some_and(|d| d.uid == *doc));
        // Signed in is enough: a spreadsheet not saved yet (even an empty one) is saved first.
        let signed_in = crate::account::me().is_some();
        SHAREABLE.with(|s| s.set(signed_in && app.session.active().is_some()));
        let item = ctx.data_mut(|m| m.remove_temp::<(String, String, String)>(egui::Id::unique(ITEM_REQUEST)));
        let mut asked = ctx.data_mut(|m| m.remove_temp::<()>(egui::Id::unique(REQUEST))).is_some();
        if asked && file.is_none() && signed_in {
            self.pending = true;
            ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::files::SAVE_NOW), ()));
        }
        if self.pending && file.is_some() {
            self.pending = false;
            asked = true;
        }
        if !signed_in {
            self.pending = false;
        }
        let target = match (item, file) {
            (Some((url, page, name)), _) => {
                let folder = url.contains("/folders/");
                let kind = if folder { Kind::Folder } else { Kind::File };
                Some((url, page, name.clone(), kind, folder || is_image(&name)))
            }
            (None, Some((_, id))) if asked => Some((
                format!("api/files/{id}/sharing"),
                format!("?file={id}"),
                app.session.active().map(|d| d.title.clone()).unwrap_or_default(),
                Kind::Sheet,
                false,
            )),
            _ => None,
        };
        if let Some((url, page, name, kind, location)) = target {
            self.url = url;
            self.page = page;
            self.kind = Some(kind);
            self.location = location;
            let mut d = ShareDialog::new(kind, &name);
            d.link_url = self.link_url();
            self.dialog = Some(d);
            self.fetch(ctx);
        }
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            match r {
                Reply::Loaded(l) => self.loaded = Some(l),
                Reply::Users(u) => self.users = Some(u),
                Reply::Saved => {
                    ctx.data_mut(|m| m.insert_temp(egui::Id::unique(SAVED), true));
                    if let Some(mut d) = self.dialog.take() {
                        let (public, keep) = d.extras_undo();
                        let (words, undo) = d.saved();
                        self.undo = body(&undo, public, keep);
                        self.undo_url = self.url.clone();
                        let words = if words.is_empty() { "Sharing saved".to_string() } else { words };
                        starbase_design::ui::message_bar::say(ctx, BAR, &words, Some("Undo"));
                    }
                }
                Reply::Undone => {
                    ctx.data_mut(|m| m.insert_temp(egui::Id::unique(SAVED), true));
                    starbase_design::ui::message_bar::say(ctx, BAR, "Sharing restored", None);
                }
                Reply::Error(e) => match self.dialog.as_mut() {
                    Some(d) => d.failed(&e),
                    None => starbase_design::ui::message_bar::say(ctx, BAR, &e, None),
                },
            }
        }
        if let Some(d) = self.dialog.as_mut()
            && !d.loaded
            && self.users.is_some()
            && self.loaded.is_some()
            && let (Some(users), Some(l)) = (self.users.clone(), self.loaded.take())
        {
            d.load(l.people, users, l.link, l.you);
            d.load_extras(l.public, self.location.then_some(l.keep_location));
        }
    }

    fn fetch(&mut self, ctx: &egui::Context) {
        self.users = None;
        self.loaded = None;
        let me = crate::account::me().map(|m| m.username).unwrap_or_default();
        let me2 = me.clone();
        let folder = self.kind == Some(Kind::Folder);
        call(&self.inbox, ctx, Method::Get, self.url.clone(), None, move |v| loaded(v, &me, folder));
        call(&self.inbox, ctx, Method::Get, "api/users".into(), None, move |v| {
            Reply::Users(
                v.as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| person(&json!({"role": null, "username": p["username"], "name": p["name"], "colour": p["colour"]}), &me2))
                    .collect(),
            )
        });
    }

    fn link_url(&self) -> String {
        let base = web_sys::window().and_then(|w| w.location().href().ok()).unwrap_or_default();
        let base = base.split(['?', '#']).next().unwrap_or("").to_string();
        format!("{base}{}", self.page)
    }

    /// For the test hook: what the window shows.
    pub fn state(&self) -> Json {
        let Some(d) = &self.dialog else { return Json::Null };
        json!({
            "loaded": d.loaded, "busy": d.busy, "error": d.error, "discard": d.discard,
            "kind": format!("{:?}", d.kind), "you": d.you.word(), "summary": d.summary(),
            "general": starbase_design::ui::share_dialog::link_word(d.link),
            "public": d.public.as_ref().map(|p| json!({"on": p.now.on, "expires": p.now.expires, "no_download": p.now.no_download, "has_password": p.start.has_password, "url": p.now.url})),
            "removeLocation": d.location.map(|(_, now)| now),
            "rows": self.out.rows.iter().map(|(u, _, _)| json!({"user": u, "ticked": d.ticked(u), "role": starbase_design::ui::share_dialog::role_word(d.shown_role(u))})).collect::<Vec<_>>(),
        })
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        house::show_toast(ctx);
        if starbase_design::ui::message_bar::take_action(ctx, BAR)
            && let Some(b) = self.undo.take()
        {
            call(&self.inbox, ctx, Method::Post, self.undo_url.clone(), Some(b), |_| Reply::Undone);
        }
        let link = self.link_url();
        let Some(d) = self.dialog.as_mut() else { return };
        self.out = d.show(ctx, crate::theme::look(), "starsheets_share");
        let o = &self.out;
        let x = &o.extras;
        for (name, rect) in [
            ("share:dialog", o.dialog),
            ("share: search", o.search),
            ("share: selected", o.selected_chip),
            ("share: general", o.general),
            ("share: link settings", o.link_settings),
            ("share: copy link", o.copy),
            ("share: footer note", o.note),
            ("share: cancel", o.buttons.first().copied().filter(|_| o.buttons.len() == 2)),
            ("share: close", o.buttons.first().copied().filter(|_| !d.loaded)),
            ("share: done", o.buttons.get(1).copied().filter(|_| d.loaded)),
            ("share: keep editing", o.discard.first().copied()),
            ("share: discard", o.discard.get(1).copied()),
            ("public:on", x.public_switch),
            ("public:expires", x.expires),
            ("public:password", x.password),
            ("public:remove_password", x.remove_password),
            ("public:view_only", x.view_only),
            ("Copy public link", x.copy_public),
            ("share: location", x.location),
        ] {
            if let Some(r) = rect {
                house::target(ctx, name, r);
            }
        }
        for (u, tick, menu) in &o.rows {
            house::target(ctx, &format!("share: tick {u}"), *tick);
            house::target(ctx, &format!("share: role {u}"), *menu);
        }
        for (u, w, r) in &o.options {
            house::target(ctx, &format!("share: option {u} {w}"), *r);
        }
        for (w, r) in &o.general_options {
            house::target(ctx, &format!("share: general {w}"), *r);
        }
        let mut retry = false;
        match o.event.clone() {
            Some(ShareEvent::Close) => {
                self.dialog = None;
                return;
            }
            Some(ShareEvent::Retry) => retry = true,
            Some(ShareEvent::CopyLink) => {
                ctx.copy_text(d.link_url.clone());
                d.copied(true, ctx.input(|i| i.time));
            }
            Some(save @ ShareEvent::Save { .. }) => {
                if let Some(b) = body(&save, d.public_change(), d.keep_location_change()) {
                    call(&self.inbox, ctx, Method::Post, self.url.clone(), Some(b), |_| Reply::Saved);
                }
            }
            None => {}
        }
        if retry {
            if let Some(k) = self.kind {
                let name = d.name.clone();
                *d = ShareDialog::new(k, &name);
                d.link_url = link;
            }
            self.fetch(ctx);
        }
    }
}
