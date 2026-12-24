//! The Share window for Sheets and Drive (and Notes, Kanban: the same Drive item path), card 159
//! step B: the shared window from the design crate (`ui::share_dialog`, the one Docs uses), with
//! the owner-only Public link (`ui::share_public`). This file
//! only fetches, saves and copies; the window itself is shared.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::{Value as Json, json};
use starbase_design::ui::share_answers::{ShareAnswer, ShareOpening, ShareUndo};
use starbase_design::ui::share_dialog::{Kind, ShareEvent, ShareOut};
use starbase_design::ui::share_wire::{ShareLoaded, share_person};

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

#[derive(Default)]
pub struct Share {
    inbox: Rc<RefCell<Vec<ShareAnswer>>>,
    /// The window and whose answers it takes.
    open: ShareOpening,
    /// What the message bar's Undo does.
    undo: Option<ShareUndo>,
    out: ShareOut,
    /// Share was pressed on a spreadsheet not saved yet: it is being saved, and the dialog opens
    /// once it is on the server.
    pending: bool,
    /// Card 355 S6b: "Ada shared Budget.xlsx with you" in the editor, asked for once on load.
    notices: starbase_design::ui::share_notice_editor::EditorNotices,
}

fn call(
    inbox: &Rc<RefCell<Vec<ShareAnswer>>>,
    ctx: &egui::Context,
    method: Method,
    url: String,
    body: Option<Json>,
    then: impl FnOnce(Result<Json, String>) -> ShareAnswer + 'static,
) {
    let (inbox, ctx) = (inbox.clone(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let reply = match fetch(method, &url, body.map(|b| serde_json::to_vec(&b).unwrap_or_default()), None).await {
            Ok((s, _, bytes)) => {
                let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
                if s < 400 { Ok(v) } else { Err(crate::home::said(&v, s)) }
            }
            Err(e) => Err(e),
        };
        inbox.borrow_mut().push(then(reply));
        ctx.request_repaint();
    });
}

fn origin() -> String {
    web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default()
}

/// The address people open an item with: this page's own, with `page` ("?file=…") behind it.
fn link_url(page: &str) -> String {
    let base = web_sys::window().and_then(|w| w.location().href().ok()).unwrap_or_default();
    format!("{}{page}", base.split(['?', '#']).next().unwrap_or(""))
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
                Some((url, page, name.clone(), kind))
            }
            (None, Some((_, id))) if asked => Some((
                format!("api/files/{id}/sharing"),
                format!("?file={id}"),
                app.session.active().map(|d| d.title.clone()).unwrap_or_default(),
                Kind::Sheet,
            )),
            _ => None,
        };
        if let Some((url, page, name, kind)) = target {
            self.open.open(&url, kind, &name, &link_url(&page));
            self.fetch(ctx);
        }
        for r in std::mem::take(&mut *self.inbox.borrow_mut()) {
            if matches!(r, ShareAnswer::Saved(_) | ShareAnswer::Undone(_)) {
                ctx.data_mut(|m| m.insert_temp(egui::Id::unique(SAVED), true));
            }
            if let Some(say) = self.open.take(r) {
                starbase_design::ui::message_bar::say(ctx, BAR, &say.words, say.undo.is_some().then_some("Undo"));
                self.undo = say.undo;
            }
        }
    }

    /// Asks who has the item in the window, and for every account.
    fn fetch(&self, ctx: &egui::Context) {
        let me = crate::account::me().map(|m| m.username).unwrap_or_default();
        let me2 = me.clone();
        let (no, url) = self.open.asked();
        let folder = url.contains("/folders/");
        call(&self.inbox, ctx, Method::Get, url.to_string(), None, move |r| match r {
            Ok(v) => ShareAnswer::Read(no, ShareLoaded::from_reply(&v, &me, &origin(), folder)),
            Err(e) => ShareAnswer::NotRead(no, e),
        });
        call(&self.inbox, ctx, Method::Get, "api/users".into(), None, move |r| match r {
            Ok(v) => ShareAnswer::Accounts(
                no,
                v.as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| share_person(&json!({"role": null, "username": p["username"], "name": p["name"], "colour": p["colour"]}), &me2))
                    .collect(),
            ),
            Err(e) => ShareAnswer::NotRead(no, e),
        });
    }

    /// For the test hook: what the window shows.
    pub fn state(&self) -> Json {
        let Some(d) = &self.open.dialog else { return Json::Null };
        json!({
            "name": d.name, "loaded": d.loaded, "busy": d.busy, "error": d.error, "discard": d.discard,
            "kind": format!("{:?}", d.kind), "you": d.you.word(), "summary": d.summary(), "status": d.status().text,
            "general": starbase_design::ui::share_dialog::link_word(d.link),
            "public": d.public.as_ref().map(|p| json!({"on": p.now.on, "expires": p.now.expires, "no_download": p.now.no_download, "has_password": p.start.has_password, "url": p.now.url})),
            "rows": self.out.rows.iter().map(|(u, _, _)| json!({"user": u, "ticked": d.ticked(u), "role": starbase_design::ui::share_dialog::role_word(d.shown_role(u))})).collect::<Vec<_>>(),
        })
    }

    /// Card 355 S6b: the share notice in the editor. Every frame, after [`Share::ui`] drew the
    /// message bar; `on_server`: signed in.
    pub fn notices(&mut self, ctx: &egui::Context, on_server: bool) {
        use starbase_design::ui::share_notice_editor::{Done, open_tab, page_root};
        let send = |method: &'static str, route: &str, body: Option<Vec<u8>>, done: Done| {
            let (route, ctx) = (route.to_string(), ctx.clone());
            let method = if method == "DELETE" { Method::Delete } else { Method::Get };
            wasm_bindgen_futures::spawn_local(async move {
                done(fetch(method, &route, body, None).await.ok().map(|(s, _, b)| (s, b)));
                ctx.request_repaint();
            });
        };
        self.notices.frame(ctx, on_server, &page_root(), &send, &open_tab);
    }

    /// The share notice's state for the test hook ("shareNotice").
    pub fn notice_state(&self) -> Json {
        self.notices.snapshot()
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        house::show_toast(ctx);
        if starbase_design::ui::message_bar::take_action(ctx, BAR)
            && let Some(ShareUndo { url, name, body }) = self.undo.take()
        {
            call(&self.inbox, ctx, Method::Post, url, Some(body), |r| match r {
                Ok(_) => ShareAnswer::Undone(name),
                Err(e) => ShareAnswer::NotUndone(name, e),
            });
        }
        let Some(d) = self.open.dialog.as_mut() else { return };
        self.out = d.show(ctx, crate::theme::look(), "starsheets_share");
        let o = &self.out;
        let x = &o.extras;
        for (name, rect) in [
            ("share:dialog", o.dialog),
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
            ("public:on", x.public_switch),
            ("public:expires", x.expires),
            ("public:password", x.password),
            ("public:remove_password", x.remove_password),
            ("public:view_only", x.view_only),
            ("Copy public link", x.copy_public),
        ] {
            if let Some(r) = rect {
                house::target(ctx, name, r);
            }
        }
        for (words, r) in o.copy_says.iter().chain(&x.copy_says) {
            house::target(ctx, words, *r);
        }
        for (u, tick, menu) in &o.rows {
            house::target(ctx, &format!("share: add {u}"), *tick);
            house::target(ctx, &format!("share: role {u}"), *menu);
        }
        for (u, w, r) in &o.options {
            house::target(ctx, &format!("share: option {u} {w}"), *r);
        }
        for (w, r) in &o.general_options {
            house::target(ctx, &format!("share: general {w}"), *r);
        }
        match o.event.clone() {
            Some(ShareEvent::Close) => self.open.dialog = None,
            Some(ShareEvent::Retry) => {
                self.open.again();
                self.fetch(ctx);
            }
            Some(ShareEvent::CopyLink) => {
                starbase_design::copy_out::button(ctx, "link", &d.link_url);
            }
            Some(save @ ShareEvent::Save { .. }) => {
                if let Some((sent, body)) = self.open.save(&save) {
                    call(&self.inbox, ctx, Method::Post, sent.url.clone(), Some(body), |r| match r {
                        Ok(_) => ShareAnswer::Saved(sent),
                        Err(e) => ShareAnswer::NotSaved(sent, e),
                    });
                }
            }
            None => {}
        }
    }
}
