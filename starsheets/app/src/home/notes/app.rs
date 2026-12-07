//! The Notes app shell: which notebook is open (and the address bar that names it), loading and
//! saving the whole file through Drive with a version check, the header, and the hooks in `Home`.

use egui::Ui;

use super::{
    book::{self, Notebook, State, View},
    state::*,
};
use crate::{
    files::{Method, enc, fetch},
    home::{
        FileRow, Home,
        header::{self, Workspace},
    },
    house, theme,
};

/// The browser remembers the notebook used last, so "Notes" in the app switcher opens straight into it.
const LAST_KEY: &str = "starbase_notes_last";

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

thread_local! {
    static POPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Listens for Back/Forward once; `Home::follow_notes_history` then shows what the address names.
fn listen_for_history(ctx: &egui::Context) {
    use wasm_bindgen::JsCast;
    let Some(w) = web_sys::window() else { return };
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
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let response = match fetch(method, &url, bytes, version).await {
                Ok((200 | 201, headers, bytes)) => finish(headers, bytes),
                Ok((409, _, _)) => {
                    Err("A newer version of this notebook was saved elsewhere. Your notes are still here. Reload the page to see the newer version."
                        .into())
                }
                Ok((status, _, bytes)) => Err(crate::home::said(&serde_json::from_slice(&bytes).unwrap_or_default(), status)),
                Err(error) => Err(error),
            };
            *inbox.borrow_mut() = Some(response.unwrap_or_else(Response::Failed));
            ctx.request_repaint();
        });
    }

    fn accept_reply(&mut self) {
        let Some(response) = self.inbox.borrow_mut().take() else { return };
        self.pending = false;
        match response {
            Response::Opened(book, version) => {
                self.newer = book.newer();
                self.book = Some(book);
                self.version = version;
                remember(&self.id);
            }
            Response::Created(id, name, book, version) => {
                self.writable = true;
                self.moving = Default::default();
                self.newer = false;
                set_notes_url(Some(&id), true);
                remember(&id);
                self.id = id;
                self.name = name;
                self.book = Some(book);
                self.version = version;
                self.create_in = None;
                self.undo = None;
                self.relist = true;
            }
            Response::Saved(version) => {
                self.version = version;
                self.dirty = false;
            }
            Response::Failed(error) => self.error = Some(error),
        }
    }

    fn open(ctx: &egui::Context, id: &str, name: &str, writable: bool) -> Self {
        let mut app = Self { id: id.into(), name: name.into(), writable, ..Self::default() };
        app.request(ctx, Method::Get, format!("api/files/{}", enc(id)), None, None, |headers, bytes| {
            let version = headers.get("ETag").ok().flatten().ok_or("The notebook version is unavailable.")?;
            Ok(Response::Opened(Notebook::parse(&bytes)?, version.trim_matches('"').into()))
        });
        app
    }

    fn get_string(value: &serde_json::Value, key: &str) -> Result<String, String> {
        value[key].as_str().filter(|s| !s.is_empty()).map(str::to_string).ok_or_else(|| format!("Missing notebook {key}."))
    }

    /// Makes an empty notebook file in `folder` and opens it.
    fn create(&mut self, ctx: &egui::Context, folder: &str, name: &str) {
        let book = Notebook::default();
        let name = format!("{}.notes", name.trim());
        let url = format!("api/files?name={}&folder={}&as_is=1", enc(&name), enc(folder));
        self.request(ctx, Method::Post, url, book.to_bytes(), None, move |_, bytes| {
            let value = serde_json::from_slice(&bytes).map_err(|_| "Could not read the new notebook details.")?;
            Ok(Response::Created(Self::get_string(&value, "id")?, Self::get_string(&value, "name")?, book, Self::get_string(&value, "version")?))
        });
    }

    /// Saves the whole file, naming the version it started from: if someone else saved first the
    /// server refuses (409) and nothing of theirs is overwritten.
    fn save(&mut self, ctx: &egui::Context) {
        let Some(bytes) = self.book.as_ref().and_then(Notebook::to_bytes) else { return };
        self.request(ctx, Method::Put, format!("api/files/{}", enc(&self.id)), Some(bytes), Some(self.version.clone()), |_, bytes| {
            let value = serde_json::from_slice(&bytes).map_err(|_| "Could not read the saved notebook version.")?;
            Ok(Response::Saved(Self::get_string(&value, "version")?))
        });
    }

    fn naming_ui(&mut self, ctx: &egui::Context, root: Option<&str>, exit: &mut Option<Leave>) {
        let Some(name) = &mut self.naming else { return };
        let ready = !self.pending && !self.dirty && !name.trim().is_empty();
        let (mut close, mut create) = (false, false);
        house::dialog(ctx, "notes_new", 380.0, "New notebook", Some(&mut close), |ui| {
            house::label(ui, "Name", "");
            let field = ui.add(house::field(name, house::BODY).hint_text("Shopping").desired_width(f32::INFINITY));
            house::target(ui.ctx(), "notes:notebook-name", field.rect);
            house::gap(ui);
            let button = ui.add_enabled(ready, house::primary("Create"));
            house::target(ui.ctx(), "notes:create", button.rect);
            create = button.clicked() || (ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        });
        let folder = self.create_in.clone().or_else(|| root.map(str::to_string));
        if create && let (Some(name), Some(folder)) = (self.naming.take(), folder) {
            self.create(ctx, &folder, &name);
        } else if close || starbase_design::typing::escape_pressed(ctx) {
            self.naming = None;
            // "New notebook" from Drive, then changed their mind: nothing is open, so back to Drive.
            if self.book.is_none() && !self.pending {
                *exit = Some(Leave::Drive);
            }
        }
    }

    /// Returns where to go once the user leaves this notebook (after its last save).
    fn ui(&mut self, ui: &mut Ui, photos: bool, root: Option<&str>, books: &[BookRow]) -> Option<Leave> {
        self.accept_reply();
        let ctx = ui.ctx().clone();
        if self.book.is_some() {
            let id = self.id.clone();
            self.moving.tick(&ctx, &id);
        }
        let mut exit = self.leave.take();
        let save = std::mem::take(&mut self.retry);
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
        if self.book.is_some() && !narrow {
            // The shared side menu's column: Drive's width, so the search pill lines up with the panel.
            let side = egui::Panel::left("notes_side")
                .show_separator_line(false)
                .exact_size(crate::foldertree::left_width(w))
                .resizable(false)
                .frame(egui::Frame::NONE.fill(theme::page()).inner_margin(egui::Margin { left: 12, right: 8, top: 8, bottom: 8 }))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("notes_side_scroll").auto_shrink([false, false]).show(ui, |ui| {
                        if let Some(next) = self.side(ui, books, root.is_some(), false) {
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
                if let Some(next) = self.body(ui, books, root.is_some(), narrow) {
                    exit = Some(next);
                }
            });
        self.edit_ui(&ctx);
        self.labels_ui(&ctx);
        self.naming_ui(&ctx, root, &mut exit);

        if self.dirty
            && let Some(destination) = exit.take()
        {
            if self.error.is_none() {
                self.leave_after_save = Some(destination);
            } else {
                self.confirm_close = Some(destination);
            }
        }
        if !self.pending
            && let Some(destination) = self.leave_after_save.take()
        {
            if !self.dirty {
                return Some(destination);
            }
            if self.error.is_some() {
                self.confirm_close = Some(destination);
            } else {
                self.leave_after_save = Some(destination);
            }
        }
        if self.dirty && !self.pending && (self.error.is_none() || save) {
            self.save(&ctx);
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
                // After Back the address no longer names this notebook: put it back.
                set_notes_url(Some(&self.id), true);
            }
            if close || keep || exit.is_some() {
                self.confirm_close = None;
            }
        }
        exit
    }

    /// For the test hook: which notebook is open, what the wall holds and what saving is doing.
    pub(in crate::home) fn test_state(&self) -> serde_json::Value {
        let notes = self.book.as_ref().map(|b| {
            // As shown now (the view, the search and the filters; pinned first), so `notes[i]` is the card labelled `notes:card:<i>`.
            b.shown(self.view, &self.filter)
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
        serde_json::json!({
            "id": self.id, "name": self.name, "version": self.version, "open": self.book.is_some(), "finding": self.finding,
            "writable": self.can_edit(), "dirty": self.dirty, "pending": self.pending, "error": self.error,
            "noteDialog": self.editor.as_ref().map(|e| e.id.clone()), "newNotebookDialog": self.naming.is_some(),
            "draftOpen": self.draft_open, "draftList": self.draft_list,
            "draftFocus": self.draft_focused,
            "draftChars": self.draft_title.chars().count() + self.draft_text.chars().count(),
            "noteList": self.editor.as_ref().map(|e| e.list), "noteItems": self.editor.as_ref().map(|e| e.items.clone()), "undo": self.undo, "confirm": self.confirm.as_ref().map(Sure::name), "urlNotes": query_notes(), "notes": notes,
            "binned": self.book.as_ref().map(|b| b.count(State::Binned)),
            "archived": self.book.as_ref().map(|b| b.count(State::Archived)),
            "labels": self.book.as_ref().map(|b| b.labels.clone()),
            "view": match self.view { View::Notes => "notes", View::Archive => "archive", View::Bin => "bin" },
            "search": self.filter.search, "filterLabel": self.filter.label, "filterColour": self.filter.colour,
            "listMode": self.list_mode, "labelsDialog": self.labels_ui.is_some(),
            "drawer": self.drawer, "wallScroll": self.wall_scroll,
            "side": self.side_box.map(|r| [r.left(), r.top(), r.width(), r.height()]),
            "notebooks": self.side_books.iter().map(|(id, name, count)| serde_json::json!({ "id": id, "name": book::title_of(name), "open": *id == self.id, "count": if *id == self.id { self.book.as_ref().map(|b| b.count(book::State::Active)) } else { *count } })).collect::<Vec<_>>(),
            "top": self.top.map(|t| serde_json::json!({
                "app": t.app,
                "search": t.search.map(|r| [r.left(), r.top(), r.width(), r.height()]),
                "panelEdge": t.panel_edge,
            })),
        })
    }
}

impl Home {
    fn notebooks(&self) -> Vec<&FileRow> {
        let mut books: Vec<&FileRow> = self.files.iter().filter(|f| book::is_notebook(&f.name) && self.drive_path(&f.folder)).collect();
        books.sort_unstable_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.folder.cmp(&b.folder)));
        books
    }

    /// "Notes" in the app switcher: straight into the notebook used last (chosen in `notes_listed`,
    /// once the caller's `refresh` has brought a fresh file list).
    pub(in crate::home) fn show_notes(&mut self) {
        self.notes = Some(Notes { finding: true, ..Notes::default() });
    }

    /// At start-up: remember the notebook the address names; it opens once the file list has arrived.
    pub(in crate::home) fn boot_notes(&mut self, ctx: &egui::Context) {
        self.pending_notes = query_notes();
        listen_for_history(ctx);
    }

    /// The file list arrived: open the notebook the address named at start-up, and settle which
    /// notebook "Notes" opens: the one used last, else the first by name, else a new one called "Notes".
    pub(in crate::home) fn notes_listed(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.pending_notes.take()
            && !self.open_notes(ctx, &id, false)
        {
            set_notes_url(None, false);
        }
        if !self.notes.as_ref().is_some_and(|n| n.finding) {
            return;
        }
        let last = last_used().filter(|id| self.file(id).is_some_and(|f| book::is_notebook(&f.name)));
        let pick = last.or_else(|| self.notebooks().first().map(|f| f.id.clone()));
        let root = self.mine_root().map(str::to_string);
        if let Some(id) = pick {
            self.open_notes(ctx, &id, true);
        } else if let Some(notes) = self.notes.as_mut() {
            notes.finding = false;
            match root {
                Some(root) => notes.create(ctx, &root, "Notes"),
                None => notes.error = Some("There is no folder of yours to keep a notebook in.".into()),
            }
        }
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
                if !self.open_notes(ctx, &id, false) {
                    set_notes_url(None, false);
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
        let root = self.mine_root().map(str::to_string);
        let books: Vec<BookRow> = self.notebooks().into_iter().map(|f| (f.id.clone(), f.name.clone(), f.notes)).collect();
        let Some(notes) = self.notes.as_mut() else { return };
        let leave = notes.ui(ui, photos, root.as_deref(), &books);
        if std::mem::take(&mut notes.relist) {
            self.refresh(&ctx);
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
            Some(Leave::Drive) => {
                self.notes = None;
                set_notes_url(None, false);
                self.refresh(&ctx);
            }
            None => {}
        }
    }

    /// Drive's "New notebook": asks for a name, then makes the file in `folder`.
    pub(in crate::home) fn new_notebook(&mut self, folder: &str) {
        self.notes = Some(Notes { naming: Some(String::new()), create_in: Some(folder.into()), ..Notes::default() });
    }

    /// Opens a `.notes` file from the list. `push` adds a history entry (Back then returns to where
    /// the user was); only a reload and Back/Forward themselves pass false.
    pub(in crate::home) fn open_notes(&mut self, ctx: &egui::Context, id: &str, push: bool) -> bool {
        let Some(file) = self.file(id).filter(|file| book::is_notebook(&file.name)) else { return false };
        let app = Notes::open(ctx, id, &file.name, crate::home::may_edit(&file.role));
        set_notes_url(Some(id), push);
        self.notes = Some(app);
        true
    }
}
