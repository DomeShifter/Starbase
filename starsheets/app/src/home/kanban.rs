//! A Kanban board uses Drive for file access and conditional saves.

use std::{cell::RefCell, rc::Rc};

use egui::{Color32, RichText, Ui, vec2};
use serde::{Deserialize, Serialize};
use starbase_design::ui as blocks;

use super::{
    FileRow, Home,
    header::{self, Workspace},
};
mod merge;

use crate::{
    files::{Method, TIMED_OUT, enc, fetch_with_timeout},
    house, theme,
};

pub(super) fn is_board(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("kanban"))
}

#[derive(Clone, Serialize, Deserialize)]
struct Board {
    columns: Vec<Column>,
    #[serde(default)]
    numbering: bool,
    #[serde(default)]
    last_number: u64,
    #[serde(default)]
    archive: Vec<Card>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Column {
    name: String,
    limit: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    colour: Option<[u8; 3]>,
    cards: Vec<Card>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Card {
    /// Stable id, so a merge can tell cards apart (card #112); 0 on boards saved before it.
    #[serde(default, skip_serializing_if = "is_zero")]
    uid: u64,
    title: String,
    #[serde(default)]
    number: Option<u64>,
    description: String,
    label: String,
    due: String,
    checklist: Vec<(bool, String)>,
}

/// The note after a same-card clash: wraps to the window width, Dismiss on its own line so it is
/// always reachable (400-640 px windows). Returns true when Dismiss was clicked.
fn merge_notice(ui: &mut Ui, notice: &str) -> bool {
    let mut dismiss = false;
    ui.vertical(|ui| {
        let label = ui.add(egui::Label::new(notice).wrap());
        house::target(ui.ctx(), "kanban:merge-notice", label.rect);
        let ok = ui.add(blocks::secondary_button(theme::look(), "Dismiss note"));
        dismiss = target(ui, "kanban:merge-notice-ok", ok);
    });
    dismiss
}

/// The "changed by someone else" note inside the card panel; true when Reload was clicked.
/// Drawn after the footer so it adds space below the buttons instead of pushing them down.
fn remote_note(ui: &mut Ui, has_remote: bool) -> bool {
    if !has_remote {
        return false;
    }
    ui.separator();
    ui.label("Board changed by someone else. Your edits are kept until you reload.");
    let button = ui.add(blocks::secondary_button(theme::look(), "Reload"));
    target(ui, "kanban:reload-dialog", button)
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn new_uid() -> u64 {
    ((js_sys::Math::random() * 2f64.powi(52)) as u64).max(1)
}

impl Default for Board {
    fn default() -> Self {
        Self {
            numbering: false,
            last_number: 0,
            archive: Vec::new(),
            columns: ["To do", "In progress", "Done"]
                .into_iter()
                .map(|name| Column { name: name.into(), limit: None, colour: None, cards: Vec::new() })
                .collect(),
        }
    }
}

fn target(ui: &Ui, label: &str, response: egui::Response) -> bool {
    house::target(ui.ctx(), label, response.rect);
    response.clicked()
}

type CardPosition = (usize, usize);

struct ColumnEditor {
    index: Option<usize>,
    name: String,
    limit: usize,
    colour: Option<[u8; 3]>,
}

const COLUMN_COLOURS: [(&str, [u8; 3]); 7] = [
    ("Blue", [44, 104, 198]),
    ("Teal", [16, 132, 121]),
    ("Green", [52, 136, 65]),
    ("Amber", [185, 117, 22]),
    ("Red", [193, 64, 66]),
    ("Pink", [189, 71, 126]),
    ("Purple", [110, 82, 176]),
];

fn drag_grip(ui: &mut Ui, enabled: bool) -> egui::Response {
    let sense = if enabled { egui::Sense::drag() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 28.0), sense);
    for x in [-3.0, 3.0] {
        for y in [-6.0, 0.0, 6.0] {
            ui.painter().circle_filled(rect.center() + vec2(x, y), 1.65, theme::text_dim());
        }
    }
    if enabled { response.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text("Drag card") } else { response }
}

impl Board {
    fn number_cards(&mut self) {
        let cards = self.columns.iter_mut().flat_map(|column| &mut column.cards).chain(&mut self.archive);
        for card in cards {
            if card.number.is_none()
                && let Some(number) = self.last_number.checked_add(1)
            {
                self.last_number = number;
                card.number = Some(number);
            }
        }
    }

    fn normalize_numbering(&mut self) {
        let cards = self.columns.iter().flat_map(|column| &column.cards).chain(&self.archive);
        self.last_number = self.last_number.max(cards.filter_map(|card| card.number).max().unwrap_or_default());
        if self.numbering {
            self.number_cards();
        }
    }

    fn move_card(&mut self, (from, index): CardPosition, (to, target): CardPosition) {
        if from == to && (index == target || index + 1 == target) {
            return;
        }
        let card = self.columns[from].cards.remove(index);
        let target = if from == to && index < target { target - 1 } else { target };
        self.columns[to].cards.insert(target, card);
    }
}

enum Response {
    Opened(Board, String),
    Created(String, String, Board, String),
    Saved(String),
    /// The save hit a newer board (409): fetch it and merge.
    Conflict,
    /// The newer board fetched after a conflict.
    Theirs(Board, String),
    Failed(String),
    /// No answer within [`REQUEST_TIMEOUT_MS`]: the change stays unsaved and is sent again later.
    TimedOut,
}

/// How long a save or read may take before it is given up (a stalled server must not leave a save
/// "pending" for ever). A repeat of a save that did land is safe: its old version gets a 409, and
/// the merge finds this tab's change already in the newer board.
const REQUEST_TIMEOUT_MS: i32 = 15_000;

/// Seconds to wait before the `n`th retry after a timed-out request: 2, 4, 8, 16, then 30.
fn retry_delay(n: u32) -> f64 {
    f64::from(1u32 << n.clamp(1, 5)).min(30.0)
}

#[derive(Default)]
pub(super) struct Kanban {
    /// The shared top bar as last drawn (card 213, test hook `home.top`).
    top: Option<header::TopShown>,
    /// Timed-out requests in a row, and when (egui time) the next automatic save may go.
    retries: u32,
    retry_at: f64,
    name: String,
    id: String,
    version: String,
    writable: bool,
    pending: bool,
    dirty: bool,
    error: Option<String>,
    board: Option<Board>,
    inbox: Rc<RefCell<Option<Response>>>,
    editor: Option<(usize, Option<usize>, usize, Card)>,
    /// The open card as it was when the panel opened (or last merged): the common base for a
    /// field-by-field merge when a newer board arrives (card 172). `None` for a new card.
    editor_base: Option<Card>,
    column: Option<ColumnEditor>,
    dragging: Option<CardPosition>,
    filter: String,
    create_in: Option<String>,
    confirm_close: Option<Workspace>,
    leave_after_save: Option<Workspace>,
    landing: bool,
    archive_open: bool,
    delete_from_archive: Option<usize>,
    renaming: Option<(CardPosition, String)>,
    /// Bumped by every request this tab makes, so a poll that was already in flight is ignored.
    epoch: u32,
    poll_inbox: Rc<RefCell<Option<Polled>>>,
    poll_inflight: bool,
    last_poll: f64,
    polls: u32,
    reloads: u32,
    /// The card window as last drawn: (window, notes box, right column, narrow form), card 171.
    card_window: Option<(egui::Rect, egui::Rect, egui::Rect, bool)>,
    /// The card window was asked to close with unsaved edits: "Save changes?" is showing.
    ask_save: bool,
    /// Someone else saved a newer board while this tab had edits of its own: the newer board waits
    /// here until the user picks "Reload".
    remote: Option<(Board, String)>,
    /// The board as this tab last read or saved it: the common ancestor for a merge (card #112).
    base: Option<Board>,
    /// The board as sent by the save that is in flight; becomes `base` once it is saved.
    saving: Option<Board>,
    /// A plain note after a merge where both people changed the same card(s).
    notice: Option<String>,
    merges: u32,
}

/// What the cheap background read of the board brought back (`version` is `None` when it failed).
struct Polled {
    epoch: u32,
    version: Option<String>,
    board: Option<Board>,
}

const POLL_SECONDS: f64 = 5.0;

/// The board named in the address bar (`?board=<id>`), so a reload, a pasted link and the back
/// button reopen it.
pub(super) fn query_board() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get("board").filter(|s| !s.is_empty())
}

/// Puts `?board=<id>` (or nothing) in the address bar without reloading; `push` adds a history
/// entry so Back returns to where the board was opened from.
fn set_board_url(id: Option<&str>, push: bool) {
    let Some(w) = web_sys::window() else { return };
    if query_board().as_deref() == id {
        return;
    }
    let path = w.location().pathname().unwrap_or_else(|_| "/".into());
    // Keep every other query parameter (e.g. the test hook's `test`); only `board` changes.
    let search = w.location().search().unwrap_or_default();
    let Ok(params) = web_sys::UrlSearchParams::new_with_str(&search) else { return };
    match id {
        Some(id) => params.set("board", id),
        None => params.delete("board"),
    }
    let query = String::from(params.to_string());
    let url = if query.is_empty() { path } else { format!("{path}?{query}") };
    if let Ok(h) = w.history() {
        let null = wasm_bindgen::JsValue::NULL;
        let _ = if push { h.push_state_with_url(&null, "", Some(&url)) } else { h.replace_state_with_url(&null, "", Some(&url)) };
    }
}

fn tab_hidden() -> bool {
    web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden())
}

thread_local! {
    static POPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Listens for Back/Forward once; `Home::logic` then reopens the board the address names.
pub(super) fn listen_for_history(ctx: &egui::Context) {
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

/// The card window's id (card 171).
const CARD_WINDOW: &str = "kanban-card";
/// Width kept free beside a checklist item for its Remove button.
const CHECKLIST_REMOVE_WIDTH: f32 = 40.0;

fn same_card(a: &Card, b: &Card) -> bool {
    a.title == b.title && a.description == b.description && a.label == b.label && a.due == b.due && a.checklist == b.checklist
}

/// What the card panel's two parts (the fields above, the pinned bottom row) share (card 171).
struct CardFlow<'a> {
    board: &'a Board,
    card: &'a mut Card,
    index: Option<usize>,
    to: &'a mut usize,
    save: bool,
    trash: bool,
    reload: bool,
}

/// The shortest the notes box gets (about six lines).
const DESCRIPTION_MIN: f32 = 140.0;

fn rect_json(r: egui::Rect) -> serde_json::Value {
    if r.is_finite() && r.is_positive() { serde_json::json!([r.left(), r.top(), r.width(), r.height()]) } else { serde_json::Value::Null }
}

/// The card window's left part: "Notes" and the notes box filling the room down to the bottom row
/// (at least [`DESCRIPTION_MIN`]); long text scrolls inside the box. Target `kanban:card-description`.
fn card_notes(ui: &mut Ui, f: &mut CardFlow, writable: bool) {
    ui.add_enabled_ui(writable, |ui| {
        ui.label("Notes");
        let box_h = (ui.available_height() - 4.0).max(DESCRIPTION_MIN).floor();
        // Its own wheel: the box scrolls while the pointer is over it and has text to scroll.
        egui::ScrollArea::vertical().id_salt("kanban_description").min_scrolled_height(box_h).max_height(box_h).show(ui, |ui| {
            let description = super::kanban_spell::edit(ui, "description", &mut f.card.description, super::kanban_spell::Kind::Fill(box_h));
            let visible = description.rect.intersect(ui.clip_rect());
            house::target(ui.ctx(), "kanban:card-description", visible);
        });
    });
}

/// The card window's right column: Label, Due date, Column, Checklist (card 171 mockup order).
fn card_side(ui: &mut Ui, f: &mut CardFlow, writable: bool) {
    let look = theme::look();
    // Only the fields' own rect: in the narrow form they share one ui with the notes above them.
    let side = ui.add_enabled_ui(writable, |ui| {
        ui.label("Label");
        house::text_box(ui, "kanban:card-label", &mut f.card.label, "");
        ui.add_space(house::S);
        ui.label("Due date");
        house::text_box(ui, "kanban:card-due", &mut f.card.due, "YYYY-MM-DD");
        if f.board.columns.len() > 1 {
            ui.add_space(house::S);
            ui.label("Column");
            // The shared 36 px drop-down field, full width like Label and Due date (mockup E5/E6).
            let valid = !f.card.title.trim().is_empty();
            let names: Vec<&str> = f.board.columns.iter().map(|c| c.name.as_str()).collect();
            let mut to = *f.to;
            if house::select(ui, "kanban_card_column", ui.available_width(), &mut to, &names, &[]) && valid {
                *f.to = to;
            }
            // The older test names: the field and each choice by its column number.
            if let Some(r) = house::target_rect(ui.ctx(), "select:kanban_card_column") {
                house::target(ui.ctx(), "kanban:move", r);
            }
            for (i, name) in names.iter().enumerate() {
                if let Some(r) = house::target_rect(ui.ctx(), &format!("select:kanban_card_column:{name}")) {
                    house::target(ui.ctx(), &format!("kanban:move-to:{i}"), r);
                }
            }
        }
        ui.add_space(house::S);
        let done = f.card.checklist.iter().filter(|(d, _)| *d).count();
        ui.horizontal(|ui| {
            ui.label("Checklist");
            if !f.card.checklist.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.weak(format!("{done}/{}", f.card.checklist.len())));
            }
        });
        let mut remove = None;
        for (i, (done, text)) in f.card.checklist.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(done, "");
                // Leave room for the Remove X: an unbounded field pushed it past the edge (kw104).
                let item = super::kanban_spell::edit_in_row(ui, &format!("checklist:{i}"), text, CHECKLIST_REMOVE_WIDTH);
                house::target(ui.ctx(), &format!("kanban:checklist:{i}"), item.rect);
                let x = blocks::remove_button(ui, look, "Remove checklist item");
                if target(ui, &format!("kanban:checklist-remove:{i}"), x) {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            f.card.checklist.remove(i);
        }
        let add_item = ui.add(house::quiet("+ Add checklist item"));
        if target(ui, "kanban:add-checklist", add_item) {
            f.card.checklist.push((false, String::new()));
        }
    });
    house::target(ui.ctx(), "kanban:card-side", side.response.rect);
}

impl Kanban {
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
        self.epoch = self.epoch.wrapping_add(1);
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let response = match fetch_with_timeout(method, &url, bytes, version, Some(REQUEST_TIMEOUT_MS)).await {
                Ok((200 | 201, headers, bytes)) => finish(headers, bytes),
                Ok((409, _, _)) => Ok(Response::Conflict),
                Ok((status, _, bytes)) => Err(super::said(&serde_json::from_slice(&bytes).unwrap_or_default(), status)),
                Err(error) if error == TIMED_OUT => Ok(Response::TimedOut),
                Err(error) => Err(error),
            };
            *inbox.borrow_mut() = Some(response.unwrap_or_else(Response::Failed));
            ctx.request_repaint();
        });
    }

    fn accept_reply(&mut self, ctx: &egui::Context) {
        let response = self.inbox.borrow_mut().take();
        if let Some(response) = response {
            self.pending = false;
            match response {
                Response::Opened(board, version) => {
                    self.base = Some(board.clone());
                    self.board = Some(board);
                    self.version = version;
                }
                Response::Created(id, name, board, version) => {
                    self.writable = true;
                    set_board_url(Some(&id), false);
                    self.id = id;
                    self.name = name;
                    self.base = Some(board.clone());
                    self.board = Some(board);
                    self.version = version;
                    self.create_in = None;
                }
                Response::Saved(version) => {
                    self.retries = 0;
                    self.version = version;
                    if let Some(saved) = self.saving.take() {
                        // Edits made while the save was out are still unsaved.
                        let same = serde_json::to_vec(&saved).ok() == self.board.as_ref().and_then(|b| serde_json::to_vec(b).ok());
                        self.dirty = !same;
                        self.base = Some(saved);
                    } else {
                        self.dirty = false;
                    }
                }
                Response::Conflict => self.fetch_theirs(ctx),
                Response::Theirs(board, version) => self.merge_in(board, version),
                Response::Failed(error) => self.error = Some(error),
                Response::TimedOut => self.timed_out(ctx),
            }
        }
    }

    /// A request got no answer: keep the change as "unsaved" and let autosave send it again after a
    /// growing pause. Nothing is dropped; `saving` is replaced by the next save.
    fn timed_out(&mut self, ctx: &egui::Context) {
        if self.board.is_none() {
            self.error = Some(format!("{TIMED_OUT}. Reopen the board to try again."));
            return;
        }
        self.retries += 1;
        let wait = retry_delay(self.retries);
        self.retry_at = ctx.input(|i| i.time) + wait;
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }

    /// Whether the user has something on screen that a reload would throw away.
    fn has_local_edit(&self) -> bool {
        let card_edited = match (&self.editor, &self.board) {
            (Some((from, Some(index), _, card)), Some(board)) => {
                board.columns.get(*from).and_then(|c| c.cards.get(*index)).is_none_or(|original| !same_card(original, card))
            }
            (Some((_, None, _, card)), _) => {
                !(card.title.is_empty() && card.description.is_empty() && card.label.is_empty() && card.due.is_empty() && card.checklist.is_empty())
            }
            _ => false,
        };
        self.dirty || self.pending || self.dragging.is_some() || self.renaming.is_some() || self.column.is_some() || card_edited
    }

    /// Swaps in a newer board without touching scroll position, filter or an untouched card dialog.
    fn take_board(&mut self, board: Board, version: String) {
        // An open card panel keeps its (maybe unsaved) text: it follows its card into the new board,
        // or becomes a new card if that card is gone (card #112).
        // Card 172: the panel's copy is merged field by field with the newer card, so the other
        // person's tick, label or due date survives the next Apply.
        if let Some((from, index, to, mut card)) = self.editor.take() {
            let old = self.board.as_ref();
            let place = old.and_then(|old| merge::relocate(old, &board, (from, index, to)));
            match place {
                Some((column, Some(i), _)) => {
                    if let (Some(base), Some(theirs)) = (&self.editor_base, board.columns.get(column).and_then(|c| c.cards.get(i))) {
                        let (merged, clash) = merge::merge_card(base, &card, theirs);
                        if clash {
                            self.notice = Some(format!(
                                "Someone else changed the same lines of the card \"{}\" while you had it open. Both versions are kept: see the [Clash] note in its description.",
                                merged.title
                            ));
                        }
                        card = merged;
                        self.editor_base = Some(theirs.clone());
                    }
                }
                Some((_, None, _)) if index.is_some() => {
                    self.notice = Some(format!(
                        "Someone else deleted the card \"{}\" while you had it open. Apply card adds it back as a new card; close the panel to let it go.",
                        card.title
                    ));
                    self.editor_base = None;
                }
                _ => {}
            }
            self.editor = place.map(|(from, index, to)| (from, index, to, card));
        }
        if self.delete_from_archive.is_some_and(|i| i >= board.archive.len()) {
            self.delete_from_archive = None;
        }
        self.base = Some(board.clone());
        self.board = Some(board);
        self.version = version;
        self.epoch = self.epoch.wrapping_add(1);
        self.reloads += 1;
    }

    /// After a 409: read the newer board so `merge_in` can combine it with this tab's edits.
    fn fetch_theirs(&mut self, ctx: &egui::Context) {
        self.saving = None;
        self.request(ctx, Method::Get, format!("api/files/{}", enc(&self.id)), None, None, |headers, bytes| {
            let version = headers.get("ETag").ok().flatten().ok_or("The board version is unavailable.")?;
            let mut board: Board = serde_json::from_slice(&bytes).map_err(|_| "This file is not a valid Kanban board.")?;
            board.normalize_numbering();
            Ok(Response::Theirs(board, version.trim_matches('"').into()))
        });
    }

    /// Combines someone else's newer board with this tab's unsaved edits (card #112); the result is
    /// saved again by the normal autosave. Nothing either person did is dropped.
    fn merge_in(&mut self, theirs: Board, version: String) {
        let Some(mine) = self.board.clone() else { return self.take_board(theirs, version) };
        let base = self.base.take().unwrap_or_else(|| mine.clone());
        let merged = merge::merge(&base, &mine, &theirs);
        if !merged.conflicts.is_empty() {
            let n = merged.conflicts.len();
            self.notice = Some(format!(
                "Someone else changed the same lines of {} at the same time as you. Both versions are kept: see the [Clash] note in its description.",
                if n == 1 { format!("the card \"{}\"", merged.conflicts[0]) } else { format!("{n} of the same cards") }
            ));
        }
        self.merges += 1;
        // The merge already holds the newer board: no "changed by someone else" banner any more.
        self.remote = None;
        self.take_board(merged.board, version);
        self.base = Some(theirs);
        self.dirty = true;
        self.error = None;
    }

    /// Once every few seconds while the tab is showing: read the board and compare its version.
    /// (Co-editing's live channel only carries spreadsheets, and a board is one small file.)
    fn poll(&mut self, ctx: &egui::Context, now: f64) {
        let idle = self.board.is_some() && !self.landing && !self.id.is_empty() && !self.pending && !self.poll_inflight;
        if !idle || self.remote.is_some() || now - self.last_poll < POLL_SECONDS || tab_hidden() {
            return;
        }
        self.last_poll = now;
        self.poll_inflight = true;
        self.polls += 1;
        let (inbox, ctx, epoch, known) = (self.poll_inbox.clone(), ctx.clone(), self.epoch, self.version.clone());
        let url = format!("api/files/{}", enc(&self.id));
        wasm_bindgen_futures::spawn_local(async move {
            let mut polled = Polled { epoch, version: None, board: None };
            if let Ok((200, headers, bytes)) = fetch_with_timeout(Method::Get, &url, None, None, Some(REQUEST_TIMEOUT_MS)).await
                && let Some(version) = headers.get("ETag").ok().flatten()
            {
                let version: String = version.trim_matches('"').into();
                if version != known {
                    polled.board = serde_json::from_slice::<Board>(&bytes).ok().map(|mut board| {
                        board.normalize_numbering();
                        board
                    });
                }
                polled.version = Some(version);
            }
            *inbox.borrow_mut() = Some(polled);
            ctx.request_repaint();
        });
    }

    fn accept_poll(&mut self) {
        let Some(polled) = self.poll_inbox.borrow_mut().take() else { return };
        self.poll_inflight = false;
        // This tab saved or reopened the board while the read was out: its answer is out of date.
        if polled.epoch != self.epoch || self.pending {
            return;
        }
        if let (Some(version), Some(board)) = (polled.version, polled.board)
            && version != self.version
        {
            let busy = self.editor.is_some() || self.dragging.is_some() || self.renaming.is_some() || self.column.is_some();
            if self.dirty && !busy {
                self.merge_in(board, version);
            } else if self.has_local_edit() {
                self.remote = Some((board, version));
            } else {
                self.take_board(board, version);
            }
        }
    }

    fn reload_remote(&mut self) {
        if let Some((board, version)) = self.remote.take() {
            self.column = None;
            self.renaming = None;
            self.dragging = None;
            self.error = None;
            if self.dirty {
                // Unsaved board edits are merged in, not thrown away (card #112).
                self.merge_in(board, version);
            } else {
                self.take_board(board, version);
            }
        }
    }

    /// For the test hook: what the open board holds and what the live refresh is doing.
    pub(super) fn test_state(&self) -> serde_json::Value {
        let columns = self.board.as_ref().map(|b| {
            b.columns
                .iter()
                .map(|c| {
                    let chips = c.cards.iter().map(|card| card_chips(card, crate::datepicker::today_serial())).collect::<Vec<_>>();
                    serde_json::json!({ "name": c.name, "cards": c.cards.iter().map(|card| card.title.clone()).collect::<Vec<_>>(), "chips": chips })
                })
                .collect::<Vec<_>>()
        });
        serde_json::json!({
            "id": self.id, "name": self.name, "version": self.version, "open": self.board.is_some(), "landing": self.landing,
            "dirty": self.dirty, "pending": self.pending, "cardDialog": self.editor.is_some(),
            "cardWindow": self.card_window.filter(|_| self.editor.is_some()).map(|(w, n, s, narrow)| serde_json::json!({ "rect": rect_json(w), "notes": rect_json(n), "side": rect_json(s), "narrow": narrow })), "askSave": self.ask_save,
            "cardEdit": self.editor.as_ref().map(|(_, index, _, c)| serde_json::json!({
                "new": index.is_none(), "title": c.title, "label": c.label, "due": c.due, "description": c.description,
                "checklist": c.checklist.iter().map(|(done, text)| serde_json::json!({"done": done, "text": text})).collect::<Vec<_>>(),
            })),
            "changedElsewhere": self.remote.is_some(), "merges": self.merges, "notice": self.notice, "polls": self.polls, "reloads": self.reloads,
            "numbering": self.board.as_ref().map(|b| b.numbering), "columnEdit": self.column.is_some(), "archiveOpen": self.archive_open,
            "archived": self.board.as_ref().map(|b| b.archive.iter().map(|c| c.title.clone()).collect::<Vec<_>>()), "confirmDelete": self.delete_from_archive.is_some(), "urlBoard": query_board(), "columns": columns, "spell": super::kanban_spell::test_state(),
        })
    }

    fn open(ctx: &egui::Context, id: &str, name: &str, writable: bool) -> Self {
        let mut app = Self { id: id.into(), name: name.into(), writable, ..Self::default() };
        app.request(ctx, Method::Get, format!("api/files/{}", enc(id)), None, None, |headers, bytes| {
            let version = headers.get("ETag").ok().flatten().ok_or("The board version is unavailable.")?;
            let mut board: Board = serde_json::from_slice(&bytes).map_err(|_| "This file is not a valid Kanban board.")?;
            board.normalize_numbering();
            Ok(Response::Opened(board, version.trim_matches('"').into()))
        });
        app
    }

    fn get_string(value: &serde_json::Value, key: &str) -> Result<String, String> {
        value[key].as_str().filter(|s| !s.is_empty()).map(str::to_string).ok_or_else(|| format!("Missing board {key}."))
    }

    fn create(&mut self, ctx: &egui::Context, folder: &str) {
        let board = Board::default();
        let name = format!("{}.kanban", self.name.trim());
        let url = format!("api/files?name={}&folder={}&as_is=1", enc(&name), enc(folder));
        self.request(ctx, Method::Post, url, serde_json::to_vec(&board).ok(), None, move |_, bytes| {
            let value = serde_json::from_slice(&bytes).map_err(|_| "Could not read the new board details.")?;
            Ok(Response::Created(Self::get_string(&value, "id")?, Self::get_string(&value, "name")?, board, Self::get_string(&value, "version")?))
        });
    }

    fn save(&mut self, ctx: &egui::Context) {
        let Some(board) = &mut self.board else { return };
        for card in board.columns.iter_mut().flat_map(|c| &mut c.cards).chain(&mut board.archive) {
            if card.uid == 0 {
                card.uid = new_uid();
            }
        }
        let Ok(bytes) = serde_json::to_vec(board) else { return };
        self.saving = Some(board.clone());
        self.request(ctx, Method::Put, format!("api/files/{}", enc(&self.id)), Some(bytes), Some(self.version.clone()), |_, bytes| {
            let value = serde_json::from_slice(&bytes).map_err(|_| "Could not read the saved board version.")?;
            Ok(Response::Saved(Self::get_string(&value, "version")?))
        });
    }

    fn save_indicator(&self, ui: &mut Ui) -> bool {
        use starbase_savestate::{SaveInfo, SaveKind, SavePalette, disk_save_icon};
        let kind = if !self.writable {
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
        house::target(ui.ctx(), &format!("kanban:save:{}", kind.word()), icon.response.rect);
        icon.response.clicked() && self.writable && self.dirty && !self.pending
    }

    fn draw_board(&mut self, ui: &mut Ui) {
        let Some(board) = self.board.as_mut() else { return };
        let writable = self.writable && !self.pending;
        let query = self.filter.trim().to_lowercase();
        let pointer = ui.input(|input| input.pointer.interact_pos());
        let released = ui.input(|input| input.pointer.primary_released());
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.dragging = None;
        }
        let mut destination = None;
        let mut rename = None;
        let width = ((ui.available_width() - 72.0) / 3.0).clamp(286.0, 380.0);
        // Drive's "+ New" pill (card 115), worded for the board; above the columns so it never
        // scrolls out of sight on a wide board.
        if writable && super::header::pill_button(ui, "kanban:new-column", "add", "New column").clicked() {
            self.column = Some(ColumnEditor { index: None, name: String::new(), limit: 0, colour: None });
        }
        egui::ScrollArea::horizontal().id_salt("kanban_columns").show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for (index, column) in board.columns.iter().enumerate() {
                    ui.push_id(index, |ui| {
                        let accent = column.colour.map(|[r, g, b]| Color32::from_rgb(r, g, b));
                        let background = accent.map_or_else(theme::drive_surface, |colour| theme::drive_surface().lerp_to_gamma(colour, 0.16));
                        let mut insert = None;
                        let panel = egui::Frame::NONE.fill(background).corner_radius(12).inner_margin(12).show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                ui.horizontal(|ui| {
                                    if writable {
                                        let gear = house::icon_button(ui, "settings", "Column settings", false);
                                        if target(ui, &format!("kanban:column-edit:{index}"), gear) {
                                            self.column = Some(ColumnEditor {
                                                index: Some(index),
                                                name: column.name.clone(),
                                                limit: column.limit.unwrap_or_default(),
                                                colour: column.colour,
                                            });
                                        }
                                        let add = house::icon_button(ui, "add", "Add card", false);
                                        if target(ui, &format!("kanban:add:{index}"), add) {
                                            self.editor = Some((index, None, index, Card::default()));
                                            self.editor_base = None;
                                        }
                                    }
                                    ui.label(RichText::new(&column.name).strong());
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let count = column
                                            .limit
                                            .map_or_else(|| column.cards.len().to_string(), |limit| format!("{}/{limit}", column.cards.len()));
                                        let over = column.limit.is_some_and(|limit| column.cards.len() > limit);
                                        let colour = if over { house::ERROR } else { theme::text_dim() };
                                        let galley = ui.painter().layout_no_wrap(count, egui::FontId::proportional(13.0), colour);
                                        let side = house::BUTTON_HEIGHT - 8.0;
                                        let size = vec2((galley.size().x + 14.0).max(side), side);
                                        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
                                        ui.painter().rect_stroke(
                                            rect,
                                            egui::CornerRadius::same((side / 2.0) as u8),
                                            egui::Stroke::new(1.0, colour),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, colour);
                                        house::target(ui.ctx(), &format!("kanban:count:{index}"), response.rect);
                                    });
                                });
                                let height = (ui.available_height() - 18.0).max(112.0);
                                egui::ScrollArea::vertical().min_scrolled_height(height).max_height(height).show(ui, |ui| {
                                    ui.set_width(width);
                                    ui.set_min_height(height);
                                    for (card_index, card) in column.cards.iter().enumerate() {
                                        if !card.matches(&query) {
                                            continue;
                                        }
                                        let position = (index, card_index);
                                        let can_drag = writable && self.renaming.is_none();
                                        let tile = ui
                                            .push_id(card_index, |ui| {
                                                egui::Frame::NONE
                                                    .fill(theme::card())
                                                    .corner_radius(8)
                                                    .inner_margin(7)
                                                    .show(ui, |ui| {
                                                        ui.set_width(width - 14.0);
                                                        ui.horizontal(|ui| {
                                                            let grip = drag_grip(ui, can_drag);
                                                            house::target(ui.ctx(), &format!("kanban:grip:{index}:{card_index}"), grip.rect);
                                                            if can_drag && grip.drag_started() {
                                                                self.dragging = Some(position);
                                                            }
                                                            let title_size = vec2((ui.available_width() - 42.0).max(38.0), 28.0);
                                                            if let Some((editing, text)) = self.renaming.as_mut().filter(|(p, _)| *p == position) {
                                                                let edit = ui.add_sized(title_size, egui::TextEdit::singleline(text));
                                                                house::target(ui.ctx(), "kanban:inline-title", edit.rect);
                                                                if !edit.has_focus() && !edit.lost_focus() {
                                                                    edit.request_focus();
                                                                }
                                                                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                                                    rename = Some((*editing, None));
                                                                } else if edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                                                    rename = Some((*editing, Some(text.trim().to_string())));
                                                                }
                                                            } else {
                                                                let title = if let Some(number) = card.number.filter(|_| board.numbering) {
                                                                    format!("#{number} {}", card.title)
                                                                } else {
                                                                    card.title.clone()
                                                                };
                                                                let response = ui
                                                                    .allocate_ui_with_layout(
                                                                        title_size,
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| ui.add(egui::Label::new(&title).truncate().sense(egui::Sense::click())),
                                                                    )
                                                                    .inner;
                                                                house::target(ui.ctx(), &format!("kanban:card:{index}:{card_index}"), response.rect);
                                                                if writable && response.double_clicked() {
                                                                    self.renaming = Some((position, card.title.clone()));
                                                                }
                                                            }
                                                            let expand = house::icon_button(ui, "expand_more", "Expand card", false);
                                                            if target(ui, &format!("kanban:expand:{index}:{card_index}"), expand) {
                                                                self.editor = Some((index, Some(card_index), index, card.clone()));
                                                                self.editor_base = Some(card.clone());
                                                            }
                                                        });
                                                        if !card.description.trim().is_empty() {
                                                            let mut preview = egui::text::LayoutJob::simple(
                                                                card.description.trim().into(),
                                                                egui::TextStyle::Body.resolve(ui.style()),
                                                                theme::text_dim(),
                                                                ui.available_width(),
                                                            );
                                                            preview.wrap.max_rows = 2;
                                                            let galley = ui.fonts_mut(|fonts| fonts.layout_job(preview));
                                                            let elided = galley.elided;
                                                            let response = ui.label(galley);
                                                            let kind = if elided { "description-elided" } else { "description" };
                                                            house::target(ui.ctx(), &format!("kanban:{kind}:{index}:{card_index}"), response.rect);
                                                        }
                                                        if !card.label.is_empty() || !card.due.is_empty() || !card.checklist.is_empty() {
                                                            ui.horizontal_wrapped(|ui| {
                                                                ui.spacing_mut().item_spacing =
                                                                    vec2(starbase_design::current::space::S, starbase_design::current::space::XS);
                                                                let look = theme::look();
                                                                let at = |ui: &Ui, part: &str, r: egui::Response| {
                                                                    house::target(
                                                                        ui.ctx(),
                                                                        &format!("kanban:chip-{part}:{index}:{card_index}"),
                                                                        r.rect,
                                                                    );
                                                                };
                                                                if !card.label.is_empty() {
                                                                    let r = blocks::label_chip(ui, card.label.trim(), None);
                                                                    at(ui, "label", r);
                                                                }
                                                                let due = starbase_design::days::due(&card.due, crate::datepicker::today_serial());
                                                                if let Some(r) = blocks::due_chip(ui, look, due.as_ref()) {
                                                                    at(ui, "due", r);
                                                                }
                                                                if !card.checklist.is_empty() {
                                                                    let words = format!(
                                                                        "{}/{}",
                                                                        card.checklist.iter().filter(|(done, _)| *done).count(),
                                                                        card.checklist.len()
                                                                    );
                                                                    let r = blocks::icon_chip(
                                                                        ui,
                                                                        look,
                                                                        blocks::ChipIcon::Check,
                                                                        &words,
                                                                        blocks::ChipTone::Plain,
                                                                    )
                                                                    .on_hover_text("Checklist items done");
                                                                    at(ui, "checklist", r);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .response
                                                    .rect
                                            })
                                            .inner;
                                        let visible = tile.intersect(ui.clip_rect());
                                        house::target(ui.ctx(), &format!("kanban:tile:{index}:{card_index}"), visible);
                                        if pointer.is_some_and(|p| visible.contains(p)) {
                                            insert = Some(card_index);
                                        }
                                    }
                                });
                            });
                        });
                        if writable {
                            let zone = panel.response;
                            house::target(ui.ctx(), &format!("kanban:drop:{index}"), zone.rect);
                            if self.dragging.is_some() && pointer.is_some_and(|p| zone.rect.intersect(ui.clip_rect()).contains(p)) {
                                ui.painter().rect_stroke(
                                    zone.rect,
                                    12,
                                    egui::Stroke::new(2.0, accent.unwrap_or(theme::text_dim())),
                                    egui::StrokeKind::Inside,
                                );
                                destination = Some((index, insert.unwrap_or(column.cards.len())));
                            }
                        }
                    });
                }
            });
        });
        if released {
            if let (Some(source), Some(target)) = (self.dragging.take(), destination) {
                board.move_card(source, target);
                self.dirty = true;
            }
        } else if !ui.input(|input| input.pointer.primary_down()) {
            self.dragging = None;
        }
        if let Some(((column, card), title)) = rename {
            if let Some(title) = title.filter(|title| !title.is_empty()) {
                board.columns[column].cards[card].title = title;
                self.dirty = true;
            }
            self.renaming = None;
        }
    }

    /// The card details, in the shared large card window (card 171; was a side panel, card #54).
    fn edit_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let (Some(board), Some((from, index, to, card))) = (&mut self.board, &mut self.editor) else {
            self.ask_save = false;
            super::kanban_spell::clear();
            return;
        };
        let has_remote = self.remote.is_some();
        let writable = self.writable;
        let look = theme::look();
        let mut flow = CardFlow { board, card, index: *index, to, save: false, trash: false, reload: false };
        let out = blocks::big_dialog(
            ctx,
            look,
            CARD_WINDOW,
            "card",
            &mut flow,
            |ui, f| {
                ui.add_enabled_ui(writable, |ui| {
                    let title = super::kanban_spell::edit(ui, "title", &mut f.card.title, super::kanban_spell::Kind::Title);
                    house::target(ui.ctx(), "kanban:card-title", title.rect);
                });
            },
            |ui, f| {
                house::menu(ui, 200.0);
                if f.index.is_some() && writable {
                    let row = blocks::menu_row_danger(ui, look, None, "Archive card", "", true);
                    if target(ui, "kanban:card-menu-archive", row) {
                        f.trash = true;
                        ui.close();
                    }
                } else {
                    blocks::menu_row(ui, look, None, "Nothing here yet", "", false);
                }
            },
            |ui, f| card_notes(ui, f, writable),
            |ui, f| card_side(ui, f, writable),
            |ui, f| {
                let left = f.index.is_some().then_some("Archive card");
                let (archive, save) = blocks::split_footer(ui, look, left, "Save", writable && !f.card.title.trim().is_empty());
                house::target(ui.ctx(), "kanban:save-card", save.rect);
                house::target(ui.ctx(), "kanban:apply-card", save.rect);
                f.save |= save.clicked();
                if let Some(a) = archive {
                    house::target(ui.ctx(), "kanban:archive-card", a.rect);
                    f.trash |= a.clicked();
                }
                // Below the buttons, never above: a newer board turning up must not move "Save"
                // out from under the pointer (card #112: the click then missed, about 1 run in 5).
                f.reload = remote_note(ui, has_remote);
            },
        );
        house::target(ctx, "kanban:card-close", out.close.rect);
        house::target(ctx, "kanban:card-menu", out.more.rect);
        house::target(ctx, "kanban:card-window", out.rect);
        house::target(ctx, "kanban:card-panel", out.rect);
        let notes = house::target_rect(ctx, "kanban:card-description").unwrap_or(egui::Rect::NOTHING);
        self.card_window = Some((out.rect, notes, out.side, out.narrow));
        let (mut save, trash, reload) = (flow.save, flow.trash, flow.reload);
        let mut close = false;
        if self.ask_save {
            let (answer, dismissed, rects) = blocks::choice_dialog(
                ctx,
                look,
                "kanban-ask-save",
                "Save changes?",
                "This card has changes that are not saved yet.",
                &["Discard", "Save"],
            );
            if let [discard, keep] = rects[..] {
                house::target(ctx, "kanban:ask-discard", discard);
                house::target(ctx, "kanban:ask-save", keep);
            }
            match answer {
                Some(0) => close = true,
                Some(_) => save = !card.title.trim().is_empty(),
                None => {}
            }
            if answer.is_some() || dismissed {
                self.ask_save = false;
            }
        } else if out.dismiss {
            let unchanged = match *index {
                Some(i) => *from == *to && board.columns[*from].cards.get(i).is_some_and(|c| same_card(c, card)),
                None => card.title.trim().is_empty() && card.description.trim().is_empty() && card.checklist.is_empty(),
            };
            if unchanged || !writable {
                close = true
            } else {
                self.ask_save = true;
            }
        }
        if reload {
            self.reload_remote();
            return;
        }
        if save {
            if let Some(index) = *index {
                if *from == *to {
                    board.columns[*from].cards[index] = card.clone();
                } else {
                    board.columns[*from].cards.remove(index);
                    board.columns[*to].cards.push(card.clone());
                }
            } else {
                board.columns[*to].cards.push(card.clone());
            }
            if board.numbering {
                board.number_cards();
            }
            self.dirty = true;
        }
        if trash && let Some(i) = *index {
            board.archive.push(board.columns[*from].cards.remove(i));
            self.dirty = true;
        }
        if close || save || trash {
            self.editor = None;
            self.ask_save = false;
        }
    }

    fn column_ui(&mut self, ctx: &egui::Context) {
        let (Some(board), Some(ColumnEditor { index, name, limit, colour })) = (&mut self.board, &mut self.column) else { return };
        let mut close = false;
        let mut save = false;
        let mut remove = false;
        let mut shift = None;
        let has_remote = self.remote.is_some();
        let mut reload = false;
        house::dialog(ctx, "kanban_column", 360.0, "Column", Some(&mut close), |ui| {
            if has_remote {
                ui.label("Board changed by someone else. Your edits are kept until you reload.");
                let button = ui.add(blocks::secondary_button(theme::look(), "Reload"));
                if target(ui, "kanban:reload-dialog", button) {
                    reload = true;
                }
                ui.separator();
            }
            ui.label("Name");
            house::text_box(ui, "kanban:column-name", name, "");
            ui.horizontal(|ui| {
                ui.label("Work in progress limit");
                ui.add(egui::DragValue::new(limit).range(0..=999));
            });
            house::note(ui, "Use 0 for no limit.");
            ui.label("Column colour");
            ui.horizontal_wrapped(|ui| {
                let default = ui.selectable_label(colour.is_none(), "Default");
                if target(ui, "kanban:colour:default", default) {
                    *colour = None;
                }
                for (label, rgb) in COLUMN_COLOURS {
                    let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let choice = ui.add(egui::Button::new(RichText::new("●").color(fill)).selected(*colour == Some(rgb))).on_hover_text(label);
                    if target(ui, &format!("kanban:colour:{label}"), choice) {
                        *colour = Some(rgb);
                    }
                }
            });
            if let Some(i) = *index {
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 0, house::quiet("Move left")).clicked() {
                        shift = Some(i - 1);
                    }
                    if ui.add_enabled(i + 1 < board.columns.len(), house::quiet("Move right")).clicked() {
                        shift = Some(i + 1);
                    }
                    remove =
                        ui.add_enabled(board.columns.len() > 1 && board.columns[i].cards.is_empty(), house::quiet("Remove empty column")).clicked();
                });
            }
            ui.add_space(house::M);
            let hits = blocks::dialog_footer(ui, theme::look(), &["Apply column"], !name.trim().is_empty());
            house::target(ui.ctx(), "kanban:column-apply", hits[0].rect);
            save = hits[0].clicked();
        });
        if reload {
            self.reload_remote();
            return;
        }
        if save {
            let limit = (*limit != 0).then_some(*limit);
            if let Some(i) = *index {
                board.columns[i].name = name.trim().into();
                board.columns[i].limit = limit;
                board.columns[i].colour = *colour;
            } else {
                board.columns.push(Column { name: name.trim().into(), limit, colour: *colour, cards: Vec::new() });
            }
        }
        if let Some(i) = *index {
            if let Some(target) = shift {
                board.columns.swap(i, target);
            }
            if remove {
                board.columns.remove(i);
            }
        }
        self.dirty |= save || remove || shift.is_some();
        if close || save || remove || shift.is_some() || starbase_design::typing::escape_pressed(ctx) {
            self.column = None;
        }
    }

    fn archive_ui(&mut self, ui: &mut Ui) {
        let Some(board) = &mut self.board else { return };
        let look = theme::look();
        if board.archive.is_empty() {
            let top = ui.cursor().min;
            house::empty_state(ui, None, "No archived cards", "Cards you archive wait here until you restore or delete them.", None);
            house::target(ui.ctx(), "kanban:archive-empty", egui::Rect::from_min_max(top, ui.cursor().min.max(top + egui::vec2(1.0, 1.0))));
            return;
        }
        let mut restore = None;
        let can_edit = self.writable && !self.pending;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, card) in board.archive.iter().enumerate() {
                let label = match card.number.filter(|_| board.numbering) {
                    Some(number) => format!("#{number}  {}", card.title),
                    None => card.title.clone(),
                };
                let row = blocks::list_row(ui, look, &label, None, false);
                house::target(ui.ctx(), &format!("kanban:archived:{index}"), row.rect);
                if !can_edit {
                    continue;
                }
                let area = row.rect.shrink2(vec2(18.0, 0.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = house::S;
                    let delete = ui.add(egui::Button::new(egui::RichText::new("Delete forever").color(house::ERROR)).frame(false));
                    if target(ui, &format!("kanban:delete:{index}"), delete) {
                        self.delete_from_archive = Some(index);
                    }
                    if let Some(first) = board.columns.first() {
                        let button = ui.add(blocks::secondary_button(look, &format!("Restore to {}", first.name)));
                        if target(ui, &format!("kanban:restore:{index}"), button) {
                            restore = Some(index);
                        }
                    }
                });
            }
        });
        if let Some(index) = restore {
            board.columns[0].cards.push(board.archive.remove(index));
            self.dirty = true;
        }
    }

    fn confirm_delete(&mut self, ctx: &egui::Context) {
        let (Some(index), Some(board)) = (self.delete_from_archive, &mut self.board) else { return };
        let title = board.archive[index].title.clone();
        match house::confirm(ctx, "kanban_delete", "Delete archived card?", &title, "Delete forever") {
            blocks::Confirm::Yes => {
                board.archive.remove(index);
                self.dirty = true;
                self.delete_from_archive = None;
            }
            blocks::Confirm::Cancel => self.delete_from_archive = None,
            blocks::Confirm::Open => {}
        }
    }

    /// Returns a workspace destination after pending board edits finish.
    fn ui(&mut self, ui: &mut Ui, photos: bool, root: Option<&str>, boards: &[&FileRow]) -> Option<Workspace> {
        let reply_ctx = ui.ctx().clone();
        self.accept_reply(&reply_ctx);
        self.accept_poll();
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.poll(&ctx, now);
        if self.board.is_some() && !self.landing {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        let mut exit = None;
        let mut open = None;
        let mut save = false;
        egui::Panel::top("kanban_header")
            .show_separator_line(false)
            .exact_size(super::TOP)
            .frame(egui::Frame::NONE.fill(theme::page()).inner_margin(egui::Margin::symmetric(16, 0)))
            .show(ui, |ui| {
                // The same top bar as Drive and Photos (card 213): logo, search box and picture
                // stay in place when switching apps.
                self.top = Some(header::app_bar(
                    ui,
                    self,
                    "kanban",
                    |k, ui| exit = header::workspace(ui, Workspace::Kanban, photos, !k.pending),
                    |k, ui| {
                        if k.board.is_some() || k.landing {
                            let hint = if k.landing { "Find boards" } else { "Filter cards" };
                            header::search(ui, &mut k.filter, "kanban_search", hint, "kanban:search");
                        }
                    },
                    |k, ui| {
                        crate::account::me_ui(ui);
                        if k.board.is_some() {
                            save = k.save_indicator(ui);
                        }
                    },
                ));
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::card()).corner_radius(16).inner_margin(egui::Margin::symmetric(24, 16)))
            .show(ui, |ui| {
                if let Some(error) = &self.error {
                    ui.colored_label(house::ERROR, error);
                }
                if let Some(notice) = &self.notice
                    && merge_notice(ui, notice)
                {
                    self.notice = None;
                }
                if self.remote.is_some() {
                    ui.horizontal(|ui| {
                        ui.label("Board changed by someone else. Your edits are kept until you reload.");
                        let reload = ui.button("Reload");
                        if target(ui, "kanban:reload", reload) {
                            self.reload_remote();
                        }
                    });
                }
                if self.pending {
                    ui.spinner();
                }
                if self.landing {
                    // The top bar already says "Kanban": no second page title repeating it (card #70).
                    let look = theme::look();
                    let new = ui.add_enabled(root.is_some(), blocks::primary_button(look, "New board"));
                    if target(ui, "kanban:new-board", new) {
                        self.landing = false;
                        self.create_in = root.map(str::to_string);
                    }
                    let query = self.filter.trim().to_lowercase();
                    ui.add_space(house::M);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for file in boards.iter().filter(|file| file.name.to_lowercase().contains(&query)) {
                            let title = file.name.strip_suffix(".kanban").unwrap_or(&file.name);
                            let row = blocks::list_row(ui, look, title, Some(&file.folder), false);
                            if target(ui, &format!("kanban:open:{}", file.id), row) {
                                open = Some(*file);
                            }
                        }
                    });
                    if boards.is_empty() {
                        blocks::empty_state(ui, look, "No Kanban boards yet", "Make one with New board.", None);
                    }
                    return;
                }
                if let Some(folder) = self.create_in.clone() {
                    ui.label("Board name");
                    house::text_box(ui, "kanban:board-name", &mut self.name, "");
                    let create = ui.add_enabled(!self.pending && !self.name.trim().is_empty(), blocks::primary_button(theme::look(), "Create board"));
                    if target(ui, "kanban:create", create) {
                        self.create(&ctx, &folder);
                    }
                }
                if self.board.is_some() {
                    ui.horizontal(|ui| {
                        ui.heading(self.name.strip_suffix(".kanban").unwrap_or(&self.name));
                        let board = self.board.as_mut().unwrap();
                        if !self.pending && self.writable {
                            // "Number cards" is a choice for this board: a ticked row in the board's "..." menu.
                            let look = theme::look();
                            let more = match crate::icons::icon("more_vert") {
                                Some(img) => ui.add(blocks::quiet_button(look, Some(img), "", false)),
                                None => ui.add(blocks::quiet_button(look, None, "More", false)),
                            };
                            house::target(ui.ctx(), "kanban:board-menu", more.rect);
                            let mut toggled = false;
                            egui::Popup::menu(&more).show(|ui| {
                                house::menu(ui, 220.0);
                                // Unticked rows keep the label in line with the ticked one (as house::menu_row does).
                                let row = match crate::icons::icon("check").filter(|_| board.numbering) {
                                    Some(tick) => blocks::menu_row(ui, look, Some(tick), "Number cards", "", true),
                                    None => blocks::menu_row(ui, look, None, "       Number cards", "", true),
                                };
                                house::target(ui.ctx(), "kanban:numbering", row.rect);
                                house::target(ui.ctx(), "Number cards", row.rect);
                                if row.clicked() {
                                    toggled = true;
                                    ui.close();
                                }
                            });
                            if toggled {
                                board.numbering = !board.numbering;
                                board.normalize_numbering();
                                self.dirty = true;
                            }
                        }
                        let archive = ui.selectable_label(self.archive_open, format!("Archive ({})", board.archive.len()));
                        if target(ui, "kanban:archive", archive) {
                            self.archive_open = !self.archive_open;
                        }
                    });
                }
                if self.archive_open {
                    self.archive_ui(ui);
                } else {
                    self.draw_board(ui);
                }
            });
        if let Some(file) = open {
            set_board_url(Some(&file.id), true);
            *self = Kanban::open(&ctx, &file.id, &file.name, super::may_edit(&file.role));
        }
        self.edit_ui(ui);
        self.column_ui(&ctx);
        self.confirm_delete(&ctx);
        if self.dirty
            && let Some(destination) = exit.take()
        {
            if self.error.is_none() {
                self.leave_after_save = Some(destination);
            } else {
                self.confirm_close = Some(destination);
            }
        }
        if let Some(destination) = self.leave_after_save
            && !self.pending
        {
            if !self.dirty {
                return Some(destination);
            }
            if self.error.is_some() {
                self.leave_after_save = None;
                self.confirm_close = Some(destination);
            }
        }
        if self.dirty && !self.pending && ((self.error.is_none() && ctx.input(|i| i.time) >= self.retry_at) || save) {
            self.save(&ctx);
        }
        if let Some(destination) = self.confirm_close {
            let mut close = false;
            let mut keep = false;
            house::dialog(&ctx, "kanban_leave", 360.0, "Unsaved board changes", Some(&mut close), |ui| {
                ui.label("Discard your unsaved changes and switch apps?");
                if ui.button("Discard changes").clicked() {
                    exit = Some(destination);
                }
                keep = ui.button("Keep editing").clicked();
            });
            if close || exit.is_some() || keep {
                self.confirm_close = None;
            }
        }
        exit
    }
}

impl Home {
    pub(super) fn show_kanban_picker(&mut self) {
        set_board_url(None, false);
        self.kanban = Some(Kanban { landing: true, ..Kanban::default() });
    }

    /// At start-up: remember the board the address names; it opens once the file list has arrived.
    pub(super) fn boot_board(&mut self, ctx: &egui::Context) {
        self.pending_board = query_board();
        listen_for_history(ctx);
    }

    /// Opens the board from the address bar as soon as the list says whether it exists and is writable.
    pub(super) fn open_pending_board(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.pending_board.take()
            && !self.open_kanban(ctx, &id)
        {
            set_board_url(None, false);
        }
    }

    /// Back or Forward: show the board the address now names, or the board list when it names none.
    pub(super) fn follow_history(&mut self, ctx: &egui::Context) {
        if !POPPED.with(|p| p.replace(false)) {
            return;
        }
        match (query_board(), self.kanban.as_ref()) {
            (Some(id), Some(open)) if open.id == id => {}
            (Some(id), _) => {
                if !self.open_kanban(ctx, &id) {
                    set_board_url(None, false);
                }
            }
            (None, Some(open)) if open.board.is_some() || open.pending => {
                self.show_kanban_picker();
                self.refresh(ctx);
            }
            (None, _) => {}
        }
    }

    pub(super) fn kanban_ui(&mut self, ui: &mut Ui) {
        let photos = self.can_open_photos();
        let root = self.mine_root().map(str::to_string);
        let mut boards = Vec::new();
        if self.kanban.as_ref().is_some_and(|board| board.landing) {
            boards.extend(self.files.iter().filter(|f| is_board(&f.name) && self.drive_path(&f.folder)));
            boards.sort_unstable_by(|a, b| a.name.cmp(&b.name).then(a.folder.cmp(&b.folder)));
        }
        theme::sync_dark(ui.ctx(), theme::drive_dark());
        let Some(board) = self.kanban.as_mut() else { return };
        let next = board.ui(ui, photos, root.as_deref(), &boards);
        self.top_shown = board.top;
        if let Some(next) = next {
            self.kanban = None;
            set_board_url(None, false);
            self.switch_workspace(ui.ctx(), next);
            self.refresh(ui.ctx());
        }
    }

    pub(super) fn new_kanban(&mut self, folder: &str) {
        set_board_url(None, false);
        self.kanban = Some(Kanban { create_in: Some(folder.into()), writable: true, ..Kanban::default() });
    }

    /// Opens without touching the address: used at start-up and by Back/Forward, where the address already names the board.
    pub(super) fn open_kanban(&mut self, ctx: &egui::Context, id: &str) -> bool {
        let Some(file) = self.file(id).filter(|file| is_board(&file.name)) else { return false };
        self.kanban = Some(Kanban::open(ctx, id, &file.name, super::may_edit(&file.role)));
        true
    }
}

impl Card {
    /// Search filter (lower-cased query): text in the title, description or label, or the card's
    /// number typed as `120` or `#120` (card #120).
    fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let number = query.strip_prefix('#').unwrap_or(query).trim();
        if !number.is_empty() && self.number.is_some_and(|n| number.parse::<u64>() == Ok(n)) {
            return true;
        }
        [&self.title, &self.description, &self.label].iter().any(|text| text.to_lowercase().contains(query))
    }
}

/// For the test hook: the chips a card face shows (label colour, due words and tone, checklist).
fn card_chips(card: &Card, today: i64) -> serde_json::Value {
    let label = card.label.trim();
    let due = starbase_design::days::due(&card.due, today);
    let tone = match &due {
        Some(starbase_design::days::Due::Today) => "today",
        Some(starbase_design::days::Due::Overdue(_)) => "overdue",
        Some(starbase_design::days::Due::Unknown(_)) => "unknown",
        Some(_) => "later",
        None => "",
    };
    serde_json::json!({
        "label": label,
        "labelColour": if label.is_empty() { "" } else { blocks::LABEL_COLOURS[blocks::chip::label_colour_index(label, None)].name },
        "due": due.map(|d| d.words()).unwrap_or_default(),
        "dueTone": tone,
        "checklist": if card.checklist.is_empty() { String::new() } else { format!("{}/{}", card.checklist.iter().filter(|(done, _)| *done).count(), card.checklist.len()) },
    })
}

#[cfg(test)]
mod search_tests {
    use super::*;

    /// Card #120: a card is found by its number, with or without '#', and by text as before.
    #[test]
    fn search_finds_card_by_number() {
        let card = Card { title: "Kanban search".into(), number: Some(120), description: "Find it".into(), ..Default::default() };
        for (query, found) in [
            ("120", true),
            ("#120", true),
            ("# 120", true),
            ("12", false),
            ("121", false),
            ("#", false),
            ("kanban", true),
            ("find", true),
            ("", true),
            ("zzz", false),
        ] {
            assert_eq!(card.matches(query), found, "query {query:?}");
        }
        let unnumbered = Card { title: "Old".into(), ..Default::default() };
        assert!(!unnumbered.matches("120"));
    }
}

#[cfg(test)]
mod panel_layout_tests {
    use super::*;
    use egui_kittest::Harness;

    fn kanban() -> std::cell::RefCell<Kanban> {
        let mut k = Kanban::default();
        let mut board = Board::default();
        board.columns[0].cards.push(Card { uid: 1, title: "Shared".into(), description: "line\n".repeat(200), ..Card::default() });
        let card = board.columns[0].cards[0].clone();
        k.board = Some(board);
        k.writable = true;
        k.editor = Some((0, Some(0), 0, card));
        std::cell::RefCell::new(k)
    }

    /// (window, archive, save, notes box, right column) rects after the layout settled at this window size.
    fn rects(k: &std::cell::RefCell<Kanban>, w: f32, h: f32) -> [egui::Rect; 5] {
        let seen = std::cell::RefCell::new([egui::Rect::NOTHING; 5]);
        let mut harness = Harness::builder().with_size(vec2(w, h)).build_ui(|ui| {
            k.borrow_mut().edit_ui(ui);
            let c = ui.ctx();
            let get = |n: &str| house::target_rect(c, n).unwrap_or(egui::Rect::NOTHING);
            *seen.borrow_mut() = [
                get("kanban:card-window"),
                get("kanban:archive-card"),
                get("kanban:save-card"),
                get("kanban:card-description"),
                get("kanban:card-side"),
            ];
        });
        harness.run();
        harness.run();
        *seen.borrow()
    }

    /// Card 171: the card opens as a large centred window (80% wide, at most 1000, 85% high) with
    /// the notes box filling the left part down to the pinned bottom row and the fields in a right
    /// column; below 700 px it fills the window with the fields under the notes.
    #[test]
    fn card_window_layout() {
        for (w, h) in [(1280.0, 800.0), (1920.0, 1080.0), (1280.0, 720.0), (640.0, 480.0)] {
            let k = kanban();
            let [win, archive, save, notes, side] = rects(&k, w, h);
            assert!(win.width() > 0.0, "window drawn at {w}x{h}");
            for (name, r) in [("Archive card", archive), ("Save", save)] {
                assert!(r.width() > 0.0 && win.contains_rect(r), "{name} outside the window at {w}x{h}: {r:?} in {win:?}");
                assert!(r.bottom() <= h, "{name} below the browser window at {w}x{h}");
            }
            assert!(archive.center().x < win.center().x && save.center().x > win.center().x, "Archive left, Save right at {w}x{h}");
            assert!(notes.height() >= 140.0 - 1.0, "notes box under six lines at {w}x{h}: {notes:?}");
            if w >= 700.0 {
                assert!((win.width() - (w * 0.8).min(1000.0)).abs() < 2.0, "width at {w}x{h}: {win:?}");
                assert!((win.height() - h * 0.85).abs() < 2.0, "height at {w}x{h}: {win:?}");
                assert!((win.center() - egui::pos2(w / 2.0, h / 2.0)).length() < 2.0, "centred at {w}x{h}");
                assert!(side.left() > notes.right(), "right column beside the notes at {w}x{h}: {side:?} {notes:?}");
                assert!((side.width() - 280.0).abs() < 2.0, "right column 280 wide: {side:?}");
                let gap = archive.top() - notes.bottom();
                assert!((0.0..60.0).contains(&gap), "notes box not down to the bottom row at {w}x{h}: gap {gap}");
                assert!(notes.width() > win.width() * 0.55, "notes take about two thirds at {w}x{h}: {notes:?}");
            } else {
                assert_eq!(win, egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h)), "full window at {w}x{h}");
                assert!(side.top() > notes.top(), "fields under the notes at {w}x{h}");
            }
            if (w, h) == (1280.0, 800.0) {
                assert!((notes.width() - 650.0).abs() < 30.0 && (notes.height() - 470.0).abs() < 40.0, "notes box about 650x470: {notes:?}");
            }
        }
    }

    /// Closing with unsaved edits asks "Save changes?"; Discard closes and keeps the board as it was.
    #[test]
    fn unsaved_edits_ask_before_closing() {
        let k = kanban();
        let mut harness = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui(|ui| {
            k.borrow_mut().edit_ui(ui);
        });
        harness.run();
        k.borrow_mut().editor.as_mut().unwrap().3.title = "Changed".into();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(k.borrow().ask_save && k.borrow().editor.is_some(), "Escape with edits should ask first");
        let discard = house::target_rect(&harness.ctx, "kanban:ask-discard").expect("Discard drawn");
        let at = discard.center();
        harness.event(egui::Event::PointerMoved(at));
        harness.run();
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            harness.run();
        }
        assert!(k.borrow().editor.is_none(), "Discard should close the card");
        assert_eq!(k.borrow().board.as_ref().unwrap().columns[0].cards[0].title, "Shared", "Discard kept the edit");
    }

    /// Escape in a text box leaves the box only; with nothing focused it still closes the panel.
    #[test]
    fn escape_in_a_box_keeps_the_panel_open() {
        let k = kanban();
        let mut harness = Harness::builder().with_size(vec2(1280.0, 720.0)).build_ui(|ui| {
            k.borrow_mut().edit_ui(ui);
        });
        harness.run();
        harness.ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with(("kanban_field", "description"))));
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(k.borrow().editor.is_some(), "Escape in the notes closed the card window");
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(k.borrow().editor.is_none(), "Escape with nothing focused should close the panel");
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;

    /// Card #112: at 640 and 400 px the merge note wraps and Dismiss stays inside the window.
    #[test]
    fn merge_notice_wraps_and_dismiss_reachable() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let text = "Someone else changed the card \"A fairly long card title here\" at the same time as you. Both versions are kept: yours is the card marked \"(your copy)\".";
        for width in [640.0, 400.0] {
            let mut h = Harness::builder().with_size(vec2(width, 300.0)).build_ui(|ui| {
                merge_notice(ui, text);
            });
            h.run();
            let r = h.get_by_label("Dismiss note").rect();
            assert!(r.right() <= width && r.left() >= 0.0, "Dismiss off screen at {width}: {r:?}");
        }
    }

    /// Card #112: a newer board arriving while the card panel is open must not move "Apply card".
    /// Real input clicked Apply in the same moment the poll landed and missed about 1 run in 5.
    #[test]
    fn newer_board_does_not_move_apply_card() {
        use egui_kittest::Harness;
        let mut k = Kanban::default();
        let mut board = Board::default();
        board.columns[0].cards.push(Card { uid: 1, title: "Shared".into(), ..Card::default() });
        let card = board.columns[0].cards[0].clone();
        k.board = Some(board.clone());
        k.writable = true;
        k.editor = Some((0, Some(0), 0, card));
        let k = std::cell::RefCell::new(k);
        let seen = std::cell::RefCell::new((None, None));
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui(|ui| {
            k.borrow_mut().edit_ui(ui);
            let ctx = ui.ctx();
            *seen.borrow_mut() = (house::target_rect(ctx, "kanban:apply-card"), house::target_rect(ctx, "kanban:reload-dialog"));
        });
        h.run();
        let before = seen.borrow().0.expect("apply drawn");
        k.borrow_mut().remote = Some((board, "v2".into()));
        h.run();
        let (after, reload) = *seen.borrow();
        assert_eq!(Some(before), after, "Apply card moved when the newer board arrived");
        assert!(reload.is_some(), "Reload offered");
    }

    /// Card 172: Ben ticks an item while Ada has the card open and edits its title. A newer board
    /// arriving must merge into her panel, so her Apply keeps his tick.
    #[test]
    fn open_panel_merges_newer_board_then_apply_keeps_both() {
        let mut k = Kanban::default();
        let open = Card { uid: 7, title: "Plan".into(), checklist: vec![(false, "Invite".into())], description: "a\nb".into(), ..Card::default() };
        let mut board = Board::default();
        board.columns[0].cards.push(open.clone());
        k.board = Some(board.clone());
        k.editor = Some((0, Some(0), 0, Card { title: "Plan trip".into(), description: "A\nb".into(), ..open.clone() }));
        k.editor_base = Some(open.clone());
        let mut newer = board.clone();
        newer.columns[0].cards[0].checklist[0].0 = true;
        newer.columns[0].cards[0].description = "a\nB".into();
        k.take_board(newer, "v2".into());
        let (_, index, _, card) = k.editor.as_ref().expect("panel stays open");
        assert_eq!(*index, Some(0));
        assert_eq!((card.title.as_str(), card.checklist[0].0, card.description.as_str()), ("Plan trip", true, "A\nB"));
        assert!(k.notice.is_none(), "no clash: {:?}", k.notice);
        // A second newer board (nothing else changed) leaves her edits alone: the base moved on.
        let again = k.board.clone().unwrap();
        k.take_board(again, "v3".into());
        assert_eq!(k.editor.as_ref().unwrap().3.title, "Plan trip");
        assert!(k.editor.as_ref().unwrap().3.checklist[0].0);
    }

    /// Card 172: the open card was deleted by someone else: a clear message, the text is kept.
    #[test]
    fn open_card_deleted_elsewhere_says_so() {
        let mut k = Kanban::default();
        let open = Card { uid: 7, title: "Gone".into(), ..Card::default() };
        let mut board = Board::default();
        board.columns[0].cards.push(open.clone());
        k.board = Some(board.clone());
        k.editor = Some((0, Some(0), 0, open.clone()));
        k.editor_base = Some(open);
        board.columns[0].cards.clear();
        k.take_board(board, "v2".into());
        assert_eq!(k.editor.as_ref().map(|e| (e.1, e.3.title.clone())), Some((None, "Gone".into())));
        assert!(k.notice.as_deref().is_some_and(|n| n.contains("deleted the card \"Gone\"")), "{:?}", k.notice);
    }

    /// The board's New column button is Drive's "+ New" pill (card 115) and opens the column dialog.
    #[test]
    fn new_column_button_is_drives_pill() {
        use egui_kittest::{Harness, kittest::Queryable};
        let mut k = Kanban::default();
        k.board = Some(Board::default());
        k.writable = true;
        let k = std::cell::RefCell::new(k);
        let seen = std::cell::RefCell::new(None);
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui(|ui| {
            k.borrow_mut().draw_board(ui);
            *seen.borrow_mut() = house::target_rect(ui.ctx(), "kanban:new-column");
        });
        h.run();
        let rect = seen.borrow().expect("New column drawn");
        assert_eq!(rect.height(), super::header::NEW_HEIGHT, "same height as Drive's + New");
        h.get_by_label("New column").click();
        h.run();
        assert!(k.borrow().column.is_some(), "New column opens the column dialog");
    }

    /// A save that never gets an answer times out: the change stays unsaved (not lost, no error),
    /// autosave waits a growing pause, and a repeat of a save that had in fact landed merges
    /// without doubling the card.
    #[test]
    fn timed_out_save_retries_without_dropping_or_doubling() {
        let ctx = egui::Context::default();
        let mut k = Kanban::default();
        let mut mine = Board::default();
        mine.columns[0].cards.push(Card { uid: 7, title: "new".into(), ..Card::default() });
        k.base = Some(Board::default());
        k.board = Some(mine.clone());
        k.writable = true;
        k.dirty = true;
        // The save went out and nothing ever came back.
        k.pending = true;
        k.saving = Some(mine.clone());
        *k.inbox.borrow_mut() = Some(Response::TimedOut);
        k.accept_reply(&ctx);
        assert!(!k.pending && k.dirty && k.error.is_none(), "timed-out save must go back to unsaved, retrying");
        assert_eq!(k.board.as_ref().unwrap().columns[0].cards.len(), 1);
        assert!(k.retry_at >= 2.0, "first retry waits");
        *k.inbox.borrow_mut() = Some(Response::TimedOut);
        k.pending = true;
        k.accept_reply(&ctx);
        assert!(k.retry_at >= 4.0, "backoff grows");
        assert_eq!(retry_delay(9), 30.0);
        // The first save had landed after all: the retry gets a 409, and the newer board already
        // holds the card. Merging must not add it twice.
        k.merge_in(mine, "v2".into());
        let titles: Vec<_> = k.board.as_ref().unwrap().columns.iter().flat_map(|c| &c.cards).map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["new"]);
    }

    /// Card #112: once a merge has happened the "changed by someone else" banner is gone.
    #[test]
    fn merge_clears_changed_elsewhere_banner() {
        let mut k = Kanban::default();
        let mut mine = Board::default();
        mine.columns[0].cards.push(Card { uid: 1, title: "mine".into(), ..Card::default() });
        k.base = Some(Board::default());
        k.board = Some(mine);
        k.dirty = true;
        let mut theirs = Board::default();
        theirs.columns[1].cards.push(Card { uid: 2, title: "theirs".into(), ..Card::default() });
        k.remote = Some((theirs.clone(), "v2".into()));
        k.merge_in(theirs, "v2".into());
        assert!(k.remote.is_none());
        let titles: Vec<_> = k.board.as_ref().unwrap().columns.iter().flat_map(|c| &c.cards).map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["mine", "theirs"]);
    }
}
