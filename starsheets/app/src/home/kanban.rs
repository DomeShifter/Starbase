//! A Kanban board uses Drive for file access and conditional saves.

use std::{cell::RefCell, rc::Rc};

use egui::{Color32, RichText, Ui, vec2};
use starbase_design::ui as blocks;
use starbase_design::ui::not_open::{Act, NotOpen, Thing, Why, not_open_page};
use starsheets_sync::boardfields::HEADER;

use super::kanban_fields_window::FieldsWindow;
use super::kanban_tags_ui::TagList;
use super::{
    Home,
    header::{self, Workspace},
    items::is_board,
    kanban_model::{self, Board, Card, is_blank, merge_notice, new_uid, remote_note, target, unchanged},
    kanban_open::{self, CardAt, ColumnAct, ColumnEditor, Renaming, own_ids, say},
    kanban_save,
};

use crate::{
    files::{Method, TIMED_OUT, enc, fetch_saying, fetch_with_timeout},
    house, theme,
};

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
    blocks::grip_dots(ui, theme::look(), vec2(22.0, 28.0), enabled.then_some("Drag card"))
}

enum Response {
    Opened(Board, String),
    /// The new version and the stored Bin's stamps (review round 3, 2g).
    Saved(String, serde_json::Value),
    /// The save hit a newer board (409): fetch it and merge.
    Conflict,
    /// The newer board fetched after a conflict.
    Theirs(Board, String),
    Failed(kanban_save::Failure, String),
    /// Card 148 step 2g: the server deleted this Bin card (id, its `binned` time) for good.
    Forgot(u64, Option<String>),
    /// Review M1 (2g): the server restored a Bin card next to a live card with its id.
    Restored,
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
    /// The address names this board and it can't be opened: why, in place of a board (card 647), and
    /// the button pressed there.
    not_here: Option<Why>,
    /// The server is asked for it: a sign turns where the board will be.
    finding: bool,
    not_here_act: Option<Act>,
    version: String,
    writable: bool,
    /// Card 177 B4: the board's folder is being moved: the band shows, nothing can be changed.
    moving: crate::moving::Watch,
    pending: bool,
    dirty: bool,
    error: Option<String>,
    board: Option<Board>,
    /// Card 331 B12: a queue, so an answer is never overwritten before it is read.
    inbox: kanban_save::Inbox<Response>,
    /// Requests sent whose answer has not been handled yet.
    outstanding: u32,
    /// Why `error` is showing, so it can clear itself when the server is fine again.
    error_kind: Option<kanban_save::Failure>,
    /// The sign-ins (`account::came_back`) already acted on.
    came_back: u32,
    editor: Option<(usize, Option<usize>, usize, Card)>,
    /// The open card as it was when the panel opened (or last merged): the common base for a
    /// field-by-field merge when a newer board arrives (card 172). `None` for a new card.
    editor_base: Option<Card>,
    column: Option<ColumnEditor>,
    /// Card 536: the held card, the open rename and the column window know what they are about, and
    /// `take_board` looks it up again in a newer board.
    dragging: Option<CardAt>,
    /// `take_board` ran and the board has not been drawn since: nobody has seen the new places yet.
    unseen: bool,
    filter: String,
    confirm_close: Option<Workspace>,
    leave_after_save: Option<Workspace>,
    archive_open: bool,
    /// Card 595: the window with the board's own fields, and the open list of tags on a card.
    fields_window: Option<FieldsWindow>,
    tag_list: TagList,
    /// Card 148 step 2g: the board's Bin is shown instead of the board.
    bin_open: bool,
    /// "Delete forever" waiting for the "can't be undone" answer. Review H1 (2h): holds the card's
    /// id and server time from the CLICK, never a row position a poll can move.
    forget_from_bin: Option<super::kanban_bin::EmptyPlan>,
    /// Card 148 step 2h: "Empty bin" waiting for its answer, with the cards fixed when it opened.
    empty_ask: Option<super::kanban_bin::EmptyPlan>,
    /// Card 148 step 2h: the confirmed Delete forever / Empty bin, sent one card at a time.
    bin_run: super::kanban_bin::BinRun,
    /// Review M2 (2g): a Bin op (restore / delete forever) is out, so its 409 shows the plain words.
    bin_op: bool,
    /// Review low (2g): not the board's owner, so "Delete forever" (owner only) is not shown.
    not_owner: bool,
    /// Why a Bin action didn't happen, in plain words (review L4: never "deleted for good" unless
    /// the server said so with a 200).
    bin_note: Option<String>,
    renaming: Option<Renaming>,
    /// Bumped by every request this tab makes, so a poll that was already in flight is ignored.
    epoch: u32,
    poll_inbox: Rc<RefCell<Option<Polled>>>,
    poll_inflight: bool,
    last_poll: f64,
    polls: u32,
    reloads: u32,
    /// The card window as last drawn: (window, notes box, right column, narrow form), card 171.
    card_window: Option<(egui::Rect, egui::Rect, egui::Rect, bool)>,
    /// Card 94: when the open card's typing is due to be saved, the working copy and the focused
    /// field as last seen (a change of focus = a field was left: save at once).
    save_timer: starbase_savestate::SaveTimer,
    last_draft: Option<Card>,
    last_focus: Option<egui::Id>,
    /// The open card as it was when its window opened (`None` for a new card), for Undo.
    opened: Option<Card>,
    /// The open card was saved at least once since its window opened.
    card_changed: bool,
    /// Done was pressed while the changes could not be saved: "Not saved yet." [Keep trying] [Copy my text].
    ask_unsaved: bool,
    /// Someone else "archived" or "removed" the open card: ask before saving anything.
    gone: Option<&'static str>,
    /// The shared Undo bar ("Changes saved · Undo") and the card it puts back (as opened and as left).
    message: Option<blocks::Message>,
    undo: Option<kanban_save::CardUndo>,
    /// A viewer's notes page (card 171): its links last frame, and the last link a click opened.
    note_page: (Vec<String>, Option<String>),
    /// Someone else saved a newer board while this tab had edits of its own: the newer board waits
    /// here until the user picks "Reload".
    remote: Option<(Board, String)>,
    /// The board as this tab last read or saved it: the common ancestor for a merge (card #112).
    base: Option<Board>,
    /// The board as sent by the save that is in flight; becomes `base` once it is saved.
    saving: Option<Board>,
    unanswered: kanban_save::Unanswered,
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

/// What the card panel's two parts (the fields above, the pinned bottom row) share (card 171).
struct CardFlow<'a> {
    board: &'a Board,
    card: &'a mut Card,
    index: Option<usize>,
    to: &'a mut usize,
    trash: bool,
    /// Card 148 step 2g: "Delete card" in the card's menu (to the Bin, never for good).
    delete: bool,
    reload: bool,
    /// The viewer's Close button (card 171 r2-6).
    close: bool,
    /// Links on the notes page this frame, and one a click opened (test hook).
    page_links: Vec<String>,
    opened: Option<String>,
    /// Card 595: the open list of tags, and what was chosen in it ("+ Add field" too).
    list: &'a mut TagList,
    act: Option<super::kanban_tags_ui::Act>,
    add_field: bool,
}

/// The shortest the notes box gets (about six lines).
const DESCRIPTION_MIN: f32 = 140.0;

/// The notes editor's last frame for the test hook (null when the switch is off or no card is open).
fn rich_note_json() -> serde_json::Value {
    let Some(i) = starbase_design::rich_note::edit::info(NOTE_EDIT) else { return serde_json::Value::Null };
    serde_json::json!({
        "on": true, "focused": i.focused, "caret": [i.caret.block, i.caret.ch], "anchor": [i.anchor.block, i.anchor.ch],
        "blocks": i.blocks, "undo": i.undo, "redo": i.redo, "plain": i.plain,
        "caretRect": i.caret_rect.map_or(serde_json::Value::Null, rect_json),
        "bold": i.marks.bold, "italic": i.marks.italic, "strike": i.marks.strike,
        "para": format!("{:?}", i.para),
        "ticks": i.ticks.iter().map(|(b, done, _)| serde_json::json!([b, done])).collect::<Vec<_>>(),
        "link": i.link, "form": i.form,
        "parts": i.parts.iter().map(|(n, r)| serde_json::json!({ "name": n, "rect": rect_json(*r) })).collect::<Vec<_>>(),
        "spelling": i.spelling.iter().map(|(w, r)| serde_json::json!({ "word": w, "rect": rect_json(*r) })).collect::<Vec<_>>(),
    })
}

fn rect_json(r: egui::Rect) -> serde_json::Value {
    if r.is_finite() && r.is_positive() { serde_json::json!([r.left(), r.top(), r.width(), r.height()]) } else { serde_json::Value::Null }
}

/// The card window's left part: "Notes" and the notes box filling the room down to the bottom row
/// (at least [`DESCRIPTION_MIN`]); long text scrolls inside the box. Target `kanban:card-description`.
fn card_notes(ui: &mut Ui, f: &mut CardFlow, writable: bool) {
    if !writable {
        notes_page(ui, f);
        return;
    }
    notes_editor(ui, f);
}

/// The editor's memory key: one card is open at a time, its state is dropped when the card closes.
const NOTE_EDIT: &str = "kanban_card_note_edit";
/// The least room the notes keep under the toolbar.
const BODY_MIN: f32 = 60.0;

fn toolbar_icons() -> starbase_design::rich_note::edit::toolbar::ToolbarIcons {
    use crate::icons::icon;
    starbase_design::browser::install_format_keys();
    starbase_design::rich_note::edit::toolbar::ToolbarIcons {
        bold: icon("format_bold"),
        italic: icon("format_italic"),
        strike: icon("strikethrough_s"),
        bullets: icon("format_list_bulleted"),
        numbers: icon("format_list_numbered"),
        ticks: icon("checklist"),
        link: icon("link"),
        clear: icon("format_clear"),
        more: icon("more_vert"),
    }
}

/// Writers edit the notes as a page (card 171 slice 2, frames r2-1 and r2-3): same box as the
/// read view, accent border while typing, "Add notes…" while empty, long notes scroll inside.
/// Every change goes into the card's notes text at once, so the card's own save path saves it.
/// Targets `kanban:card-description` and `kanban:note-caret`.
fn notes_editor(ui: &mut Ui, f: &mut CardFlow) {
    let look = theme::look();
    crate::spelling::ensure_loaded();
    starbase_design::rich_note::edit::link::set_spell(starbase_design::rich_note::edit::link::SpellHook {
        generation: crate::spelling::generation,
        check: crate::spelling::check_ranges,
        suggest: crate::spelling::suggestions,
        ignore: crate::spelling::ignore_word,
        add: crate::spelling::add_word,
    });
    ui.label("Notes");
    let box_h = (ui.available_height() - 4.0).max(DESCRIPTION_MIN).floor();
    let focused = starbase_design::rich_note::edit::has_focus(ui.ctx(), NOTE_EDIT);
    let frame = egui::Frame::new()
        .fill(look.card)
        .stroke(if focused { egui::Stroke::new(1.5, look.accent) } else { egui::Stroke::new(1.0, look.edge) })
        .corner_radius(egui::CornerRadius::same(starbase_design::current::radius::FIELD))
        .inner_margin(egui::Margin::same(house::M as i8));
    let inner_h = box_h - 2.0 * house::M;
    let shown = frame.show(ui, |ui| {
        ui.set_min_size(vec2(ui.available_width(), inner_h));
        // Card 171 slice 3: the formatting toolbar, always shown above the notes (frame r2-4).
        let top = ui.cursor().top();
        for (name, r) in starbase_design::rich_note::edit::toolbar::rich_note_toolbar(ui, NOTE_EDIT, look, &toolbar_icons(), "kanban:note-tool:") {
            house::target(ui.ctx(), &name, r);
        }
        let line_y = ui.cursor().top() + 2.0;
        ui.painter().hline(ui.max_rect().x_range(), line_y, egui::Stroke::new(1.0, look.edge));
        ui.add_space(6.0);
        let inner_h = (inner_h - (ui.cursor().top() - top)).max(BODY_MIN);
        egui::ScrollArea::vertical()
            .id_salt("kanban_description_editor")
            .max_height(inner_h)
            .auto_shrink([false, false])
            .show(ui, |ui| starbase_design::rich_note::edit::rich_note_edit(ui, NOTE_EDIT, &mut f.card.description, look, "Add notes…", inner_h))
    });
    let out = shown.inner.inner;
    house::target(ui.ctx(), "kanban:card-description", shown.response.rect);
    for (n, (_, _, r)) in out.ticks.iter().enumerate() {
        house::target(ui.ctx(), &format!("kanban:note-tick:{n}"), r.intersect(shown.response.rect));
    }
    for (name, r) in &out.parts {
        let target = if name.starts_with("spell:") { format!("kanban:{name}") } else { format!("kanban:note-{name}") };
        house::target(ui.ctx(), &target, *r);
    }
    super::kanban_spell::set_marks("description", &out.spelling);
    for (n, (_, r)) in out.spelling.iter().enumerate() {
        house::target(ui.ctx(), &format!("kanban:spell:description:{n}"), *r);
    }
    if let Some(r) = out.caret_rect.filter(|_| out.focused) {
        house::target(ui.ctx(), "kanban:note-caret", r.intersect(shown.response.rect));
    }
}

/// Someone who can only view the board reads the notes as a page (card 171 slice 1, frame r2-6):
/// headings, bold, lists, greyed ticks and links that open on one click, no Markdown marks. The box
/// has the notes box's place and size; long notes scroll inside it. Targets `kanban:card-description`,
/// `kanban:note-link:<n>` and `kanban:note-tick:<n>`.
fn notes_page(ui: &mut Ui, f: &mut CardFlow) {
    let look = theme::look();
    ui.label("Notes");
    let box_h = (ui.available_height() - 4.0).max(DESCRIPTION_MIN).floor();
    let frame = egui::Frame::new()
        .fill(look.card)
        .stroke(egui::Stroke::new(1.0, look.edge))
        .corner_radius(egui::CornerRadius::same(starbase_design::current::radius::FIELD))
        .inner_margin(egui::Margin::same(house::M as i8));
    let inner_h = box_h - 2.0 * house::M;
    let shown = frame.show(ui, |ui| {
        ui.set_min_size(vec2(ui.available_width(), inner_h));
        egui::ScrollArea::vertical()
            .id_salt("kanban_description_page")
            .max_height(inner_h)
            .auto_shrink([false, false])
            .show(ui, |ui| starbase_design::rich_note::rich_note(ui, "kanban_card_note", &f.card.description, look, true))
    });
    let out = shown.inner.inner;
    house::target(ui.ctx(), "kanban:card-description", shown.response.rect);
    for (i, (r, _)) in out.links.iter().enumerate() {
        house::target(ui.ctx(), &format!("kanban:note-link:{i}"), *r);
    }
    for (i, r) in out.ticks.iter().enumerate() {
        house::target(ui.ctx(), &format!("kanban:note-tick:{i}"), *r);
    }
    f.page_links = out.links.iter().map(|(_, u)| u.clone()).collect();
    if let Some(url) = out.opened {
        f.opened = Some(url);
    }
}

/// The card window's right column: Label, Due date, Column, Checklist (card 171 mockup order).
fn card_side(ui: &mut Ui, f: &mut CardFlow, writable: bool) {
    let look = theme::look();
    // Only the fields' own rect: in the narrow form they share one ui with the notes above them.
    let side = ui.add_enabled_ui(writable, |ui| {
        // A board with its own fields has Label among them (card 595); one without looks as before.
        let has_fields = !kanban_model::tags::live(f.board).is_empty();
        let label = |ui: &mut Ui, f: &mut CardFlow| {
            ui.label("Label");
            house::text_box(ui, "kanban:card-label", &mut f.card.label, "");
            ui.add_space(house::S);
        };
        if !has_fields {
            label(ui, f);
        }
        ui.label("Due date");
        house::text_box(ui, "kanban:card-due", &mut f.card.due, "YYYY-MM-DD or 5 Jan");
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
        if has_fields {
            f.act = super::kanban_tags_ui::boxes(ui, look, f.board, f.card, writable, f.list);
            label(ui, f);
            if writable {
                let add = ui.add(house::quiet("+ Add field"));
                f.add_field = target(ui, "kanban:add-field", add);
            }
        } else {
            f.list.close();
        }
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
                // A viewer gets no Remove X or add button: nothing offers a change the server would refuse (card 268).
                if kanban_model::offers_checklist_changes(writable) {
                    let x = blocks::remove_button(ui, look, "Remove checklist item");
                    if target(ui, &format!("kanban:checklist-remove:{i}"), x) {
                        remove = Some(i);
                    }
                }
            });
        }
        if let Some(i) = remove {
            f.card.checklist.remove(i);
        }
        if kanban_model::offers_checklist_changes(writable) {
            let add_item = ui.add(house::quiet("+ Add checklist item"));
            if target(ui, "kanban:add-checklist", add_item) {
                f.card.checklist.push((false, String::new()));
            }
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
        self.outstanding += 1;
        self.error = None;
        self.error_kind = None;
        self.epoch = self.epoch.wrapping_add(1);
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let response = match fetch_saying(method, &url, bytes, version, Some(REQUEST_TIMEOUT_MS), Some((HEADER, "1"))).await {
                Ok((200 | 201, headers, bytes)) => finish(headers, bytes),
                Ok((409, _, _)) => Ok(Response::Conflict),
                Ok((status, _, bytes)) => {
                    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
                    let reason = if body["error"].as_str().is_some() { super::said(&body, status) } else { String::new() };
                    match kanban_save::Failure::of(Ok(status), &reason) {
                        // A proxy's 502-504 means the same as no answer: keep and try again.
                        (kanban_save::Failure::Offline, _) => Ok(Response::TimedOut),
                        (failure, words) => Ok(Response::Failed(failure, words)),
                    }
                }
                // No answer at all (timed out, or offline: the fetch itself failed) keeps the
                // change and tries again by itself; only a server's error answer needs Retry (card 94).
                Err(_) => Ok(Response::TimedOut),
            };
            inbox.push(response.unwrap_or_else(|e| Response::Failed(kanban_save::Failure::Server, e)));
            ctx.request_repaint();
        });
    }

    fn accept_reply(&mut self, ctx: &egui::Context) {
        for response in self.inbox.take_all() {
            self.outstanding = self.outstanding.saturating_sub(1);
            // Any answer from the server ends "offline"; only silence adds to it.
            kanban_save::heard(&mut self.retries, !matches!(response, Response::TimedOut));
            let bin_op = std::mem::take(&mut self.bin_op);
            match response {
                Response::Opened(board, version) => {
                    self.unanswered.clear();
                    self.base = Some(board.clone());
                    self.board = Some(board);
                    self.version = version;
                }
                Response::Saved(version, stamps) => {
                    self.version = version;
                    self.unanswered.clear();
                    if let Some(mut saved) = self.saving.take() {
                        // Edits made while the save was out are still unsaved; the stamps in the
                        // answer go onto the saved board and the one on screen (never a read back).
                        self.dirty = super::kanban_bin::after_save(&mut saved, self.board.as_mut(), &stamps);
                        self.base = Some(saved);
                    } else {
                        self.dirty = false;
                    }
                }
                Response::Conflict => {
                    // Review M1 (2h): says how many were really deleted before the Bin changed.
                    let stopped = self.bin_run.stop(super::kanban_bin::BinStop::Changed);
                    if bin_op {
                        self.bin_note = Some(stopped.unwrap_or_else(|| super::kanban_bin::BIN_CHANGED.into()));
                    }
                    self.fetch_theirs(ctx);
                }
                Response::Restored => {
                    self.bin_note = None;
                    self.fetch_theirs(ctx);
                }
                Response::Theirs(board, version) => self.merge_in(board, version),
                Response::Failed(kind, error) => {
                    if let Some(note) = self.bin_run.stop(super::kanban_bin::BinStop::Failed) {
                        self.bin_note = Some(note);
                    }
                    if kind == kanban_save::Failure::SignedOut {
                        // The shared box: it says what isn't saved is kept, and whose page this is.
                        crate::account::ask_sign_in();
                    }
                    self.error = Some(error);
                    self.error_kind = Some(kind);
                }
                Response::TimedOut => {
                    // Review M2 (2h): a stopped run sends nothing more, now or later.
                    if let Some(note) = self.bin_run.stop(super::kanban_bin::BinStop::NoAnswer) {
                        self.bin_note = Some(note);
                    }
                    self.timed_out(ctx);
                }
                Response::Forgot(uid, binned) => {
                    // Only a 200 removes it here; then the newer board is fetched and merged.
                    let gone = |c: &Card| c.uid == uid && (binned.is_none() || c.binned == binned);
                    for b in [&mut self.board, &mut self.base].into_iter().flatten() {
                        if let Some(i) = b.bin.iter().position(gone) {
                            b.bin.remove(i);
                        }
                    }
                    // Review low (2h): the note about cards from before ids stays until the Bin is left.
                    if self.bin_note.as_deref() != Some(super::kanban_bin::LEGACY_FORGET) {
                        self.bin_note = None;
                    }
                    // The next card goes out only after this one was deleted (one answer slot).
                    match self.bin_run.deleted() {
                        Some(next) => self.send_forget(ctx, next),
                        None => self.fetch_theirs(ctx),
                    }
                }
            }
            // A reply handled above may have sent the next request; answers still queued
            // belong to earlier ones.
            self.pending = self.outstanding > 0;
        }
    }

    /// Card 148 step 2h: sends one Delete forever, named by the time the tab showed.
    fn send_forget(&mut self, ctx: &egui::Context, (uid, b): (u64, String)) {
        let url = format!("api/files/{}/kanban/{uid}/forget?binned={}", enc(&self.id), enc(&b));
        let binned = Some(b);
        self.request(ctx, Method::Post, url, Some(b"{}".to_vec()), None, move |_, _| Ok(Response::Forgot(uid, binned)));
        self.bin_op = true;
    }

    /// "Empty bin" asks first, then deletes every card the Bin shows, one by one, each with the
    /// server time it was shown with (a card binned since is untouched; a 409 stops the rest).
    fn confirm_empty(&mut self, ctx: &egui::Context) {
        if self.empty_ask.is_none() {
            return;
        }
        let line = "Every card in the bin is deleted forever. This can't be undone.";
        match house::confirm(ctx, "kanban_empty_bin", "Empty the bin?", line, "Empty bin") {
            blocks::Confirm::Yes => {
                let Some(plan) = self.empty_ask.take() else { return };
                self.run_plan(ctx, &plan);
            }
            blocks::Confirm::Cancel => self.empty_ask = None,
            blocks::Confirm::Open => {}
        }
    }

    /// Review H1 (2h): sends exactly the cards a confirm was opened for (cards gone from the Bin
    /// since are skipped), one at a time.
    fn run_plan(&mut self, ctx: &egui::Context, plan: &super::kanban_bin::EmptyPlan) {
        if plan.needs_read {
            self.bin_note = Some(super::kanban_bin::BIN_READING.into());
            self.fetch_theirs(ctx);
            return;
        }
        if plan.legacy > 0 {
            self.bin_note = Some(super::kanban_bin::LEGACY_FORGET.into());
        }
        let Some(board) = &self.board else { return };
        let (mut run, first) = super::kanban_bin::BinRun::start(board, plan);
        match first {
            Some(first) => {
                self.bin_run = run;
                self.send_forget(ctx, first);
            }
            None => {
                if let Some(note) = run.stop(super::kanban_bin::BinStop::Changed) {
                    self.bin_note = Some(note);
                }
                self.bin_run = super::kanban_bin::BinRun::default();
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
        let wait = retry_delay(self.retries);
        self.retry_at = ctx.input(|i| i.time) + wait;
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }

    /// Whether the user has something on screen that a reload would throw away.
    fn has_local_edit(&self) -> bool {
        let card_edited = match (&self.editor, &self.board) {
            (Some((from, Some(index), _, card)), Some(board)) => {
                board.columns.get(*from).and_then(|c| c.cards.get(*index)).is_none_or(|original| !unchanged(original, card))
            }
            (Some((_, None, _, card)), _) => !is_blank(card),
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
        if let Some(editor) = self.editor.take() {
            let placed = kanban_save::place_open_card(self.board.as_ref(), &board, editor, self.editor_base.as_ref());
            if let Some(title) = placed.clash {
                say(
                    &mut self.notice,
                    format!(
                        "Someone else changed the same lines of the card \"{title}\" while you had it open. Both versions are kept: see the [Clash] note in its description."
                    ),
                );
            }
            if let Some(base) = placed.base {
                // Card 595: what somebody else changed meanwhile is not mine to undo.
                if let (Some(opened), Some(mine), Some(now)) = (&mut self.opened, &self.editor_base, &base) {
                    *opened = kanban_model::fields::take_back(mine, opened, now, kanban_model::fields::fields(&board));
                }
                self.editor_base = base;
            }
            if placed.gone.is_some() {
                self.gone = placed.gone;
            }
            if let (Some(name), Some((_, _, to, _))) = (placed.lost_column, &placed.editor) {
                let now = board.columns.get(*to).map_or("", |c| c.name.as_str());
                say(
                    &mut self.notice,
                    format!(
                        "Someone else removed or renamed the column \u{201c}{name}\u{201d} while you had a card open, so that card goes to \u{201c}{now}\u{201d}. You can choose another one in the card."
                    ),
                );
            }
            self.editor = placed.editor;
        }
        // Card 536: what is open goes along with its own card or column, or closes and says so.
        if let Some(Err(why)) = self.renaming.as_mut().map(|r| r.follow(&board)) {
            self.renaming = None;
            say(&mut self.notice, why);
        }
        if let Some(Err(why)) = self.dragging.as_mut().map(|card| kanban_open::follow_drag(card, &board)) {
            self.dragging = None;
            say(&mut self.notice, why);
        }
        match self.column.as_mut().map(|c| c.follow(&board)) {
            Some(Err(why)) => {
                self.column = None;
                say(&mut self.notice, why);
            }
            Some(Ok(Some(both))) => say(&mut self.notice, both),
            _ => {}
        }
        self.unseen = true;
        // A save still under way is refused from here on: it names the version before this one.
        self.unanswered.clear();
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
            Ok(Response::Theirs(Board::from_file(&bytes)?, version.trim_matches('"').into()))
        });
    }

    /// Combines someone else's newer board with this tab's unsaved edits (card #112); the result is
    /// saved again by the normal autosave. Nothing either person did is dropped.
    fn merge_in(&mut self, theirs: Board, version: String) {
        let Some(mut mine) = self.board.clone() else { return self.take_board(theirs, version) };
        let base = self.unanswered.base(self.base.take().unwrap_or_else(|| mine.clone()), &theirs);
        // Card 94: the open card's text was copied into `mine` by commit_editor. If someone else
        // archived or removed that card, put its old text back for the merge, so the merge cannot
        // bring the card back; the text stays in the card window until the user chooses.
        kanban_save::keep_gone_card_out(&mut mine, &base, &theirs, self.editor.as_ref());
        let merged = kanban_model::merge::merge(&base, &mine, &theirs);
        // Card 595: a tag both made under one name is one tag now, also on the card that is open.
        let open = self.editor.as_mut().map(|(_, _, _, card)| card);
        let undo = self.undo.as_mut().map(|u| (u.before.as_mut(), Some(&mut u.after)));
        let (before, after) = undo.unwrap_or_default();
        for card in [open, self.editor_base.as_mut(), self.opened.as_mut(), before, after].into_iter().flatten() {
            merged.folded.apply(card);
        }
        for note in merged.notes {
            say(&mut self.notice, note);
        }
        if !merged.conflicts.is_empty() {
            let n = merged.conflicts.len();
            let line = format!(
                "Someone else changed the same lines of {} at the same time as you. Both versions are kept: see the [Clash] note in its description.",
                if n == 1 { format!("the card \"{}\"", merged.conflicts[0]) } else { format!("{n} of the same cards") }
            );
            say(&mut self.notice, line);
        }
        self.merges += 1;
        // The merge already holds the newer board: no "changed by someone else" banner any more.
        self.remote = None;
        self.take_board(merged.board, version);
        self.base = Some(theirs);
        self.dirty = true;
        // Somebody else is signed in (card 424): only Retry sends it, not a newer board.
        if self.error_kind != Some(kanban_save::Failure::OtherPerson) {
            self.error = None;
        }
    }

    /// Once every few seconds while the tab is showing: read the board and compare its version.
    /// (Co-editing's live channel only carries spreadsheets, and a board is one small file.)
    fn poll(&mut self, ctx: &egui::Context, now: f64) {
        let idle = self.board.is_some() && !self.id.is_empty() && !self.pending && !self.poll_inflight;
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
                    polled.board = Board::from_file(&bytes).ok();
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
        // The server answered the poll: a sign-in or server error that was showing is over, and
        // autosave sends the kept change again.
        if polled.version.is_some() && self.error_kind.as_ref().is_some_and(kanban_save::Failure::recovers) {
            self.error = None;
            self.error_kind = None;
            // Not at once: a server that keeps failing is tried again only after a pause.
            self.retry_at = self.last_poll + 30.0;
        }
        // This tab saved or reopened the board while the read was out: its answer is out of date.
        if polled.epoch != self.epoch || self.pending {
            return;
        }
        if let (Some(version), Some(board)) = (polled.version, polled.board)
            && version != self.version
        {
            // Card 94: an open card's typing goes into the board first, then the newer board is
            // merged in silently (no "reload?" question for card edits).
            self.commit_editor();
            let busy = self.dragging.is_some() || self.renaming.is_some() || self.column.is_some();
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
            "id": self.id, "name": self.name, "version": self.version, "open": self.board.is_some(), "finding": self.finding, "notHere": self.not_here.as_ref().map(|w| format!("{w:?}")),
            "fields": self.board.as_ref().map(|b| kanban_model::fields::fields(b).to_vec()), "fieldsWindow": self.fields_window.as_ref().map(FieldsWindow::state),
            "tagList": self.tag_list.state(), "values": self.editor.as_ref().map(|e| e.3.extra.get(starsheets_sync::boardfields::VALUES).cloned()),
            "dirty": self.dirty, "pending": self.pending, "cardDialog": self.editor.is_some(),
            "cardWindow": self.card_window.filter(|_| self.editor.is_some()).map(|(w, n, s, narrow)| serde_json::json!({ "rect": rect_json(w), "notes": rect_json(n), "side": rect_json(s), "narrow": narrow })), "notePage": { "links": self.note_page.0, "opened": self.note_page.1 }, "richNote": rich_note_json(), "askUnsaved": self.ask_unsaved, "cardSave": self.save_note().map(|n| n.words()), "gone": self.gone, "message": self.message.as_ref().map(|m| m.text.clone()),
            "cardEdit": self.editor.as_ref().map(|(_, index, _, c)| serde_json::json!({
                "new": index.is_none(), "title": c.title, "label": c.label, "due": c.due, "description": c.description,
                "checklist": c.checklist.iter().map(|(done, text)| serde_json::json!({"done": done, "text": text})).collect::<Vec<_>>(),
            })),
            "error": self.error, "changedElsewhere": self.remote.is_some(), "merges": self.merges, "notice": self.notice, "polls": self.polls, "reloads": self.reloads,
            "numbering": self.board.as_ref().map(|b| b.numbering), "columnEdit": self.column.is_some(), "columnAt": self.column.as_ref().and_then(ColumnEditor::index), "renaming": self.renaming.as_ref().map(|r| r.text.clone()), "dragging": self.dragging.is_some(), "archiveOpen": self.archive_open,
            "archived": self.board.as_ref().map(|b| b.archive.iter().map(|c| c.title.clone()).collect::<Vec<_>>()), "confirmDelete": self.forget_from_bin.is_some(), "confirmEmpty": self.empty_ask.is_some(), "emptyQueue": self.bin_run.queue.len(), "binOpen": self.bin_open, "binNote": self.bin_note,
            "bin": self.board.as_ref().map(|b| b.bin.iter().map(|c| serde_json::json!({"title": c.title, "uid": c.uid, "days": super::kanban_bin::bin_days_left(c, crate::datepicker::today_utc_serial()), "by": c.deleted_by})).collect::<Vec<_>>()), "urlBoard": query_board(), "columns": columns, "spell": super::kanban_spell::test_state(),
        })
    }

    /// Whether the board can be changed: the person may, and its folder is not being moved.
    fn editable(&self) -> bool {
        !crate::moving::read_only(self.writable, self.moving.on())
    }

    fn open(ctx: &egui::Context, id: &str, name: &str, writable: bool) -> Self {
        let mut app = Self { id: id.into(), name: name.into(), writable, ..Self::default() };
        app.request(ctx, Method::Get, format!("api/files/{}", enc(id)), None, None, |headers, bytes| {
            let version = headers.get("ETag").ok().flatten().ok_or("The board version is unavailable.")?;
            Ok(Response::Opened(Board::from_file(&bytes)?, version.trim_matches('"').into()))
        });
        app
    }

    fn get_string(value: &serde_json::Value, key: &str) -> Result<String, String> {
        value[key].as_str().filter(|s| !s.is_empty()).map(str::to_string).ok_or_else(|| format!("Missing board {key}."))
    }

    fn save(&mut self, ctx: &egui::Context) {
        let Some(board) = &mut self.board else { return };
        for card in board.columns.iter_mut().flat_map(|c| &mut c.cards).chain(&mut board.archive) {
            if card.uid == 0 {
                card.uid = new_uid();
            }
        }
        if let Some(r) = &mut self.renaming {
            r.learn_id(board);
        }
        if let Some(card) = &mut self.dragging {
            card.learn_id(board);
        }
        let Ok(bytes) = serde_json::to_vec(board) else { return };
        self.saving = Some(board.clone());
        self.unanswered.sent(board);
        self.request(ctx, Method::Put, format!("api/files/{}", enc(&self.id)), Some(bytes), Some(self.version.clone()), |_, bytes| {
            let value = serde_json::from_slice(&bytes).map_err(|_| "Could not read the saved board version.")?;
            Ok(Response::Saved(Self::get_string(&value, "version")?, value["stamps"].clone()))
        });
    }

    fn save_indicator(&self, ui: &mut Ui) -> bool {
        use starbase_savestate::{SaveInfo, SaveKind, SavePalette, disk_save_icon};
        let kind = if !self.editable() {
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
        icon.response.clicked() && self.editable() && self.dirty && !self.pending
    }

    fn draw_board(&mut self, ui: &mut Ui) {
        let writable = self.editable() && !self.pending;
        let unseen = std::mem::take(&mut self.unseen);
        let Some(board) = self.board.as_mut() else { return };
        let query = self.filter.trim().to_lowercase();
        let pointer = ui.input(|input| input.pointer.interact_pos());
        let released = ui.input(|input| input.pointer.primary_released());
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.dragging = None;
        }
        let ids = kanban_open::Ids::new(ui.scope_id(), board, self.reloads);
        let fields = kanban_model::tags::live(board);
        let mut destination = None;
        // Card 536: `Some(true)` = take the typed name, `Some(false)` = Escape.
        let mut rename = None;
        let width = ((ui.available_width() - 72.0) / 3.0).clamp(286.0, 380.0);
        // Drive's "+ New" pill (card 115), worded for the board; above the columns so it never
        // scrolls out of sight on a wide board.
        if writable && super::header::pill_button(ui, "kanban:new-column", "add", "New column").clicked() {
            self.column = Some(ColumnEditor::default());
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
                                        let id = ids.column(column, index);
                                        let (gear, add) = own_ids(ui, id, |ui| {
                                            let gear = house::icon_button(ui, "settings", "Column settings", false);
                                            (gear, house::icon_button(ui, "add", "Add card", false))
                                        });
                                        if target(ui, &format!("kanban:column-edit:{index}"), gear) {
                                            self.column = Some(ColumnEditor::open(board, index));
                                        }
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
                                        let position = (index, card_index);
                                        // The open rename stays on screen, also when somebody else's change takes
                                        // its card out of the search.
                                        if !card.matches(&query) && !self.renaming.as_ref().is_some_and(|r| r.is_at(position)) {
                                            continue;
                                        }
                                        let can_drag = writable && self.renaming.is_none();
                                        let tile = own_ids(ui, ids.card(card, position), |ui| {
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
                                                            self.dragging = Some(CardAt::new(board, position));
                                                        }
                                                        let title_size = vec2((ui.available_width() - 42.0).max(38.0), 28.0);
                                                        if let Some(r) = self.renaming.as_mut().filter(|r| r.is_at(position)) {
                                                            let edit = ui.add_sized(title_size, egui::TextEdit::singleline(&mut r.text).id(r.id));
                                                            house::target(ui.ctx(), "kanban:inline-title", edit.rect);
                                                            if !edit.has_focus() && !edit.lost_focus() {
                                                                edit.request_focus();
                                                            }
                                                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                                                rename = Some(false);
                                                            } else if edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                                                rename = Some(true);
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
                                                                self.renaming = Some(Renaming::new(board, position));
                                                            }
                                                        }
                                                        let expand = house::icon_button(ui, "expand_more", "Expand card", false);
                                                        if target(ui, &format!("kanban:expand:{index}:{card_index}"), expand) {
                                                            self.editor = Some((index, Some(card_index), index, card.clone()));
                                                            self.editor_base = Some(card.clone());
                                                        }
                                                    });
                                                    if !card.description.trim().is_empty() {
                                                        // The note as plain lines, no Markdown marks (card 171): cached per text.
                                                        let (face, more) = starbase_design::rich_note::face_lines(ui.ctx(), &card.description, 2);
                                                        let mut preview = egui::text::LayoutJob::simple(
                                                            face,
                                                            egui::TextStyle::Body.resolve(ui.style()),
                                                            theme::text_dim(),
                                                            ui.available_width(),
                                                        );
                                                        preview.wrap.max_rows = 2;
                                                        let galley = ui.fonts_mut(|fonts| fonts.layout_job(preview));
                                                        let elided = galley.elided || more;
                                                        let response = ui.label(galley);
                                                        let kind = if elided { "description-elided" } else { "description" };
                                                        house::target(ui.ctx(), &format!("kanban:{kind}:{index}:{card_index}"), response.rect);
                                                    }
                                                    let tags = super::kanban_tags_ui::front_of(&fields, card);
                                                    if !tags.is_empty()
                                                        || !card.label.is_empty()
                                                        || !card.due.is_empty()
                                                        || !card.checklist.is_empty()
                                                    {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.spacing_mut().item_spacing =
                                                                vec2(starbase_design::current::space::S, starbase_design::current::space::XS);
                                                            let look = theme::look();
                                                            let at = |ui: &Ui, part: &str, r: egui::Response| {
                                                                house::target(ui.ctx(), &format!("kanban:chip-{part}:{index}:{card_index}"), r.rect);
                                                            };
                                                            super::kanban_tags_ui::front(ui, look, &tags, &format!("{index}:{card_index}"));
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
                                        });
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
            if let (Some(card), Some(target)) = (self.dragging.take(), destination) {
                let (moved, why) = kanban_open::drop_card(&card, board, target, unseen);
                self.dirty |= moved;
                why.into_iter().for_each(|why| say(&mut self.notice, why));
            }
        } else if !ui.input(|input| input.pointer.primary_down()) {
            self.dragging = None;
        }
        if let Some(keep) = rename
            && let Some(renaming) = self.renaming.take()
            && keep
        {
            let (changed, why) = renaming.finish(board);
            self.dirty |= changed;
            why.into_iter().for_each(|why| say(&mut self.notice, why));
        }
    }

    /// The card details, in the shared large card window (card 171; was a side panel, card #54).
    /// What the bottom row of the card window says (card 94); `None` for viewers.
    fn save_note(&self) -> Option<blocks::SaveNote> {
        self.save_state().note()
    }

    /// The card window's save state, for the rules in `kanban_save` (card 94).
    fn save_state(&self) -> kanban_save::SaveState {
        kanban_save::SaveState {
            writable: self.editable(),
            gone: self.gone.is_some(),
            ask_unsaved: self.ask_unsaved,
            error: self.error.is_some(),
            retries: self.retries,
            busy: self.pending || self.dirty || self.save_timer.waiting(),
        }
    }

    /// Typing, a save on its way, a failed save or an unanswered question: leaving the page now
    /// would lose something (the browser's "Leave page?" guard, card 94).
    pub(super) fn unsaved_work(&self) -> bool {
        self.save_state().unsaved_work()
    }

    /// Copies the open card's working copy into the board (card 94), so the normal board save sends
    /// it. Nothing happens when nothing changed, for viewers, and while the card is gone (someone
    /// else archived it: nothing is saved until the question is answered). Returns true if saved.
    fn commit_editor(&mut self) -> bool {
        if self.gone.is_some() || !self.editable() {
            return false;
        }
        let (Some(board), Some(editor)) = (&mut self.board, &mut self.editor) else { return false };
        match kanban_save::commit_card(board, editor) {
            kanban_save::Commit::Saved => {}
            kanban_save::Commit::Unchanged => {
                self.save_timer.clear();
                return false;
            }
            kanban_save::Commit::Nothing => return false,
        }
        let card = &editor.3;
        // Base reset: a later merge compares with what this tab last saved, so its own earlier
        // typing never comes back as "theirs" (no clash with yourself).
        self.editor_base = Some(card.clone());
        self.dirty = true;
        self.card_changed = true;
        self.save_timer.clear();
        true
    }

    /// Closes the card window; a card that changed gets "Changes saved · Undo" on the shared bar.
    fn close_card(&mut self, now: f64) {
        if self.card_changed
            && let Some((_, _, _, card)) = &self.editor
        {
            let mut msg = blocks::Message::new(now, "kanban", "Changes saved", (card.uid != 0).then_some("Undo"));
            msg.until = now + 6.0;
            self.message = Some(msg);
            self.undo = Some(kanban_save::CardUndo { uid: card.uid, before: self.opened.clone(), after: card.clone() });
        }
        self.editor = None;
        self.reset_card_state();
    }

    fn reset_card_state(&mut self) {
        self.opened = None;
        self.card_changed = false;
        self.ask_unsaved = false;
        self.gone = None;
        self.last_draft = None;
        self.last_focus = None;
        self.save_timer.clear();
        self.tag_list.close();
    }

    /// Undo on "Changes saved": the card goes back to how it was when its window opened (a card
    /// that was new is taken off again). Other cards are not touched.
    fn undo_card(&mut self) {
        let (Some(undo), Some(board)) = (self.undo.take(), &mut self.board) else { return };
        let left = kanban_save::undo_leaves(board, &undo);
        if kanban_save::undo_card(board, undo) {
            self.dirty = true;
        } else {
            say(&mut self.notice, "The card was changed or taken away since, so Undo changed nothing.".into());
        }
        left.into_iter().for_each(|left| say(&mut self.notice, left));
    }

    fn edit_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        if self.editor.is_none() {
            self.reset_card_state();
            super::kanban_spell::clear();
            starbase_design::rich_note::edit::forget(ctx, NOTE_EDIT);
            return;
        }
        let now = ctx.input(|i| i.time);
        let note = self.save_note();
        let ask_unsaved = self.ask_unsaved;
        let first_frame = self.last_draft.is_none();
        let writable = self.editable();
        let (Some(board), Some((_, index, to, card))) = (&mut self.board, &mut self.editor) else { return };
        if first_frame {
            self.opened = index.map(|_| card.clone());
            self.card_changed = false;
        }
        let has_remote = self.remote.is_some();
        let look = theme::look();
        let mut flow = CardFlow {
            board,
            card,
            index: *index,
            to,
            trash: false,
            delete: false,
            reload: false,
            close: false,
            page_links: Vec::new(),
            opened: None,
            list: &mut self.tag_list,
            act: None,
            add_field: false,
        };
        // done, retry, keep trying, copy my text
        let mut clicks = [false; 4];
        let buttons: &[(&str, bool)] = if ask_unsaved {
            &[("Keep trying", true), ("Copy my text", false)]
        } else if note == Some(blocks::SaveNote::Problem) {
            &[("Retry", false), ("Done", true)]
        } else {
            &[("Done", true)]
        };
        let out = blocks::big_dialog(
            ctx,
            look,
            CARD_WINDOW,
            "card",
            &mut flow,
            |ui, f| {
                if !writable {
                    // A viewer sees the title as words with a "View only" badge beside it (frame r2-6).
                    ui.horizontal(|ui| {
                        ui.add_space(house::M);
                        let title = ui
                            .add(starbase_design::ui::copyable(RichText::new(f.card.title.as_str()).size(house::TITLE).color(look.text)).truncate());
                        house::target(ui.ctx(), "kanban:card-title", title.rect);
                        let badge = blocks::icon_chip(ui, look, blocks::ChipIcon::None, "View only", blocks::ChipTone::Plain);
                        house::target(ui.ctx(), "kanban:view-only", badge.rect);
                    });
                    return;
                }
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
                    let row = blocks::menu_row_danger(ui, look, None, "Delete card", "", true);
                    if target(ui, "kanban:card-menu-delete", row) {
                        f.delete = true;
                        ui.close();
                    }
                } else {
                    blocks::menu_row(ui, look, None, "Nothing here yet", "", false);
                }
            },
            |ui, f| card_notes(ui, f, writable),
            |ui, f| card_side(ui, f, writable),
            |ui, f| {
                if !writable {
                    let close = blocks::sentence_footer(ui, look, "You can read the notes and open links, but not change this card.", "Close");
                    house::target(ui.ctx(), "kanban:viewer-close", close.rect);
                    f.close |= close.clicked();
                    return;
                }
                let left = (f.index.is_some() && writable).then_some("Archive card");
                let row = blocks::save_footer(ui, look, left, note, buttons);
                if let Some(r) = row.note {
                    house::target(ui.ctx(), "kanban:card-status", r);
                }
                let names: &[&str] = match buttons.len() {
                    2 if ask_unsaved => &["kanban:card-keep-trying", "kanban:card-copy-text"],
                    2 => &["kanban:card-retry", "kanban:card-done"],
                    _ => &["kanban:card-done"],
                };
                for (name, b) in names.iter().zip(&row.buttons) {
                    house::target(ui.ctx(), name, b.rect);
                    let slot = match *name {
                        "kanban:card-done" => 0,
                        "kanban:card-retry" => 1,
                        "kanban:card-keep-trying" => 2,
                        _ => 3,
                    };
                    clicks[slot] |= b.clicked();
                }
                if let Some(done) = names.iter().position(|n| *n == "kanban:card-done") {
                    // Older test scripts still click these names.
                    house::target(ui.ctx(), "kanban:save-card", row.buttons[done].rect);
                    house::target(ui.ctx(), "kanban:apply-card", row.buttons[done].rect);
                }
                if let Some(a) = row.left {
                    house::target(ui.ctx(), "kanban:archive-card", a.rect);
                    f.trash |= a.clicked();
                }
                // Below the buttons, never above: a newer board turning up must not move "Done"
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
        let (trash, delete, reload) = (flow.trash, flow.delete, flow.reload);
        let (act, add_field) = (flow.act.take(), flow.add_field);
        let [done, retry, keep_trying, copy] = clicks;
        let draft = flow.card.clone();
        let close = flow.close;
        let opened = flow.opened.clone().or(self.note_page.1.take());
        self.note_page = (flow.page_links.clone(), opened);
        // Card 595: a new tag goes into the board and onto the card in one go.
        let mut draft = draft;
        if let Some(super::kanban_tags_ui::Act::Create { field, name }) = &act
            && let (Some(board), Some((_, _, _, card))) = (&mut self.board, &mut self.editor)
        {
            match kanban_model::tags::add_tag(board, field, name) {
                Ok(tag) => {
                    self.dirty = true;
                    if let Some(field) = kanban_model::tags::live(board).iter().find(|f| f.id == *field) {
                        kanban_model::tags::toggle(card, field, &tag);
                    }
                    draft = card.clone();
                }
                Err(why) => say(&mut self.notice, why),
            }
        }
        if add_field && !self.tag_list.keeps_card() {
            self.fields_window = Some(FieldsWindow::new_field());
        }
        if reload {
            self.reload_remote();
            return;
        }
        if let Some(what) = self.gone {
            self.tag_list.close();
            let (answer, _, rects) = blocks::choice_dialog(
                ctx,
                look,
                "kanban-gone",
                &format!("Someone else {what} this card"),
                &format!("Your changes to \u{201c}{}\u{201d} are not saved yet. Nothing is saved until you choose.", draft.title),
                &["Discard my changes", "Keep as new card"],
            );
            if let [discard, keep] = rects[..] {
                house::target(ctx, "kanban:gone-discard", discard);
                house::target(ctx, "kanban:gone-keep", keep);
            }
            match answer {
                Some(0) => self.close_card(now),
                Some(_) => {
                    self.gone = None;
                    if let Some((_, _, _, card)) = &mut self.editor {
                        card.uid = new_uid();
                    }
                    self.commit_editor();
                }
                None => {}
            }
            return;
        }
        // Card 94: the working copy is saved after a pause in typing (at most every 10 s), at once
        // when a field is left or a one-click change is made, and before the window closes.
        let changed = self.last_draft.as_ref().is_some_and(|d| !unchanged(d, &draft));
        self.last_draft = Some(draft.clone());
        if changed {
            self.save_timer.touch(now);
        }
        let focus = ctx.memory(|m| m.focused());
        let left_field = focus != self.last_focus && !first_frame;
        self.last_focus = focus;
        let hidden = ctx.input(|i| i.viewport().focused) == Some(false);
        let mut commit = kanban_save::autosave_due(&self.save_timer, now, hidden, left_field, changed, focus.is_some());
        // A tag is one click, also with the list's text box still open.
        commit |= act.is_some();
        if retry || keep_trying {
            self.error = None;
            self.retry_at = 0.0;
            self.ask_unsaved = false;
            commit = true;
        }
        if copy {
            let mut text = format!("{}\n\n{}", draft.title, draft.description);
            for (ticked, item) in &draft.checklist {
                text.push_str(&format!("\n[{}] {item}", if *ticked { "x" } else { " " }));
            }
            ctx.copy_text(text);
        }
        if commit || done || trash || delete || out.dismiss {
            self.commit_editor();
        } else if let Some(at) = self.save_timer.due_at() {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.0)));
        }
        if (trash || delete)
            && let (Some(board), Some((from, Some(i), _, _))) = (&mut self.board, &self.editor)
            && *i < board.columns[*from].cards.len()
        {
            // The edits were just copied in by commit_editor, so the Bin copy keeps them.
            let mut card = board.columns[*from].cards.remove(*i);
            if delete {
                card.from_column = Some(board.columns[*from].uid);
                let column = board.columns[*from].name.clone();
                super::kanban_bin::to_bin(board, card, &column);
            } else {
                board.archive.push(card);
            }
            self.dirty = true;
            self.card_changed = false;
            self.editor = None;
            self.reset_card_state();
            return;
        }
        if done && self.save_state().done_keeps_open() {
            // It cannot be saved right now: the card stays open, nothing is dropped.
            self.ask_unsaved = true;
        } else if (done || out.dismiss || close) && !self.tag_list.keeps_card() {
            self.close_card(now);
        }
    }

    /// Card 595: the board's own fields, over the board or over the open card.
    fn fields_ui(&mut self, ctx: &egui::Context) {
        if !self.editable() {
            self.fields_window = None;
        }
        let (Some(window), Some(board)) = (&mut self.fields_window, &mut self.board) else { return };
        let now = String::from(js_sys::Date::new_0().to_iso_string());
        let out = window.show(ctx, board, &now);
        self.dirty |= out.changed;
        if out.close {
            self.fields_window = None;
        }
    }

    fn column_ui(&mut self, ctx: &egui::Context) {
        let (Some(board), Some(window)) = (&mut self.board, &mut self.column) else { return };
        let mut close = false;
        let mut act = None;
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
            house::text_box(ui, "kanban:column-name", &mut window.name, "");
            ui.horizontal(|ui| {
                ui.label("Work in progress limit");
                ui.add(egui::DragValue::new(&mut window.limit).range(0..=999));
            });
            house::note(ui, "Use 0 for no limit.");
            ui.label("Column colour");
            ui.horizontal_wrapped(|ui| {
                let default = ui.selectable_label(window.colour.is_none(), "Default");
                if target(ui, "kanban:colour:default", default) {
                    window.colour = None;
                }
                for (label, rgb) in COLUMN_COLOURS {
                    let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let choice = ui.add(egui::Button::new(RichText::new("●").color(fill)).selected(window.colour == Some(rgb))).on_hover_text(label);
                    if target(ui, &format!("kanban:colour:{label}"), choice) {
                        window.colour = Some(rgb);
                    }
                }
            });
            if let Some(i) = window.index() {
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 0, house::quiet("Move left")).clicked() {
                        act = Some(ColumnAct::MoveTo(i - 1));
                    }
                    if ui.add_enabled(i + 1 < board.columns.len(), house::quiet("Move right")).clicked() {
                        act = Some(ColumnAct::MoveTo(i + 1));
                    }
                    if ui.add_enabled(window.may_remove(board), house::quiet("Remove empty column")).clicked() {
                        act = Some(ColumnAct::Remove);
                    }
                });
            }
            ui.add_space(house::M);
            let hits = blocks::dialog_footer(ui, theme::look(), &["Apply column"], !window.name.trim().is_empty());
            house::target(ui.ctx(), "kanban:column-apply", hits[0].rect);
            if hits[0].clicked() {
                act = Some(ColumnAct::Apply);
            }
        });
        if reload {
            self.reload_remote();
            return;
        }
        if let Some(act) = act {
            self.dirty |= window.act(board, act);
        }
        if close || act.is_some() || starbase_design::typing::escape_pressed(ctx) {
            self.column = None;
        }
    }

    fn archive_ui(&mut self, ui: &mut Ui) {
        let can_edit = self.editable() && !self.pending;
        let Some(board) = &mut self.board else { return };
        let look = theme::look();
        if board.archive.is_empty() {
            let top = ui.cursor().min;
            house::empty_state(ui, None, "No archived cards", "Cards you archive stay here until you restore them or send them to the Bin.", None);
            house::target(ui.ctx(), "kanban:archive-empty", egui::Rect::from_min_max(top, ui.cursor().min.max(top + egui::vec2(1.0, 1.0))));
            return;
        }
        let (mut restore, mut binned) = (None, None);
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
                    let delete = ui.add(egui::Button::new(egui::RichText::new("Delete").color(house::ERROR)).frame(false));
                    if target(ui, &format!("kanban:delete:{index}"), delete) {
                        binned = Some(index);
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
        // Card 148 step 2g: Archive's Delete sends the card to the Bin (30 days), never for good.
        if let Some(index) = binned {
            super::kanban_bin::archive_delete(board, index);
            self.dirty = true;
        }
    }

    /// Card 148 step 2g: the board's Bin, as the Notes Bin: each card with who deleted it and the
    /// days left, Restore and Delete forever (asked first). Restore puts it back where it came from.
    fn bin_ui(&mut self, ui: &mut Ui) {
        let can_edit = self.editable() && !self.pending;
        let may_forget = !self.not_owner;
        if let Some(note) = &self.bin_note {
            let r = ui.add(starbase_design::ui::copyable(egui::RichText::new(note.as_str()).color(house::ERROR)));
            house::target(ui.ctx(), "kanban:bin-note", r.rect);
        }
        let Some(board) = &mut self.board else { return };
        let look = theme::look();
        if board.bin.is_empty() && self.bin_note.as_deref() == Some(super::kanban_bin::LEGACY_FORGET) {
            self.bin_note = None;
        }
        if board.bin.is_empty() {
            let top = ui.cursor().min;
            house::empty_state(ui, None, "The bin is empty", "Cards you delete wait here for 30 days, then they are deleted for good.", None);
            house::target(ui.ctx(), "kanban:bin-empty", egui::Rect::from_min_max(top, ui.cursor().min.max(top + egui::vec2(1.0, 1.0))));
            return;
        }
        // Review low (2h): UTC days, as the server's stamps and its 30-day purge.
        let today = crate::datepicker::today_utc_serial();
        let (mut restore, mut forget) = (None, None);
        // Card 148 step 2h: the same line and Empty bin button as the Notes Bin.
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Cards in the bin are deleted for good after 30 days.").size(house::NOTE).color(theme::text_dim()));
            if can_edit && may_forget {
                let button = ui.add(house::secondary("Empty bin"));
                if target(ui, "kanban:empty-bin", button) {
                    self.empty_ask = Some(super::kanban_bin::empty_plan(board));
                }
            }
        });
        ui.add_space(house::S);
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, card) in board.bin.iter().enumerate() {
                let label = match card.number.filter(|_| board.numbering) {
                    Some(number) => format!("#{number}  {}", card.title),
                    None => card.title.clone(),
                };
                let row = blocks::list_row(ui, look, &label, None, false);
                house::target(ui.ctx(), &format!("kanban:binned:{index}"), row.rect);
                let area = row.rect.shrink2(vec2(18.0, 0.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = house::S;
                    if can_edit && may_forget {
                        let purge = ui.add(house::quiet("Delete forever"));
                        if target(ui, &format!("kanban:bin-forever:{index}"), purge) {
                            forget = Some(index);
                        }
                    }
                    if can_edit {
                        let back = ui.add(house::quiet("Restore"));
                        if target(ui, &format!("kanban:bin-restore:{index}"), back) {
                            restore = Some(index);
                        }
                    }
                    let days = super::kanban_bin::bin_days_left(card, today);
                    let colour = if days < 3 { house::ERROR } else { theme::text_dim() };
                    let info = ui.add(
                        egui::Label::new(egui::RichText::new(super::kanban_bin::bin_info(card, days)).size(house::NOTE).color(colour))
                            .selectable(false),
                    );
                    house::target(ui.ctx(), &format!("kanban:bin-days:{index}"), info.rect);
                });
            }
        });
        // Review M1 (2g): next to a live card with the same id the server restores it (its
        // `restore_card`), so its Bin copy goes too; the board is then read again and merged.
        let forget_plan = forget.and_then(|i| super::kanban_bin::forget_plan(board, i));
        let mut by_server = None;
        if let Some(index) = restore {
            let twin = board.bin.get(index).filter(|c| c.binned.is_some() && super::kanban_bin::live_twin(board, index));
            by_server = twin.map(|c| (c.uid, c.binned.clone().unwrap_or_default()));
            if by_server.is_none() {
                super::kanban_bin::restore_from_bin(board, index);
                self.bin_note = None;
                self.dirty = true;
            }
        }
        if let Some((uid, binned)) = by_server {
            let url = format!("api/files/{}/kanban/{uid}/restore?binned={}", enc(&self.id), enc(&binned));
            let ctx = ui.ctx().clone();
            self.request(&ctx, Method::Post, url, Some(b"{}".to_vec()), None, |_, _| Ok(Response::Restored));
            self.bin_op = true;
        }
        if let Some(plan) = forget_plan {
            self.forget_from_bin = Some(plan);
        }
    }

    /// "Delete forever" asks first; only the server's 200 removes the card (review L4). A card from
    /// before cards had ids can't be named to the server, so it is never sent: it stays in the Bin
    /// and the reason is shown.
    fn confirm_forget(&mut self, ctx: &egui::Context) {
        if self.forget_from_bin.is_none() {
            return;
        }
        match house::confirm(ctx, "kanban_forget", "Delete this card forever?", "It can't be restored after this.", "Delete forever") {
            blocks::Confirm::Yes => {
                let Some(plan) = self.forget_from_bin.take() else { return };
                self.run_plan(ctx, &plan);
            }
            blocks::Confirm::Cancel => self.forget_from_bin = None,
            blocks::Confirm::Open => {}
        }
    }

    /// Returns a workspace destination after pending board edits finish.
    fn ui(&mut self, ui: &mut Ui, photos: bool) -> Option<Workspace> {
        let reply_ctx = ui.ctx().clone();
        self.accept_reply(&reply_ctx);
        self.accept_poll();
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.poll(&ctx, now);
        if self.board.is_some() {
            let id = self.id.clone();
            self.moving.tick(&ctx, &id);
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        let mut exit = None;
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
                        if k.board.is_some() {
                            header::search(ui, &mut k.filter, "kanban_search", "Filter cards", "kanban:search");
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

        // Card 177 B4: under the top bar while the board's folder is being moved.
        blocks::message_bar::moving_bar(&ctx, theme::look(), self.moving.on(), ui.available_rect_before_wrap().top());
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::card()).corner_radius(16).inner_margin(egui::Margin::symmetric(24, 16)))
            .show(ui, |ui| {
                if let Some(why) = &self.not_here {
                    let page = NotOpen { thing: Thing::Board, why, keeps_trying: false, kept: &[] };
                    let (pressed, targets) = not_open_page(ui, theme::look(), &page);
                    for (name, rect) in targets {
                        house::target(ui.ctx(), &name, rect);
                    }
                    self.not_here_act = pressed;
                    return;
                }
                if self.finding {
                    let _ = house::status_line(ui, house::Status::Loading, "Opening the board…");
                    return;
                }
                if let Some(error) = &self.error {
                    ui.add(starbase_design::ui::copyable(egui::RichText::new(error).color(house::ERROR)));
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
                if self.board.is_some() {
                    ui.horizontal(|ui| {
                        ui.heading(self.name.strip_suffix(".kanban").unwrap_or(&self.name));
                        let editable = self.editable();
                        let board = self.board.as_mut().unwrap();
                        if !self.pending && editable {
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
                                let row = blocks::menu_row(ui, look, None, "       Fields...", "", true);
                                if target(ui, "kanban:fields", row) {
                                    self.fields_window = Some(FieldsWindow::default());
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
                            self.bin_open = false;
                        }
                        let bin = ui.selectable_label(self.bin_open, format!("Bin ({})", board.bin.len()));
                        if target(ui, "kanban:bin", bin) {
                            self.bin_open = !self.bin_open;
                            self.archive_open = false;
                        }
                    });
                }
                if self.bin_open {
                    self.bin_ui(ui);
                } else if self.archive_open {
                    self.archive_ui(ui);
                } else {
                    self.draw_board(ui);
                }
            });
        self.edit_ui(ui);
        self.fields_ui(&ctx);
        self.column_ui(&ctx);
        self.confirm_forget(&ctx);
        self.confirm_empty(&ctx);
        if exit.is_some() {
            self.commit_editor();
        }
        let look = theme::look();
        let bar = blocks::message_bar(&ctx, look, &mut self.message);
        if let Some(r) = bar.action {
            house::target(&ctx, "kanban:undo", r);
        }
        if bar.action_clicked {
            self.undo_card();
        }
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
        if self.error_kind.as_ref().is_some_and(kanban_save::Failure::waits_for_sign_in) {
            crate::account::wait_for_sign_in();
        }
        let back = crate::account::came_back();
        if std::mem::replace(&mut self.came_back, back) != back && self.error_kind.as_ref().is_some_and(kanban_save::Failure::waits_for_sign_in) {
            self.error = None;
            self.error_kind = None;
            self.retry_at = 0.0;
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
    /// The Kanban home is Drive's file-type page for boards (card 235), as for Sheets and Docs.
    fn show_kanban_home(&mut self) {
        self.kanban = None;
        self.navigate(super::View::Kind("board"));
    }

    /// At start-up: remember the board the address names; it opens once the file list has arrived.
    pub(super) fn boot_board(&mut self, ctx: &egui::Context) {
        self.pending_board = query_board();
        listen_for_history(ctx);
    }

    /// The file list was read, or could not be (`failed`): the board of the address opens, or why not is
    /// said in its place (card 647), and the address keeps it.
    pub(super) fn open_pending_board(&mut self, ctx: &egui::Context, failed: Option<&str>) {
        let Some(id) = self.pending_board.take() else { return };
        // Nothing was ever listed: Drive's own page says so, and its "Try again" leads here ("": signed
        // out, and the sign-in box is over it all).
        if self.kanban.is_none() && failed.is_some_and(|why| why.is_empty() || self.load_failed.is_some()) {
            self.pending_board = Some(id);
            return;
        }
        if self.open_kanban(ctx, &id) {
            return;
        }
        match kanban_open::not_listed(self.list_flight.out, failed) {
            Some(why) => self.kanban = Some(Kanban { id, not_here: Some(why), ..Kanban::default() }),
            None => self.pending_board = Some(id),
        }
    }

    /// Asks the server for a board that is not in the list this page has.
    fn find_board(&mut self, ctx: &egui::Context, id: String) {
        self.kanban = Some(Kanban { id: id.clone(), finding: true, ..Kanban::default() });
        self.pending_board = Some(id);
        self.refresh(ctx);
    }

    /// Back or Forward: show the board the address now names, or the Kanban home when it names none.
    pub(super) fn follow_history(&mut self, ctx: &egui::Context) {
        if !POPPED.with(|p| p.replace(false)) {
            return;
        }
        let named = query_board();
        // A board still looked for is not the one the address names now.
        self.pending_board.take_if(|id| Some(&*id) != named.as_ref());
        match (named, self.kanban.as_ref()) {
            (Some(id), Some(open)) if open.id == id => {}
            (Some(id), _) => {
                if !self.open_kanban(ctx, &id) {
                    // Changes that are not saved yet stay in sight.
                    if self.kanban.as_ref().is_some_and(Kanban::has_local_edit) {
                        set_board_url(None, false);
                    } else {
                        self.find_board(ctx, id);
                    }
                }
            }
            (None, Some(open)) if open.board.is_some() || open.pending || open.not_here.is_some() || open.finding => {
                self.show_kanban_home();
                self.refresh(ctx);
            }
            (None, _) => {}
        }
    }

    pub(super) fn kanban_ui(&mut self, ui: &mut Ui) {
        let photos = self.can_open_photos();
        theme::sync_dark(ui.ctx(), theme::drive_dark());
        let Some(board) = self.kanban.as_mut() else { return };
        let next = board.ui(ui, photos);
        self.top_shown = board.top;
        match board.not_here_act.take() {
            Some(Act::Home) => {
                set_board_url(None, false);
                self.pending_board = None;
                self.show_kanban_home();
                self.refresh(ui.ctx());
                return;
            }
            Some(Act::Again) => {
                let id = board.id.clone();
                self.find_board(ui.ctx(), id);
                return;
            }
            _ => {}
        }
        if let Some(next) = next {
            self.kanban = None;
            self.pending_board = None;
            set_board_url(None, false);
            self.switch_workspace(ui.ctx(), next);
            self.refresh(ui.ctx());
        }
    }

    /// Card 293 step 6: a board the New popup just made (`api/new`) opens here, with a history
    /// entry so Back returns to Drive (the old full-page "Board name" screen is gone).
    pub(super) fn open_made_board(&mut self, ctx: &egui::Context, id: &str, name: &str) {
        self.kanban = Some(Kanban::open(ctx, id, name, true));
        set_board_url(Some(id), true);
        self.refresh(ctx);
    }

    /// Opens without touching the address: used at start-up and by Back/Forward, where the address already names the board.
    pub(super) fn open_kanban(&mut self, ctx: &egui::Context, id: &str) -> bool {
        let Some(file) = self.file(id).filter(|file| is_board(&file.name)) else { return false };
        let mut board = Kanban::open(ctx, id, &file.name, super::may_edit(&file.role));
        // Review low (2g): the server lets only the board's owner (its space) delete forever.
        board.not_owner = !self.space.is_empty() && file.owner != self.space;
        self.kanban = Some(board);
        true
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

    /// Card 172/94: the open card was deleted by someone else: the text is kept and the user is asked.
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
        assert_eq!(k.gone, Some("removed"), "card 94: asks Keep as new card / Discard before saving");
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
        k.inbox.push(Response::TimedOut);
        k.outstanding = 1;
        k.accept_reply(&ctx);
        assert!(!k.pending && k.dirty && k.error.is_none(), "timed-out save must go back to unsaved, retrying");
        assert_eq!(k.board.as_ref().unwrap().columns[0].cards.len(), 1);
        assert!(k.retry_at >= 2.0, "first retry waits");
        k.inbox.push(Response::TimedOut);
        k.outstanding = 1;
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

/// Card 148 step 2g: Delete sends a card to the board's Bin (never for good); the Bin lists,
/// restores and deletes forever as the Notes Bin does.
#[cfg(test)]
mod bin_tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    fn card(uid: u64, title: &str) -> Card {
        Card { uid, title: title.into(), ..Card::default() }
    }

    fn kanban(board: Board) -> std::cell::RefCell<Kanban> {
        let mut k = Kanban::default();
        k.board = Some(board);
        k.writable = true;
        std::cell::RefCell::new(k)
    }

    /// Done when: the Bin shows each card with who deleted it and its days left; Restore puts it
    /// back in the column it came from.
    #[test]
    fn bin_lists_and_restores_to_its_column() {
        let mut board = Board::default();
        let today = crate::datepicker::today_serial();
        let (y, m, d) = starbase_design::days::ymd(today - 18);
        board.bin.push(Card {
            binned: Some(format!("{y:04}-{m:02}-{d:02}T10:00:00Z")),
            deleted_by: Some("ben".into()),
            from: Some("Done".into()),
            ..card(3, "Ship it")
        });
        let k = kanban(board);
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui(|ui| k.borrow_mut().bin_ui(ui));
        h.run();
        h.get_by_label("Deleted by ben \u{b7} 12 days left");
        h.get_by_label("Delete forever");
        h.get_by_label("Restore").click();
        h.run();
        let k = k.borrow();
        let b = k.board.as_ref().unwrap();
        assert!(b.bin.is_empty());
        let done = b.columns.iter().find(|c| c.name == "Done").unwrap();
        assert_eq!(
            done.cards.iter().map(|c| (c.title.as_str(), c.binned.is_none(), c.from.is_none())).collect::<Vec<_>>(),
            [("Ship it", true, true)]
        );
    }
}
