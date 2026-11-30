//! The Notes app shell: which notebook is open (and the address bar that names it), loading and
//! saving the whole file through Drive with a version check, the header, and the hooks in `Home`.

use std::{cell::RefCell, rc::Rc};

use egui::{RichText, Ui, vec2};

use super::book::{self, Filter, Item, Note, Notebook, State, View};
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

/// The time now, as written into a note (`2026-01-31T12:00:00.000Z`).
pub(super) fn now() -> String {
    String::from(js_sys::Date::new_0().to_iso_string())
}

/// A new note's id: the time plus chance, so two people adding notes at once do not collide.
pub(super) fn new_id() -> String {
    format!("n{:x}{:04x}", js_sys::Date::now() as u64, (js_sys::Math::random() * 65536.0) as u32)
}

/// The notebook named in the address bar (`?notes=<id>`), so a reload, a pasted link and the Back
/// button reopen it.
fn query_notes() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get("notes").filter(|s| !s.is_empty())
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

enum Response {
    Opened(Notebook, String),
    Created(String, String, Notebook, String),
    Saved(String),
    Failed(String),
}

/// Where the user asked to go from the open notebook.
#[derive(Clone)]
pub(in crate::home) enum Leave {
    App(Workspace),
    Book(String),
    Drive,
}

/// The note open in the dialog: a copy, written back to the notebook when the dialog closes.
pub(super) struct Editor {
    pub id: String,
    pub title: String,
    pub text: String,
    /// Shown as a checklist (`items`) instead of text. A note is one or the other.
    pub list: bool,
    pub items: Vec<Item>,
    /// The "List item" field under the rows.
    pub new_item: String,
    pub pinned: bool,
    pub colour: Option<String>,
    /// The row being dragged to a new place (its place in `items`).
    pub drag: Option<usize>,
    /// The labels the note will have, the "New label" field, and labels typed there that the notebook
    /// does not list yet (added to it when the dialog closes).
    pub labels: Vec<String>,
    pub new_label: String,
    pub created: Vec<String>,
    pub archived: bool,
}

impl Editor {
    pub(super) fn of(note: &Note) -> Self {
        Self {
            id: note.id.clone(),
            title: note.title.clone(),
            text: note.text.clone(),
            list: note.is_list(),
            items: note.items.clone(),
            new_item: String::new(),
            pinned: note.pinned,
            colour: note.colour.clone(),
            drag: None,
            labels: note.labels.clone(),
            new_label: String::new(),
            created: Vec::new(),
            archived: note.state == State::Archived,
        }
    }
}

#[derive(Default)]
pub(super) struct LabelsUi {
    pub new: String,
    /// (name in the notebook, the name being typed)
    pub rows: Vec<(String, String)>,
}

#[derive(Default)]
pub(in crate::home) struct Notes {
    pub(super) id: String,
    pub(super) name: String,
    version: String,
    pub(super) writable: bool,
    /// The file was made by a newer Starbase Notes: shown, never saved over.
    pub(super) newer: bool,
    pub(super) pending: bool,
    pub(super) dirty: bool,
    pub(super) error: Option<String>,
    pub(super) book: Option<Notebook>,
    inbox: Rc<RefCell<Option<Response>>>,
    /// "Notes" was picked in the app switcher: waiting for the file list to choose the notebook.
    pub(super) finding: bool,
    pub(super) draft_title: String,
    pub(super) draft_text: String,
    pub(super) draft_open: bool,
    /// The box is taking a checklist: every line typed becomes a row.
    pub(super) draft_list: bool,
    pub(super) editor: Option<Editor>,
    /// The note deleted last, for the "Undo" line.
    pub(super) undo: Option<String>,
    /// A delete-forever waiting for the confirm dialog's answer.
    pub(super) confirm: Option<Sure>,
    /// The "New notebook" dialog's name field, and the folder it was asked for in (else My Files).
    naming: Option<String>,
    create_in: Option<String>,
    /// A notebook was made: Drive's file list (and the chooser) must be read again.
    relist: bool,
    /// Which part of the notebook is shown, the search and the label / colour filters over it, and
    /// whether the wall is one list.
    pub(super) view: View,
    pub(super) filter: Filter,
    pub(super) list_mode: bool,
    /// The "Edit labels" dialog: the "New label" field and the name each row is being changed to.
    pub(super) labels_ui: Option<LabelsUi>,
    /// Back was pressed: leave for Drive once the last save is through.
    leave: Option<Leave>,
    leave_after_save: Option<Leave>,
    confirm_close: Option<Leave>,
}

impl Notes {
    pub(super) fn can_edit(&self) -> bool {
        self.writable && !self.newer && self.book.is_some()
    }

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

    fn save_indicator(&self, ui: &mut Ui) -> bool {
        use starbase_savestate::{SaveInfo, SaveKind, SavePalette, disk_save_icon};
        let kind = if !self.can_edit() {
            SaveKind::ViewOnly
        } else if self.pending {
            SaveKind::Saving
        } else if self.error.is_some() {
            SaveKind::Problem
        } else if self.dirty {
            SaveKind::Unsaved
        } else {
            SaveKind::Saved
        };
        let info =
            SaveInfo { kind, detail: if self.error.is_some() { "Click to retry the save".into() } else { String::new() }, ..Default::default() };
        let palette = SavePalette::house(theme::text_dim(), theme::page());
        let icon = disk_save_icon(ui, &info, &palette);
        house::target(ui.ctx(), &format!("notes:save:{}", kind.word()), icon.response.rect);
        icon.response.clicked() && self.can_edit() && self.dirty && !self.pending
    }

    /// The notebook's name in the header: a menu of every notebook, and "New notebook".
    fn chooser(&mut self, ui: &mut Ui, idle: bool, can_create: bool, books: &[(String, String)], exit: &mut Option<Leave>) {
        if self.finding {
            return;
        }
        let title = if self.name.is_empty() { "Notebooks" } else { book::title_of(&self.name) };
        let button = ui.add(house::quiet_with(Some("expand_more"), title, false)).on_hover_text("Switch notebook");
        house::target(ui.ctx(), "notes:notebook", button.rect);
        let mut popup = egui::Popup::menu(&button);
        if !idle {
            popup = popup.open(false);
        }
        popup.show(|ui| {
            house::menu(ui, 240.0);
            let row = |ui: &mut Ui, text: &str, enabled: bool, on: bool| {
                let button = egui::Button::new(RichText::new(text).size(house::BODY)).min_size(vec2(ui.available_width(), 32.0)).selected(on);
                ui.add_enabled(enabled, button)
            };
            for (i, (id, name)) in books.iter().enumerate() {
                let current = *id == self.id;
                let item = row(ui, book::title_of(name), !current, current);
                house::target(ui.ctx(), &format!("notes:notebook:{i}"), item.rect);
                if item.clicked() {
                    *exit = Some(Leave::Book(id.clone()));
                    ui.close();
                }
            }
            house::menu_sep(ui);
            let new = row(ui, "New notebook", can_create, false);
            house::target(ui.ctx(), "notes:new-notebook", new.rect);
            if new.clicked() {
                self.naming = Some(String::new());
                ui.close();
            }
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
        } else if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.naming = None;
            // "New notebook" from Drive, then changed their mind: nothing is open, so back to Drive.
            if self.book.is_none() && !self.pending {
                *exit = Some(Leave::Drive);
            }
        }
    }

    /// Returns where to go once the user leaves this notebook (after its last save).
    fn ui(&mut self, ui: &mut Ui, photos: bool, root: Option<&str>, books: &[(String, String)]) -> Option<Leave> {
        self.accept_reply();
        let ctx = ui.ctx().clone();
        let mut exit = self.leave.take();
        let mut save = false;
        let idle = !self.pending && !self.dirty;
        egui::Panel::top("notes_header")
            .show_separator_line(false)
            .exact_size(crate::home::TOP)
            .frame(egui::Frame::NONE.fill(theme::page()).inner_margin(egui::Margin::symmetric(16, 0)))
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if let Some(app) = header::workspace(ui, Workspace::Notes, photos, !self.pending) {
                        exit = Some(Leave::App(app));
                    }
                    self.chooser(ui, idle, root.is_some(), books, &mut exit);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = house::S;
                        crate::account::me_ui(ui);
                        if self.book.is_some() {
                            save = self.save_indicator(ui);
                        }
                    });
                });
            });
        if self.book.is_some() {
            egui::Panel::left("notes_side")
                .show_separator_line(false)
                .exact_size(220.0)
                .resizable(false)
                .frame(egui::Frame::NONE.fill(theme::page()).inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 8 }))
                .show(ui, |ui| self.side(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::card()).corner_radius(16).inner_margin(egui::Margin::symmetric(24, 16)))
            .show(ui, |ui| self.body(ui));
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
            "noteList": self.editor.as_ref().map(|e| e.list), "noteItems": self.editor.as_ref().map(|e| e.items.clone()), "undo": self.undo, "confirm": self.confirm.as_ref().map(Sure::name), "urlNotes": query_notes(), "notes": notes,
            "binned": self.book.as_ref().map(|b| b.count(State::Binned)),
            "archived": self.book.as_ref().map(|b| b.count(State::Archived)),
            "labels": self.book.as_ref().map(|b| b.labels.clone()),
            "view": match self.view { View::Notes => "notes", View::Archive => "archive", View::Bin => "bin" },
            "search": self.filter.search, "filterLabel": self.filter.label, "filterColour": self.filter.colour,
            "listMode": self.list_mode, "labelsDialog": self.labels_ui.is_some(),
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
        let books: Vec<(String, String)> = self.notebooks().into_iter().map(|f| (f.id.clone(), f.name.clone())).collect();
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

/// What the confirm dialog is asking about.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Sure {
    /// Delete this binned note (its id) for good.
    Forever(String),
    /// Empty the whole bin.
    EmptyBin,
}

impl Sure {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Sure::Forever(_) => "forever",
            Sure::EmptyBin => "empty-bin",
        }
    }
}
