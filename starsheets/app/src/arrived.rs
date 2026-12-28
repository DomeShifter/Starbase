//! Messages that arrive by themselves (card 516): a change the server refused, "Couldn't save",
//! something another person did. They wait here and show in a bar inside the cells, the newest first:
//! what was just refused is never hidden under what came before.
//! The bar takes no keys, so what is being typed goes on into its cell and Enter never closes a
//! message unread: only its Close does. Escape has nothing to do with it.
//!
//! What answers the person's own key or click stays a box (`SheetApp::message`, messages.rs), and
//! so do, until the next slice, the messages after which nothing is saved here any more.

use std::cell::RefCell;
use std::sync::Arc;

use gridcraft_engine::model::{Cell, Workbook};
use gridcraft_ui_egui::SheetApp;

use crate::house;
use crate::messages::NOT_ENTERED;

struct Arrived {
    title: String,
    text: String,
    /// The spreadsheet it is about (its document here) and that one's name.
    doc: Option<u64>,
    file: String,
    /// The cells it is about, where known ("D3").
    place: Option<String>,
    /// When it came last, and how often.
    at: String,
    times: u32,
    /// "Couldn't save": gone once saving works again.
    not_saved: bool,
}

thread_local! {
    /// How many messages said that a change was not taken. Only counts up (Move to bin compares).
    static REFUSALS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static WAITING: RefCell<Vec<Arrived>> = const { RefCell::new(Vec::new()) };
}

fn file(app: &SheetApp) -> (Option<u64>, String) {
    app.session.active().map(|d| (Some(d.uid), d.display_title())).unwrap_or_default()
}

/// The time on the person's clock, "14:03".
fn clock() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        let d = js_sys::Date::new_0();
        format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
    }
    #[cfg(not(target_arch = "wasm32"))]
    chrono::Local::now().format("%H:%M").to_string()
}

fn add(app: &SheetApp, title: &str, text: String, place: Option<String>, not_saved: bool) {
    count_refusal(title);
    let (doc, file) = file(app);
    WAITING.with_borrow_mut(|all| {
        // The same words about the same cells, or saving that still fails: one message, counted.
        let same =
            |m: &&mut Arrived| m.doc == doc && m.not_saved == not_saved && (not_saved || (m.title == title && m.text == text && m.place == place));
        if let Some(i) = all.iter_mut().position(|mut m| same(&mut m)) {
            let m = all.remove(i);
            all.push(Arrived { text, at: clock(), times: m.times + 1, ..m });
        } else {
            all.push(Arrived { title: title.into(), text, doc, file, place, at: clock(), times: 1, not_saved });
        }
    });
}

/// A message about the open spreadsheet, and the cells it is about where known (`cells_changed`).
pub fn say(app: &SheetApp, title: &str, text: String, place: Option<String>) {
    add(app, title, text, place, false);
}

/// Card 529: a change was refused (`why`; `text` starts with it and may go on with a line for each
/// value that was not put in). Many values typed on a lost connection are refused one by one: they
/// make one message, a list that grows.
pub fn refused(app: &SheetApp, why: &str, text: String, place: Option<String>) {
    let doc = file(app).0;
    let lines = text.strip_prefix(why).filter(|rest| rest.starts_with('\n'));
    let added = WAITING.with_borrow_mut(|all| {
        let at = all.iter().rposition(|m| m.doc == doc && m.title == NOT_SAVED && m.text.starts_with(why) && m.text.contains('\n'));
        let Some((at, lines)) = at.zip(lines) else { return false };
        let m = all.remove(at);
        // The list names the cells.
        all.push(Arrived { text: m.text + lines, at: clock(), place: None, ..m });
        true
    });
    if added {
        count_refusal(NOT_SAVED);
    } else {
        say(app, NOT_SAVED, text, place);
    }
}

/// Titles of messages about something typed that is not in the file.
const LOST: [&str; 3] = [NOT_SAVED, NOT_ENTERED, starsheets_sync::queue::CHECK_LAST];

/// What was typed, in a message about one text that was not entered: below its first empty line.
fn typed<'a>(title: &str, text: &'a str) -> Option<&'a str> {
    text.split_once("\n\n").map(|(_, typed)| typed).filter(|_| title == NOT_ENTERED)
}

fn count_refusal(title: &str) {
    if LOST.contains(&title) {
        REFUSALS.set(REFUSALS.get() + 1);
    }
}

/// How often something typed was refused since the page was opened.
#[cfg(any(target_arch = "wasm32", test))]
pub fn refusals() -> u32 {
    REFUSALS.get()
}

const NOT_SAVED: &str = "Change not saved";

/// Whether a message about changes that are not in the file still waits: what was typed is nowhere
/// else any more, so leaving the page asks first.
pub fn unread_changes() -> bool {
    WAITING.with_borrow(|all| all.iter().any(|m| LOST.contains(&m.title.as_str())))
}

/// The open spreadsheet couldn't be saved.
pub fn not_saved(app: &SheetApp, why: &str) {
    add(app, "Starbase Sheets", format!("Couldn't save: {why}"), None, true);
}

/// Saving the open spreadsheet works again: "Couldn't save" is no longer true.
pub fn save_works(app: &SheetApp) {
    let (doc, _) = file(app);
    WAITING.with_borrow_mut(|all| all.retain(|m| !(m.not_saved && m.doc == doc)));
}

/// The cells whose content differs between two copies of a workbook, in words: "D3", "D3:E5", "D3
/// and 4 more cells". None when there are none, or on more than one sheet.
pub fn cells_changed(before: &Workbook, now: &Workbook) -> Option<String> {
    // A formula's result and a cell's looks are not what the person put in.
    fn content(c: Option<&Cell>) -> Option<&Cell> {
        c.filter(|c| c.has_content())
    }
    fn same(a: Option<&Cell>, b: Option<&Cell>) -> bool {
        match (content(a), content(b)) {
            (Some(a), Some(b)) => a.formula == b.formula && a.py == b.py && (a.formula.is_some() || a.value == b.value),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
    let mut said = None;
    for sheet in &now.sheets {
        let Some(was) = before.sheets.iter().find(|s| s.name == sheet.name).filter(|s| !Arc::ptr_eq(s, sheet)) else { continue };
        let mut cells = was.cells.diff(&sheet.cells);
        cells.retain(|c| !same(was.cell(*c), sheet.cell(*c)));
        let Some(first) = cells.iter().min_by_key(|c| (c.row, c.col)).copied() else { continue };
        if said.is_some() {
            return None;
        }
        let (rows, cols) = (cells.iter().map(|c| c.row), cells.iter().map(|c| c.col));
        let (bottom, left, right) = (rows.max()?, cols.clone().min()?, cols.max()?);
        let block = (bottom - first.row + 1) as usize * (right - left + 1) as usize;
        let place = match cells.len() {
            1 => first.a1(),
            n if n == block => format!("{}:{}", first.a1(), gridcraft_engine::core::CellRef { row: bottom, col: right }.a1()),
            2 => format!("{} and 1 more cell", first.a1()),
            n => format!("{} and {} more cells", first.a1(), n - 1),
        };
        said = Some(if now.sheets.len() > 1 { format!("{place} on {}", sheet.name) } else { place });
    }
    said
}

/// The line under a message: which spreadsheet (when another one is open now), which cells, when
/// and how often it came, and which of how many it is.
fn foot(m: &Arrived, open: Option<u64>, of: usize) -> String {
    let file = (m.doc != open && !m.file.is_empty()).then(|| m.file.clone());
    let at = if m.times > 1 { format!("{} times, last at {}", m.times, m.at) } else { m.at.clone() };
    let count = (of > 1).then(|| format!("1 of {of}"));
    [file, m.place.clone(), Some(at), count].into_iter().flatten().collect::<Vec<_>>().join(" \u{00B7} ")
}

/// What waits, for the test hook: the newest one's words, and how many there are.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn state(app: &SheetApp) -> serde_json::Value {
    WAITING.with_borrow(|all| {
        all.last().map_or(
            serde_json::Value::Null,
            |m| serde_json::json!({ "title": m.title, "text": m.text, "foot": foot(m, file(app).0, all.len()), "count": all.len() }),
        )
    })
}

#[derive(Default)]
pub struct Bar {
    /// What had the keyboard when no click was on the bar.
    focus: Option<egui::Id>,
    /// What was typed in GridCraft's Name Box then: it forgets that when it loses the keyboard.
    name_box: Option<String>,
    /// The words on screen, and when they took the place of others that were being read.
    shown: Option<(String, String)>,
    since: Option<f64>,
}

/// A press on Close so soon (seconds) after a newer message came in its place was meant for the one
/// before.
const MEANT: f64 = 0.5;

impl Bar {
    /// The newest message, inside the sheet's cells and never over the cell in use. `inside`: where,
    /// when no cells are on screen.
    pub fn ui(&mut self, app: &mut SheetApp, ctx: &egui::Context, inside: Option<egui::Rect>) {
        let doc = file(app).0;
        let Some((title, text, foot)) = WAITING.with_borrow(|all| all.last().map(|m| (m.title.clone(), m.text.clone(), foot(m, doc, all.len()))))
        else {
            (self.focus, self.shown) = (None, None);
            return;
        };
        let words = (title, text);
        if self.shown.as_ref().is_some_and(|shown| *shown != words) {
            self.since = Some(ctx.input(|i| i.time));
        }
        self.shown = Some(words.clone());
        let (title, text) = words;
        let cells = app.grid.cells_rect.filter(|_| inside.is_none());
        // By the cell itself, not by what is typed in it: the bar never jumps while someone types.
        let low = |cells: egui::Rect| {
            let active = app.editor.as_ref().map(|e| e.cell).or(app.session.active().map(|d| d.selection.active))?;
            Some(crate::linkcard::cell_rect(app, active)?.center().y > cells.center().y)
        };
        let top = cells.and_then(low).unwrap_or(false);
        let inside = cells.or(inside).unwrap_or(ctx.content_rect());
        let typed = typed(&title, &text);
        let out =
            starbase_design::ui::message_bar::notice_bar(ctx, crate::theme::look(), [&title, &text, &foot], typed.map(|_| "Copy text"), inside, top);
        for (name, rect) in [("arrived", out.bar), ("arrived:close", out.close), ("arrived:copy", out.action)] {
            if let Some(rect) = rect {
                house::target(ctx, name, rect);
            }
        }
        // A click on the bar leaves the keyboard where it was: a text field lets go of it on any
        // click beside it, and what is typed next would go elsewhere, or nowhere. A click on a card or
        // dialog over the bar is theirs.
        let clicking = ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_down() || i.pointer.any_released());
        let on_bar = starbase_design::ui::message_bar::on_notice_bar(ctx);
        let now = ctx.memory(|m| m.focused());
        match self.focus {
            Some(id) if clicking && on_bar && now != Some(id) => {
                ctx.memory_mut(|m| m.request_focus(id));
                if id == egui::Id::unique("gridcraft.name_box") {
                    app.name_box = self.name_box.clone();
                }
            }
            _ => (self.focus, self.name_box) = (now, app.name_box.clone()),
        }
        if let Some(typed) = typed.filter(|_| out.action_clicked) {
            ctx.copy_text(typed.to_string());
        }
        if out.closed && self.since.is_none_or(|since| ctx.input(|i| i.time) - since >= MEANT) {
            WAITING.with_borrow_mut(Vec::pop);
            // What comes to light now was not put in its place just as she pressed.
            (self.shown, self.since) = (None, None);
            ctx.request_repaint();
        }
    }
}

/// Tests can share a thread, and with it what waits.
#[cfg(test)]
pub fn empty() {
    WAITING.with_borrow_mut(Vec::clear);
}

/// The words of everything that waits, oldest first.
#[cfg(test)]
pub fn texts() -> Vec<String> {
    WAITING.with_borrow(|all| all.iter().map(|m| m.text.clone()).collect())
}
