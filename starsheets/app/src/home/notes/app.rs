//! The Notes app shell: which notebook is open (and the address bar that names it), loading and
//! saving the whole file through Drive with a version check, the header, and the hooks in `Home`.

use egui::Ui;

use super::{
    book::{self, Notebook, State, View},
    keep_copy::{Ask, Call},
    state::*,
};
use crate::{
    files::{Method, enc, fetch_with_timeout},
    home::{
        Home, appurl,
        header::{self, Workspace},
    },
    house, theme,
};

/// The browser remembers the notebook used last, so "Notes" in the app switcher opens straight into it.
const LAST_KEY: &str = "starbase_notes_last";

/// How long (ms) the list of notebooks may take: the server reads every notebook for it.
const LIST_MS: i32 = 60_000;

fn browser_store() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

fn last_used() -> Option<String> {
    browser_store()?.get_item(LAST_KEY).ok()?.filter(|id| !id.is_empty())
}

fn remember(id: &str) {
    if let Some(store) = browser_store() {
        let _ = store.set_item(LAST_KEY, id);
    }
}

/// The notebook named in the address bar (`?notes=<id>`), so a reload, a pasted link and the Back
/// button reopen it. `?notes=rich` is not a notebook: it is Kanban's rich-notes switch (card 171
/// slice 2, on for everyone since slice 4), and treating it as one made the board view drop it from the address.
fn query_notes() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get("notes").filter(|s| !s.is_empty() && s != "rich")
}

/// Puts `?notes=<id>` (or nothing) in the address bar without reloading. `push` adds a history
/// entry, so Back returns to where the notebook was opened from: every way of opening one pushes.
fn set_notes_url(id: Option<&str>, push: bool) {
    let Some(w) = web_sys::window() else { return };
    if query_notes().as_deref() == id {
        return;
    }
    let path = w.location().pathname().unwrap_or_else(|_| "/".into());
    // Keep every other query parameter (e.g. the test hook's `test`); only `notes` changes.
    let search = w.location().search().unwrap_or_default();
    let Ok(params) = web_sys::UrlSearchParams::new_with_str(&search) else { return };
    match id {
        Some(id) => params.set("notes", id),
        None => params.delete("notes"),
    }
    let query = String::from(params.to_string());
    let url = if query.is_empty() { path } else { format!("{path}?{query}") };
    if let Ok(h) = w.history() {
        let null = wasm_bindgen::JsValue::NULL;
        let _ = if push { h.push_state_with_url(&null, "", Some(&url)) } else { h.replace_state_with_url(&null, "", Some(&url)) };
    }
}

/// The address names notebook `id`, in Notes.
fn address_is_here(id: &str) -> bool {
    query_notes().as_deref() == Some(id) && appurl::app_or_drive(&appurl::current_search()) == Workspace::Notes.slug()
}

thread_local! {
    static POPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The tab was shown again: the notebook may have changed meanwhile (card 700).
    static SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Listens for Back/Forward once; `Home::follow_notes_history` then shows what the address names.
fn listen_for_history(ctx: &egui::Context) {
    use wasm_bindgen::JsCast;
    let Some(w) = web_sys::window() else { return };
    let wake = ctx.clone();
    let on_show = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || {
        let state = web_sys::window().and_then(|w| w.document()).and_then(|d| js_sys::Reflect::get(&d, &"visibilityState".into()).ok());
        if state.and_then(|s| s.as_string()).is_none_or(|s| s == "visible") {
            SHOWN.with(|s| s.set(true));
        }
        // Hidden: what is typed is saved now (`unseen_step`).
        wake.request_repaint();
    });
    if let Some(d) = w.document() {
        let _ = d.add_event_listener_with_callback("visibilitychange", on_show.as_ref().unchecked_ref());
    }
    on_show.forget();
    let ctx = ctx.clone();
    let on_pop = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
        POPPED.with(|p| p.set(true));
        ctx.request_repaint();
    });
    let _ = w.add_event_listener_with_callback("popstate", on_pop.as_ref().unchecked_ref());
    on_pop.forget();
}

impl Notes {
    fn request(
        &mut self,
        ctx: &egui::Context,
        method: Method,
        url: String,
        bytes: Option<Vec<u8>>,
        version: Option<String>,
        finish: impl FnOnce(web_sys::Headers, Vec<u8>) -> Result<Response, String> + 'static,
    ) {
        self.pending = true;
        self.error = None;
        let (inbox, ctx, from) = (self.inbox.clone(), ctx.clone(), self.id.clone());
        let saves = method == Method::Put;
        let opening = std::rc::Rc::downgrade(&self.opening);
        // A save that hangs must not hold back the ones after it.
        let limit = saves.then(|| time_for(bytes.as_ref().map_or(0, Vec::len), self.tries));
        wasm_bindgen_futures::spawn_local(async move {
            let response = match fetch_with_timeout(method, &url, bytes, version, limit).await {
                Ok((200 | 201, headers, bytes)) => finish(headers, bytes),
                // Changed since: by somebody else, or by this page when only the answer was lost.
                Ok((409, _, _)) if saves => Ok(Self::as_it_is(&url, limit).await),
                Ok((status, _, bytes)) => Ok(Self::refused(status, &bytes, saves)),
                Err(error) if saves => Ok(Response::Unreached(error)),
                Err(error) => Err(error),
            };
            if opening.strong_count() == 0 {
                return; // left meanwhile
            }
            inbox.borrow_mut().push_back((from, response.unwrap_or_else(|error| Response::Failed(error.into()))));
            ctx.request_repaint();
        });
    }

    fn refused(status: u16, bytes: &[u8], saves: bool) -> Response {
        if status == 401 {
            crate::account::ask_sign_in();
        }
        Response::refused(status, crate::home::said(&serde_json::from_slice(bytes).unwrap_or_default(), status), saves)
    }

    /// The tab was shown again: asks whether the notebook changed. The server sends it only if it did, and no answer is
    /// nothing to tell: the next save would.
    fn look_again(&mut self, ctx: &egui::Context) {
        self.look |= SHOWN.with(|s| s.take());
        let now = ctx.input(|i| i.time);
        let goes = self.looks_now(now);
        if let Some(at) = self.look_at {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.05)));
        }
        if !goes {
            return;
        }
        let (inbox, ctx, from, asked) = (self.inbox.clone(), ctx.clone(), self.id.clone(), self.version.clone());
        let opening = std::rc::Rc::downgrade(&self.opening);
        let limit = Some(time_for(self.known.last().map_or(0, |k| k.0.len()), 0));
        let url = format!("api/notes/{}?since={}", enc(&from), enc(&asked));
        wasm_bindgen_futures::spawn_local(async move {
            let answer = match fetch_with_timeout(Method::Get, &url, None, None, limit).await {
                Ok((200, headers, bytes)) => {
                    let (bytes, version) = headers.get("ETag").ok().flatten().map_or_else(Default::default, |v| (bytes, v.trim_matches('"').into()));
                    Response::Seen { bytes, version, asked }
                }
                Ok((status, _, _)) if !super::state::no_answer(status) => Response::Seen { bytes: vec![], version: String::new(), asked },
                _ => Response::NotSeen,
            };
            if opening.strong_count() == 0 {
                return; // left meanwhile
            }
            inbox.borrow_mut().push_back((from, answer));
            ctx.request_repaint();
        });
    }

    /// The notebook as the server has it now.
    async fn as_it_is(url: &str, limit: Option<i32>) -> Response {
        match fetch_with_timeout(Method::Get, url, None, None, limit).await {
            Ok((200, headers, bytes)) => match headers.get("ETag").ok().flatten() {
                Some(version) => Response::Newer(bytes, version.trim_matches('"').into()),
                None => Response::Failed(super::state::CHANGED_ELSEWHERE.into()),
            },
            Ok((status, _, bytes)) => Self::refused(status, &bytes, true),
            Err(error) => Response::Unreached(error),
        }
    }

    fn accept_reply(&mut self) {
        // Several calls can be in flight at once: keep every answer, in the order they arrived.
        let answers: Vec<(String, Response)> = self.inbox.borrow_mut().drain(..).collect();
        if let Some(id) = self.take_answers(answers) {
            remember(&id);
        }
    }

    /// The screen for notebook `row`, taking over what belongs to Notes as a whole from `old`.
    fn open(ctx: &egui::Context, row: &ShelfRow, old: &mut Notes) -> Self {
        let mut app = old.next_book(row);
        app.request(ctx, Method::Get, format!("api/notes/{}", enc(&row.id)), None, None, |headers, bytes| {
            let version = headers.get("ETag").ok().flatten().ok_or("The notebook version is unavailable.")?;
            Ok(Response::Opened(Notebook::parse(&bytes)?, version.trim_matches('"').into()))
        });
        app
    }

    /// An `api/notes` call whose answer (any status) goes to [`Notes::reply`] as `what`.
    fn call(&mut self, ctx: &egui::Context, what: &'static str, method: Method, url: String, body: Option<serde_json::Value>) {
        let (inbox, ctx, from) = (self.inbox.clone(), ctx.clone(), self.id.clone());
        let opening = std::rc::Rc::downgrade(&self.opening);
        let bytes = body.map(|b| b.to_string().into_bytes());
        wasm_bindgen_futures::spawn_local(async move {
            // "Opening your notebook…" waits for the list, "Deleting the notebook…" for the delete: they must end (card 700).
            let limit = match what {
                "item" => Some(time_for(0, 0)),
                "list" | "delete" => Some(LIST_MS),
                _ => None,
            };
            let answer = fetch_with_timeout(method, &url, bytes, None, limit).await.map(|(status, _, bytes)| (status, bytes));
            let response = answered(what, answer);
            if what == "item" && opening.strong_count() == 0 {
                return; // left meanwhile
            }
            inbox.borrow_mut().push_back((from, response));
            ctx.request_repaint();
        });
    }

    /// Sends what the screens asked for (`todo`): one frame's worth.
    fn send_todo(&mut self, ctx: &egui::Context) {
        use super::state::Todo;
        for item in std::mem::take(&mut self.todo) {
            let book = |id: &str| format!("api/notes/{}", enc(id));
            match item {
                Todo::List => self.call(ctx, "list", Method::Get, "api/notes".into(), None),
                Todo::BinList => self.call(ctx, "bin", Method::Get, "api/notes/bin".into(), None),
                Todo::Open(id) => {
                    let Some(row) = self.shelf.row(&id).cloned() else { continue };
                    self.pending_open = Some(row);
                }
                Todo::Create(name, request) => {
                    self.call(ctx, "create", Method::Post, "api/notes".into(), Some(serde_json::json!({ "name": name, "request": request })));
                }
                Todo::Rename(id, name) => {
                    self.call(ctx, "rename", Method::Post, format!("{}/rename", book(&id)), Some(serde_json::json!({ "name": name })))
                }
                Todo::Delete(id) => self.call(ctx, "delete", Method::Delete, book(&id), None),
                Todo::Restore(key) => {
                    self.call(ctx, "restore", Method::Post, format!("api/notes/bin/{}/restore", enc(&key)), Some(serde_json::json!({})))
                }
                Todo::Forever(ticket) => self.call(ctx, "forever", Method::Delete, super::state::empty_bin_url(&[ticket]), None),
                Todo::EmptyBin(keys) => self.call(ctx, "forever", Method::Delete, super::state::empty_bin_url(&keys), None),
                Todo::ShareLoad(id) => {
                    self.call(ctx, "share", Method::Get, format!("{}/share", book(&id)), None);
                    self.call(ctx, "users", Method::Get, "api/users".into(), None);
                }
                Todo::ShareSave(id, people) => {
                    let people: serde_json::Map<String, serde_json::Value> = people.into_iter().map(|(u, w)| (u, serde_json::json!(w))).collect();
                    self.call(ctx, "shared", Method::Put, format!("{}/share", book(&id)), Some(serde_json::json!({ "people": people })));
                }
            }
        }
    }

    /// A call for "Save my text as a copy" (card 680). Not [`Self::request`]: this is about another notebook than the open one.
    fn ask_for_copy(&self, ctx: &egui::Context, ask: Ask) {
        let (inbox, ctx, from) = (self.inbox.clone(), ctx.clone(), self.id.clone());
        let opening = std::rc::Rc::downgrade(&self.opening);
        let book = |id: &str| format!("api/notes/{}", enc(id));
        // The page is closed to typing until the answer, so each call must end.
        let (method, url, body, version, limit) = match ask.call.clone() {
            Call::List => (Method::Get, "api/notes".into(), None, None, LIST_MS),
            Call::Create { name, request } => (
                Method::Post,
                "api/notes".into(),
                Some(serde_json::json!({ "name": name, "request": request }).to_string().into_bytes()),
                None,
                LIST_MS,
            ),
            Call::Read(id) => (Method::Get, book(&id), None, None, LIST_MS),
            Call::Save { id, version, bytes } => {
                let limit = time_for(bytes.len(), 0);
                (Method::Put, book(&id), Some(bytes), Some(version), limit)
            }
        };
        wasm_bindgen_futures::spawn_local(async move {
            let answer = match fetch_with_timeout(method, &url, body, version, Some(limit)).await {
                Ok((status, headers, bytes)) => {
                    if status == 401 {
                        crate::account::ask_sign_in();
                    }
                    let version = headers.get("ETag").ok().flatten().unwrap_or_default();
                    ask.answer(status, version.trim_matches('"').into(), bytes)
                }
                Err(_) => ask.answer(0, String::new(), vec![]),
            };
            if opening.strong_count() == 0 {
                return; // left meanwhile
            }
            inbox.borrow_mut().push_back((from, answer));
            ctx.request_repaint();
        });
    }

    fn get_string(value: &serde_json::Value, key: &str) -> Result<String, String> {
        value[key].as_str().filter(|s| !s.is_empty()).map(str::to_string).ok_or_else(|| format!("Missing notebook {key}."))
    }

    /// Saves the whole file, naming the version it started from: if someone else saved first the
    /// server refuses (409) and nothing of theirs is overwritten.
    fn save(&mut self, ctx: &egui::Context, bytes: Vec<u8>) {
        self.request(ctx, Method::Put, format!("api/notes/{}", enc(&self.id)), Some(bytes), Some(self.version.clone()), |_, bytes| {
            let value = serde_json::from_slice(&bytes).map_err(|_| "Could not read the saved notebook version.")?;
            Ok(Response::Saved(Self::get_string(&value, "etag")?))
        });
    }

    /// The tab is hidden: no frame is drawn, but typing is saved and answers are taken.
    pub(in crate::home) fn unseen_step(&mut self, ctx: &egui::Context) {
        // egui's own time stands still meanwhile; this is the clock it is set from.
        let Some(now) = web_sys::window().and_then(|w| w.performance()).map(|p| p.now() / 1000.0) else { return };
        self.signed_in(crate::account::came_back());
        let answers: Vec<(String, Response)> = self.inbox.borrow_mut().drain(..).collect();
        let (op, save, opened) = self.unseen(ctx, answers, now);
        if let Some(id) = opened {
            remember(&id);
        }
        self.send(ctx, op, save, now);
    }

    fn send(&mut self, ctx: &egui::Context, op: Option<super::state::ItemOp>, save: Option<Vec<u8>>, now: f64) {
        if let Some(op) = op {
            let mut url = format!("api/notes/{}/items/{}/{}", enc(&self.id), enc(&op.note), op.what);
            if let Some(b) = &op.binned {
                url.push_str(&format!("?binned={}", enc(b)));
            }
            self.call(ctx, "item", Method::Post, url, None);
        }
        if let Some(bytes) = save {
            self.save(ctx, bytes);
        }
        if let Some(at) = self.again_at {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.05)));
        }
    }

    /// Returns where to go once the user leaves this notebook (after its last save).
    fn ui(&mut self, ui: &mut Ui, photos: bool, can_create: bool, books: &[BookRow]) -> Option<Leave> {
        let ctx = ui.ctx().clone();
        self.busy = self.hands_on(&ctx);
        self.accept_reply();
        self.send_todo(&ctx);
        self.look_again(&ctx);
        if self.book.is_some() {
            let id = self.id.clone();
            self.moving.tick(&ctx, &id);
        }
        if self.waits_for_sign_in {
            crate::account::wait_for_sign_in();
        }
        self.signed_in(crate::account::came_back());
        let mut exit = None;
        let w = ctx.content_rect().width();
        let narrow = w < crate::foldertree::DRAWER_BELOW;
        if !narrow {
            self.drawer = false;
        }
        egui::Panel::top("notes_header")
            .show_separator_line(false)
            .exact_size(crate::home::TOP)
            .frame(egui::Frame::NONE.fill(theme::page()).inner_margin(egui::Margin::symmetric(16, 0)))
            .show(ui, |ui| {
                // The same top bar as Drive, Photos and Kanban (card 125): logo and name, the
                // search pill from the content panel's left edge, the account picture.
                self.top = Some(header::app_bar(
                    ui,
                    self,
                    "notes",
                    |n, ui| {
                        if let Some(app) = header::workspace(ui, Workspace::Notes, photos, !n.pending) {
                            exit = Some(Leave::App(app));
                        }
                    },
                    |n, ui| {
                        if n.book.is_some() {
                            header::search(ui, &mut n.filter.search, "notes_search", "Search notes", "notes:search");
                        }
                    },
                    |_, ui| crate::account::me_ui(ui),
                ));
            });
        if (self.book.is_some() || self.shelf.reach != Reach::Loading) && !narrow {
            // The shared side menu's column: Drive's width, so the search pill lines up with the panel.
            let side = egui::Panel::left("notes_side")
                .show_separator_line(false)
                .exact_size(crate::foldertree::left_width(w))
                .resizable(false)
                .frame(egui::Frame::NONE.fill(theme::page()).inner_margin(egui::Margin { left: 12, right: 8, top: 8, bottom: 8 }))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("notes_side_scroll").auto_shrink([false, false]).show(ui, |ui| {
                        if let Some(next) = self.side(ui, books, can_create, false) {
                            exit = Some(next);
                        }
                    });
                });
            // The side menu's visible box: a row below it is reached by wheel-scrolling here.
            self.side_box = Some(side.response.rect);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::card()).corner_radius(16).inner_margin(egui::Margin::symmetric(24, 16)))
            .show(ui, |ui| {
                if let Some(next) = self.body(ui, books, can_create, narrow) {
                    exit = Some(next);
                }
            });
        self.edit_ui(&ctx);
        self.labels_ui(&ctx);
        self.new_book_ui(&ctx);
        let now = ctx.input(|i| i.time);
        self.write_open(now, Eyes::Here);
        if let Some(at) = self.editor.as_ref().and_then(|e| e.writes_at()).filter(|at| *at > now) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(at - now));
        }

        let gone = self.hold_leave(&mut exit);
        if std::mem::take(&mut self.address_back) {
            self.name_in_address();
        }
        if let Some(destination) = gone {
            return Some(destination);
        }
        let (op, save) = self.sends_now(now);
        self.send(&ctx, op, save, now);
        if self.copying.runs() {
            if let Some(ask) = self.copy_goes() {
                self.ask_for_copy(&ctx, ask);
            }
            // For what it waits for, or to show that it has ended.
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if !self.todo.is_empty() {
            ctx.request_repaint();
        }
        if let Some(destination) = self.confirm_close.clone() {
            let (mut close, mut keep) = (false, false);
            house::dialog(&ctx, "notes_leave", 380.0, "Unsaved notes", Some(&mut close), |ui| {
                ui.label("Your last changes could not be saved. Leave this notebook without them?");
                house::gap(ui);
                ui.horizontal(|ui| {
                    let stay = ui.add(house::primary("Keep editing"));
                    house::target(ui.ctx(), "notes:stay", stay.rect);
                    keep = stay.clicked();
                    let go = ui.add(house::secondary("Leave without saving"));
                    house::target(ui.ctx(), "notes:leave", go.rect);
                    if go.clicked() {
                        exit = Some(destination);
                    }
                });
            });
            if close || keep {
                self.name_in_address();
            }
            if close || keep || exit.is_some() {
                self.confirm_close = None;
            }
        }
        exit
    }

    /// After Back the address no longer names this notebook, or not even Notes: put it back. What still listens
    /// for that Back then finds the page it is on.
    fn name_in_address(&self) {
        if !address_is_here(&self.id) {
            appurl::write(Workspace::Notes.slug(), true);
            set_notes_url(Some(&self.id), false);
        }
    }

    /// For the test hook: which notebook is open, what the wall holds and what saving is doing.
    pub(in crate::home) fn test_state(&self) -> serde_json::Value {
        let notes = self.book.as_ref().map(|_| {
            // As shown now (the view, the search and the filters; pinned first), so `notes[i]` is the card labelled `notes:card:<i>`.
            self.shown()
                .into_iter()
                .map(|n| {
                    serde_json::json!({
                        "id": n.id, "title": n.title, "text": n.text, "modified": n.modified,
                        "items": n.items, "pinned": n.pinned, "colour": n.colour, "labels": n.labels,
                        "state": n.state,
                    })
                })
                .collect::<Vec<_>>()
        });
        let dialog = self.editor.as_ref().filter(|e| !e.boxed);
        serde_json::json!({
            "id": self.id, "name": self.name, "version": self.version, "open": self.book.is_some(), "finding": self.finding, "notHere": self.not_here.as_ref().map(|n| format!("{:?}", n.1)),
            "writable": self.can_edit(), "dirty": self.dirty, "pending": self.pending, "error": self.error.as_deref(), "waiting": self.waiting.as_deref(), "copying": self.copy_state(), "canKeep": self.can_keep(), "waitsForSignIn": self.waits_for_sign_in,
            "itemOps": self.ops.iter().map(|o| format!("{}:{}", o.what, o.note)).collect::<Vec<_>>(), "opHeld": self.op_held,
            "noteDialog": dialog.map(|e| e.id.clone()), "newNotebookDialog": self.new_book.is_some(),
            "draftOpen": self.note_box().is_some(), "draftList": self.note_box().is_some_and(|e| e.list), "draftNote": self.note_box().map(|e| e.id.clone()),
            "draftFocus": self.draft_focused, "boxHint": self.box_hint(self.note_box().is_some_and(|e| e.list)),
            "draftChars": self.note_box().map_or(0, |e| e.title.chars().count() + e.lines().chars().count()),
            "noteList": dialog.map(|e| e.list), "noteItems": dialog.map(|e| e.items.clone()), "undo": self.undo, "confirm": self.confirm.as_ref().map(Sure::name), "urlNotes": query_notes(), "notes": notes,
            "shelfReach": format!("{:?}", self.shelf.reach), "shelf": self.shelf.rows.iter().map(|r| serde_json::json!({ "id": r.id, "name": r.name, "role": r.role, "owner": r.owner, "state": r.state })).collect::<Vec<_>>(),
            "notebookBin": self.shelf.bin.iter().map(|b| serde_json::json!({ "key": b.key, "name": b.name, "days": b.days_left })).collect::<Vec<_>>(), "binOpen": self.shelf.bin_open, "bookUndo": self.book_undo, "shareOpen": self.share.is_some(),
            "binned": self.book.as_ref().map(|b| b.count(State::Binned)),
            "archived": self.book.as_ref().map(|b| b.count(State::Archived)),
            "labels": self.book.as_ref().map(|b| b.labels.clone()),
            "view": match self.view { View::Notes => "notes", View::Archive => "archive", View::Bin => "bin" },
            "search": self.filter.search, "filterLabel": self.filter.label, "filterColour": self.filter.colour,
            "listMode": self.list_mode, "labelsDialog": self.labels_ui.is_some(),
            "drawer": self.drawer, "wallScroll": self.wall_scroll,
            "side": self.side_box.map(|r| [r.left(), r.top(), r.width(), r.height()]),
            "notebooks": self.side_books.iter().map(|(id, name, count)| serde_json::json!({ "id": id, "name": book::title_of(name), "open": *id == self.id, "count": if *id == self.id { self.book.as_ref().map(|_| self.active_count()) } else { *count } })).collect::<Vec<_>>(),
            "top": self.top.map(|t| serde_json::json!({
                "app": t.app,
                "search": t.search.map(|r| [r.left(), r.top(), r.width(), r.height()]),
                "panelEdge": t.panel_edge,
            })),
        })
    }
}

impl Home {
    /// "Notes" in the app switcher: asks the server for the notebooks, then opens the one used last.
    pub(in crate::home) fn show_notes(&mut self) {
        self.notes = Some(Notes { finding: true, last_used: last_used(), me: my_name(), todo: vec![Todo::List, Todo::BinList], ..Notes::default() });
    }

    /// At start-up: remember the notebook the address names; it opens once the list has arrived.
    pub(in crate::home) fn boot_notes(&mut self, ctx: &egui::Context) {
        self.pending_notes = query_notes();
        listen_for_history(ctx);
    }

    /// The Drive list arrived: if the address named a notebook at start-up, Notes opens it.
    pub(in crate::home) fn notes_listed(&mut self, _ctx: &egui::Context) {
        if let Some(id) = self.pending_notes.take() {
            self.notes = Some(Notes {
                finding: true,
                want: Some(id),
                named: true,
                last_used: last_used(),
                me: my_name(),
                todo: vec![Todo::List, Todo::BinList],
                ..Notes::default()
            });
        }
    }

    /// Whether Back or Forward has to wait: the open notebook still has something typed that the server does
    /// not hold (card 545). Every follower of the address waits with it, and runs once Notes lets go.
    pub(in crate::home) fn notes_hold_address(&mut self) -> bool {
        let Some(open) = self.notes.as_mut() else { return false };
        let popped = POPPED.with(|p| p.replace(false));
        let held = open.hold_address(popped, address_is_here(&open.id));
        POPPED.with(|p| p.set(popped && !held));
        held
    }

    /// Back or Forward: show the notebook the address now names, or leave Notes when it names none.
    pub(in crate::home) fn follow_notes_history(&mut self, ctx: &egui::Context) {
        if !POPPED.with(|p| p.replace(false)) {
            return;
        }
        let open_id = self.notes.as_ref().map(|open| open.id.clone());
        match (query_notes(), open_id) {
            (Some(id), Some(open)) if open == id => {}
            (Some(id), _) => {
                if !self.open_notes(ctx, &id, false)
                    && let Some(open) = self.notes.as_mut()
                {
                    // Not in the list Notes holds: the server is asked, and then it opens or says why not.
                    let next = open.find_named(&id);
                    self.notes = Some(next);
                }
            }
            (None, Some(_)) => {
                if let Some(open) = self.notes.as_mut() {
                    open.leave = Some(Leave::Drive);
                }
            }
            (None, None) => {}
        }
    }

    pub(in crate::home) fn notes_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let photos = self.can_open_photos();
        let Some(notes) = self.notes.as_mut() else { return };
        let books = notes.shelf.mine().into_iter().filter(|b| notes.shelf.row(&b.0).is_some_and(ShelfRow::reachable)).collect::<Vec<_>>();
        let can_create = notes.shelf.reach == Reach::Ready;
        let leave = notes.ui(ui, photos, can_create, &books);
        // The list said which notebook to open: open it, keeping the list and the Bin.
        if let Some(row) = notes.take_open() {
            let app = Notes::open(&ctx, &row, notes);
            set_notes_url(Some(&row.id), true);
            self.notes = Some(app);
        } else if notes.pending_open.is_some() && !notes.pending && !notes.op_out {
            // What was typed went into the notebook just now: the next frame sends it.
            ctx.request_repaint();
        } else if leave.is_none()
            // Asked each frame of a run, also of one that ends here: the frame after it shows why (`Notes::ui`).
            && let Some(row) = notes.take_copy()
        {
            // Built here, not looked up: the list this page holds doesn't have it yet.
            let app = Notes::open(&ctx, &row, notes);
            set_notes_url(Some(&row.id), true);
            self.notes = Some(app);
        }
        match leave {
            Some(Leave::App(next)) => {
                self.notes = None;
                set_notes_url(None, false);
                self.switch_workspace(&ctx, next);
                self.refresh(&ctx);
            }
            Some(Leave::Book(id)) => {
                self.open_notes(&ctx, &id, true);
            }
            Some(Leave::Address) => {
                // Nothing typed is left behind, or the person said to leave it: now go where the address says.
                if query_notes().is_none() {
                    self.notes = None;
                }
                POPPED.with(|p| p.set(true));
                self.follow_address(&ctx);
                self.refresh(&ctx);
            }
            Some(Leave::Drive) => {
                self.notes = None;
                set_notes_url(None, false);
                self.refresh(&ctx);
            }
            None => {}
        }
    }

    /// Opens the notebook `id` of the list Notes already holds (a click in the side menu, Back / Forward).
    pub(in crate::home) fn open_notes(&mut self, ctx: &egui::Context, id: &str, push: bool) -> bool {
        let Some(old) = self.notes.as_mut() else {
            self.notes = Some(Notes {
                finding: true,
                want: Some(id.to_string()),
                named: true,
                last_used: last_used(),
                me: my_name(),
                todo: vec![Todo::List, Todo::BinList],
                ..Notes::default()
            });
            return true;
        };
        let Some(row) = old.shelf.row(id).cloned().filter(ShelfRow::reachable) else { return false };
        let app = Notes::open(ctx, &row, old);
        set_notes_url(Some(id), push);
        self.notes = Some(app);
        true
    }
}

/// My username, for the Share window's "you".
fn my_name() -> String {
    crate::account::me().map(|m| m.username).unwrap_or_default()
}
