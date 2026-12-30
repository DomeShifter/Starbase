//! Live editing, shared by the server and the web app (docs/live-editing.md).
//!
//! The server holds the true copy of an open file and applies changes in the order they arrive.
//! A change is normally a GridCraft command with the sheet, selection and input locale it ran
//! with ([`Change::Cmd`]); the server runs the same engine, so replaying gives the same result,
//! which the change's fingerprint checks. A command that depends on more than that (a paste reads
//! the tab's own clipboard) travels as the finished state of the sheets it changed
//! ([`Change::State`]).

use std::cell::OnceCell;
use std::sync::Arc;

use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::{Cell, Sheet, Workbook};
use gridcraft_engine::selection::Selection;
use gridcraft_engine::{KeptComments, Session};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

pub use still::{Since, Undid, apply_noting, back, cell_still_there, follow, moves_known, nothing_moved, same_entries};

/// Tabs and server must run the same engine. CI sets STARSHEETS_BUILD to the commit for both.
/// How tabs and the server talk. Bump it when a message changes shape: only then must open tabs
/// reload. (A tab on another build of the same protocol keeps working: replayed changes are
/// checked by fingerprint, and a difference falls back to sending the finished state.) Also bump
/// it when fingerprints are worked out differently (4: only a change's differing cells, no JSON
/// per cell), or every change from an older tab would fall back to the finished state.
/// 5: Hello says which version of the file the tab already has; Welcome can then leave the
/// workbook out; spilled array values travel with whole workbooks and sheets.
/// 6: a formula whose result alone moved (NOW()) is left out of an edit's fingerprint.
/// 7: messages from `PACK_FROM` bytes on travel compressed as binary frames.
/// 8: the server names each connection (Welcome `you`; Applied, People and Presence use that
/// name), so one tab can't pass itself off as another; `NoAccess` when the file stops being
/// shared with you while it's open.
/// 9: sheets have a grid size (`grid_rows`/`grid_cols`), in fingerprints and in sheet JSON; an
/// older tab would drop it and turn a sized sheet back into a full grid.
/// 10: IMPORTRANGE: the workbook's imports (what other files' ranges held when the server read
/// them) are in the whole-file fingerprint and travel in the workbook's JSON; an older tab
/// would neither show nor keep them.
/// 11: a tab's change numbers go on from what the server knows, Welcome says which of them were
/// taken (`done`) and whether the file is saved (`dirty`), undo and redo have a number too, and a
/// tab can say it gave a change up (`Dropped`).
/// 12: notes and comments that meet on one cell become one (card 580: `was`, `new`, `of` and `seen`
/// in their commands). An older tab would show the merged ones wrongly, which no fingerprint tells
/// (they leave comments out), and put its own over somebody else's.
/// 13: a number written over a .csv's price keeps all its digits (card 668). An older tab's finished state
/// (a paste) would have it in the price's format, and the file rounded.
pub const PROTOCOL: u32 = 13;

/// The code the server closes a connection with after it sent every answer it had: a change of the
/// tab that is still unanswered then was not taken (card 401). Only on a connection that had its
/// Welcome: before that the server has not said what it took on an earlier one.
pub const ALL_ANSWERED: u16 = 4001;

pub const BUILD: &str = match option_env!("STARSHEETS_BUILD") {
    Some(b) => b,
    None => "dev",
};

// ---------------------------------------------------------------- messages

// Messages are adjacently tagged (`{"t": "welcome", "c": {…}}`): with the tag first, serde reads
// the content straight from the text, so a whole workbook or sheet can stay raw JSON text
// ([`Whole`]) instead of a `serde_json::Value` tree, which took about 1.5 KB a cell (protocol 3).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", content = "c", rename_all = "snake_case")]
pub enum ToServer {
    /// First message: the file (its id), the tab's build and a random id for this tab. The id
    /// only lets the same person's tab undo its own earlier changes after reconnecting; the
    /// server names the connection itself (Welcome `you`, protocol 8).
    Hello {
        file: String,
        build: String,
        client: String,
        /// PROTOCOL (0 from tabs older than it).
        #[serde(default)]
        protocol: u32,
        /// The version (ETag) of the file this tab opened and hasn't changed since: when the
        /// server's copy is that version, Welcome doesn't send the workbook again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        have: Option<String>,
        /// Card 424: the username this page was loaded for, once it knows (older tabs send none).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<String>,
        /// Card 706: the revision of the server's copy this tab has, when it was connected before and its
        /// copy is right for sure (`Queue::last`): Welcome then says whether cells moved `since`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last: Option<u64>,
    },
    /// A change made on top of the server's revision `base`. `cseq`: its number, above every one
    /// the server knows of (`Done::upto`), and the same when it is sent again.
    /// `made`: the revision on screen when the person did it, never a newer one, also when it is
    /// sent again (card 529). None: a tab from before this was sent. One that can't be read is 0,
    /// which no room can place, so the change is refused.
    Change {
        cseq: u64,
        base: u64,
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "revision_made")]
        made: Option<u64>,
        change: Change,
    },
    /// Undo or redo this person's latest change here. `cseq`: a number like a change's. `heard`:
    /// the newest revision the tab had heard of when it was asked for (card 401).
    Undo {
        cseq: u64,
        heard: Option<u64>,
    },
    Redo {
        cseq: u64,
        heard: Option<u64>,
    },
    /// The tab gave change `cseq` up (too big to send, or refused already): the server must not
    /// wait for it as a finished state.
    Dropped {
        cseq: u64,
    },
    /// The tab's copy doesn't match the server's: send the whole file again.
    Resync,
    /// Where this tab is (its sheet and selection), for other people's screens.
    Presence {
        sheet: usize,
        sel: Selection,
    },
}

/// Someone with the file open: one entry per tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub client: String,
    pub username: String,
    pub name: String,
    pub colour: String,
    /// What they may do now: "edit" or "view" (card 661; a word, so that another one can be added).
    /// Empty from a server that doesn't say.
    #[serde(default)]
    pub can: String,
}

/// The last change to a file: who (their display name) and when (Unix seconds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LastEdit {
    pub by: String,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", content = "c", rename_all = "snake_case")]
pub enum ToClient {
    /// The file as the server has it, at revision `seq`. No `workbook` when the tab already has
    /// it (its Hello `have`): then `hash` is its fingerprint, to check that's so.
    Welcome {
        seq: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workbook: Option<Whole>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        spills: Vec<SheetSpill>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hash: Option<String>,
        /// False for someone who may only view the file.
        #[serde(default = "yes")]
        can_edit: bool,
        /// Who changed the file last and when, where known (the title row's save symbol).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last_edit: Option<LastEdit>,
        /// This connection's name, made by the server: `Applied`, `People` and `Presence` call
        /// this tab that (protocol 8). A Welcome can come again on an open connection when what
        /// you may do changes (your sharing was changed to view only, or back).
        #[serde(default)]
        you: String,
        /// What became of the changes this tab sent (card 401).
        #[serde(default)]
        done: taken::Done,
        /// Something in the file as sent here is not saved yet, and why the last save failed (None:
        /// it didn't). A `Saved` follows once it is.
        #[serde(default)]
        dirty: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        save_problem: Option<String>,
        /// When the file was last saved (Unix seconds), by the server's clock (card 640).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        saved_at: Option<i64>,
        /// The file is in the Bin now, as `Moved` says: a tab that was away heard nothing of it (card 640).
        #[serde(default)]
        binned: bool,
        /// Whether cells moved since the Hello's `last` (card 706). Absent: some may have, it isn't known,
        /// or a server from before this was sent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<Since>,
    },
    /// A change everyone applies (also the sender's acknowledgement).
    Applied {
        seq: u64,
        client: String,
        cseq: u64,
        change: Change,
        /// For an undo or redo, which has no `client`: whose it was and what it moved (card 706).
        /// Absent: not one, or a server from before this was sent. Older tabs leave it unread.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        undo: Option<Undid>,
    },
    /// The server couldn't apply this change; the tab drops it.
    Rejected { cseq: u64, why: String },
    /// The answer to undo or redo `cseq`, after the change it made. `why`: it was not done, and the
    /// tab doesn't know that yet.
    Undone { cseq: u64, why: Option<String> },
    /// Replaying gave a different result: send this change as its finished state, then the
    /// changes after it again.
    NeedState { cseq: u64 },
    /// Replace the whole file (undo, redo, or a tab that fell out of step).
    Reset {
        seq: u64,
        workbook: Whole,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        spills: Vec<SheetSpill>,
    },
    /// The fingerprint of the whole file at `seq`, to check against.
    Check { seq: u64, hash: String },
    /// Saved to the server's folder (Unix seconds).
    Saved { at: i64 },
    /// Saving failed, and why. It is tried again; a `Saved` follows once it worked.
    NotSaved { why: String },
    /// Saving works again; changes made meanwhile are still to be saved (a `Saved` follows).
    SaveWorks,
    /// Something to tell the person ("Can't undo: …").
    Message { text: String },
    /// Instead of a Welcome: the page belongs to somebody else than the person signed in now (card 424).
    /// The tab keeps what it has, says `text` and tries again.
    OtherPerson { text: String },
    /// The file was renamed or moved (by anyone, here or elsewhere): its name and folder now.
    /// `binned`: it went to the bin (changes aren't saved until it's restored).
    /// `away`: it is not in the bin but can't be found where it was; `binned` is set too, for older tabs.
    Moved {
        name: String,
        folder: String,
        binned: bool,
        #[serde(default)]
        away: bool,
    },
    /// The tab runs a different build than the server: reload the page.
    Reload,
    /// Everyone who has the file open now (this tab included).
    People { people: Vec<Person>, you: String },
    /// Where someone is.
    Presence { client: String, sheet: usize, sel: Selection },
    /// You may not open this file (any more): the tab stops connecting and keeps what it shows.
    NoAccess { text: String },
}

fn yes() -> bool {
    true
}

fn revision_made<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Ok(Some(Json::deserialize(d)?.as_u64().unwrap_or(0)))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "k", content = "c", rename_all = "snake_case")]
pub enum Change {
    Cmd { sheet: usize, sel: Selection, id: String, params: Json, locale: InputLocale, fp: String },
    State { patch: Patch },
}

/// A workbook (or sheet) as JSON text, sent and read as it is: never a `serde_json::Value`.
pub type Whole = Box<serde_json::value::RawValue>;

/// The finished state of a change: the workbook's parts other than sheets, and each sheet either
/// unchanged (`keep`: its index in the workbook the change was made on) or in full.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Patch {
    pub rest: Whole,
    pub sheets: Vec<PatchSheet>,
    /// What array formulas spill on the sheets sent whole (JSON leaves it out).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spills: Vec<SheetSpill>,
    /// The command that made it (`state_change`). Empty: a tab that doesn't say, or the server.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

/// The values array formulas spill on one sheet (`sheet`: its index), which a workbook's JSON
/// leaves out (it's calculation state). Sent beside a whole workbook or sheet, so the tab that
/// gets it shows them without calculating the whole file again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetSpill {
    pub sheet: usize,
    pub values: Vec<(CellRef, gridcraft_engine::core::Value)>,
    pub ranges: Vec<(CellRef, gridcraft_engine::core::RangeRef)>,
}

fn spill_of(i: usize, sh: &Sheet) -> Option<SheetSpill> {
    (!sh.spill.is_empty() || !sh.spill_ranges.is_empty()).then(|| SheetSpill {
        sheet: i,
        values: sh.spill.iter().map(|(k, v)| (*k, v.clone())).collect(),
        ranges: sh.spill_ranges.iter().map(|(k, r)| (*k, *r)).collect(),
    })
}

/// What every sheet of `wb` spills.
pub fn workbook_spills(wb: &Workbook) -> Vec<SheetSpill> {
    wb.sheets.iter().enumerate().filter_map(|(i, sh)| spill_of(i, sh)).collect()
}

fn put_spills(wb: &mut Workbook, spills: &[SheetSpill]) {
    for s in spills {
        if let Some(sh) = wb.sheet_mut(s.sheet) {
            sh.spill = s.values.iter().cloned().collect();
            sh.spill_ranges = s.ranges.iter().copied().collect();
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchSheet {
    Keep(usize),
    Sheet(Whole),
}

fn whole<T: Serialize + ?Sized>(v: &T) -> Whole {
    serde_json::value::to_raw_value(v).unwrap_or_else(|_| serde_json::value::RawValue::from_string("null".into()).expect("null"))
}

/// How typed input is read (dates, number separators): the person's setting, which is
/// thread-local in GridCraft, so it travels with each command.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InputLocale {
    pub day_first: bool,
    pub date: String,
    pub time: String,
    pub number: Option<String>,
    pub decimal: Option<char>,
    pub group: Option<char>,
}

thread_local! {
    static LOCALE: std::cell::RefCell<InputLocale> = std::cell::RefCell::new(InputLocale::default());
}

impl InputLocale {
    /// Hands the locale to GridCraft's input reader and remembers it as this thread's.
    pub fn apply(&self) {
        use gridcraft_engine::core::parse;
        let (date, time) = (Some(self.date.as_str()).filter(|s| !s.is_empty()), Some(self.time.as_str()).filter(|s| !s.is_empty()));
        let datetime = date.zip(time).map(|(d, t)| format!("{d} {t}"));
        parse::set_input_locale(self.day_first, date, time, datetime.as_deref(), self.number.as_deref());
        // Without its own: the usual ones, never those somebody else left on this thread.
        let (decimal, group) = self.decimal.zip(self.group).unwrap_or(('.', ','));
        parse::set_number_separators(decimal, group);
        LOCALE.with(|l| *l.borrow_mut() = self.clone());
    }
    /// The locale last applied on this thread.
    pub fn current() -> InputLocale {
        LOCALE.with(|l| l.borrow().clone())
    }
}

// ---------------------------------------------------------------- which commands replay

/// Commands that read more than the workbook, sheet, selection and locale, so they travel as
/// their finished state. Anything missed here is caught by the fingerprint check.
pub fn replayable(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    !["paste", "copied", "formatpainter", "autofit", "picture", "file.", "import", "fromtext", "script", "macro"].iter().any(|w| id.contains(w))
}

/// Whether the server may run this command for a tab: only undoable editing commands, and never
/// one that reaches files, the network, macros, scripts or printing (a tab sends anything else as
/// its finished state, which is only data).
pub fn server_allows(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    let denied = [
        "file.",
        "macro",
        "automate.",
        "script",
        "python",
        "control.",
        "app.",
        "window.",
        "print",
        "export",
        "link.open",
        "data.get",
        "data.refresh",
        "data.from",
        "data.query",
        "picture",
        "object",
        "addin",
        "options",
        "solver",
        "equation",
    ];
    gridcraft_engine::find_command(id).is_some_and(|spec| spec.undoable) && !denied.iter().any(|d| lower.contains(d))
}

// ---------------------------------------------------------------- applying changes

/// Runs a command the way it ran where it was made: on `sheet`, with `sel` and `locale`, without
/// adding an undo step or a sync step here. This tab's own sheet, selection, locale and history
/// come back afterwards.
pub fn apply_cmd(s: &mut Session, sheet: usize, sel: &Selection, id: &str, params: &Json, locale: &InputLocale) -> Result<(), String> {
    // Card 580: only a page from before `seen` sends none; what it saw can't be told.
    if gridcraft_engine::COMMENT_DELETES.contains(&id) && params.get("seen").is_none() {
        return Err(NOT_SEEN.into());
    }
    // Card 529: never on another sheet instead.
    if s.active().is_some_and(|d| d.wb.sheet(sheet).is_none()) {
        return Err(NO_SHEET.into());
    }
    let log = s.sync_log.take();
    let requests = s.ui_requests.len();
    let Some(d) = s.active_mut() else {
        s.sync_log = log;
        return Err("no workbook".into());
    };
    let (view_sheet, view_sel, undo, redo) = (d.wb.active_sheet(), d.selection.clone(), d.undo.clone(), d.redo.clone());
    // This tab's sheet by identity: someone else's new sheet before it moves it along.
    let view_uid = d.wb.sheets.get(view_sheet).map(|sh| sh.uid.get());
    d.wb.set_active_sheet(sheet);
    d.selection = sel.clone();
    let theirs = locale.enter();
    // Someone else's change is applied in a view-only tab too.
    let read_only = std::mem::take(&mut s.read_only);
    // Their tab's own rule judged who may delete a comment thread (card 400), not this one's.
    let thread_rule = s.thread_rule.take();
    let result = s.execute(id, params.clone());
    s.read_only = read_only;
    s.thread_rule = thread_rule;
    drop(theirs);
    s.ui_requests.truncate(requests);
    if let Some(d) = s.active_mut() {
        d.undo = undo;
        d.redo = redo;
        let back = view_uid.and_then(|u| d.wb.sheets.iter().position(|sh| sh.uid.get() == u)).unwrap_or(view_sheet);
        d.wb.set_active_sheet(back.min(d.wb.sheets.len().saturating_sub(1)));
        d.selection = view_sel;
    }
    s.sync_log = log;
    result.map(|_| ()).map_err(|e| refusal(id, &e))
}

/// Why a change was refused, as the person who made it reads it. A merge or split is asked about
/// before it is sent, so when it would lose something here, somebody else's change came first.
fn refusal(id: &str, e: &gridcraft_engine::EngineError) -> String {
    let done = match id {
        "data.textToColumns" => "split",
        "home.mergeCells" | "home.mergeCenter" | "home.mergeAcross" | "home.mergeDown" => "merged",
        _ => return e.to_string(),
    };
    match e {
        gridcraft_engine::EngineError::Confirm(_) => format!("Someone changed these cells first, so nothing was {done}. Please try again."),
        e => e.to_string(),
    }
}

/// Applies any change to the session's active workbook. Another person's delete tells this one nothing.
pub fn apply(s: &mut Session, change: &Change) -> Result<(), String> {
    apply_own(s, change).map(drop)
}

/// The same, for a change made here: also the notes and comments it left (card 580).
pub fn apply_own(s: &mut Session, change: &Change) -> Result<Option<KeptComments>, String> {
    let waits = s.kept.take();
    let done = put(s, change);
    let kept = std::mem::replace(&mut s.kept, waits);
    done.map(|()| kept)
}

fn put(s: &mut Session, change: &Change) -> Result<(), String> {
    match change {
        Change::Cmd { sheet, sel, id, params, locale, .. } => apply_cmd(s, *sheet, sel, id, params, locale),
        Change::State { patch } => {
            let current = s.active().map(|d| d.wb.clone()).ok_or("no workbook")?;
            // The sender's finished state: values (spilled ones too) as it calculated them, and
            // every sheet whose values its change moved comes whole, so nothing to recalculate.
            let wb = apply_patch(&current, patch)?;
            set_workbook(s, wb);
            Ok(())
        }
    }
}

/// Which sheet of `now` is sheet `i` of `shown`: the same one or, come again as a new one, the one with
/// its name or, renamed by the same change, the one in its place. None: it was deleted.
pub fn same_sheet(shown: &Workbook, i: usize, now: &Workbook) -> Option<usize> {
    let was = shown.sheet(i)?;
    let renamed = || now.sheet(i).is_some_and(|sh| !shown.sheets.iter().any(|s| s.name == sh.name));
    let itself = now.sheets.iter().position(|sh| sh.uid.get() == was.uid.get());
    itself.or_else(|| now.sheets.iter().position(|sh| sh.name == was.name)).or_else(|| renamed().then_some(i))
}

/// The sheet of `wb` to show where `shown` was in view: the same one, or the one in its place.
fn view_in(shown: &Workbook, wb: &Workbook) -> usize {
    let view = shown.active_sheet();
    same_sheet(shown, view, wb).unwrap_or(view).min(wb.sheets.len().saturating_sub(1))
}

/// Puts `wb` in place of the active workbook, keeping this tab's sheet and selection.
pub fn set_workbook(s: &mut Session, wb: Workbook) {
    if let Some(d) = s.active_mut() {
        wb.set_active_sheet(view_in(&d.wb, &wb));
        d.wb = Arc::new(wb);
        d.calc.rebuild(&d.wb);
    }
}

/// Puts an `Arc` workbook back (a copy this side already had), keeping sheet and selection.
pub fn restore_workbook(s: &mut Session, wb: &Arc<Workbook>) {
    if let Some(d) = s.active_mut() {
        wb.set_active_sheet(view_in(&d.wb, wb));
        d.wb = wb.clone();
        d.calc.rebuild(&d.wb);
    }
}

// ---------------------------------------------------------------- undo of one change among others

/// Why an undo (or redo) can't be done, in plain words. The first press leaves the step where it is, a second one drops it.
pub const UNDO_CHANGED: &str = "Can't undo: someone has changed those cells since. Undo again to skip this change.";
pub const UNDO_LAYOUT: &str = "Can't undo that change any more: it changed more than cells (rows, columns, sheets or rules) and someone has edited the file since. Undo again to skip this change.";
/// Card 682: at the addresses the change names other cells may stand now.
pub const UNDO_MOVED: &str =
    "Can't undo: rows, columns or cells have moved since, so this could change the wrong ones. Undo again to skip this change.";
pub const REDO_MOVED: &str =
    "Can't redo: rows, columns or cells have moved since, so this could change the wrong ones. Redo again to skip this change.";
pub const REDO_CHANGED: &str = "Can't redo: someone has changed those cells since. Redo again to skip this change.";
pub const REDO_LAYOUT: &str = "Can't redo that change any more: it changed more than cells (rows, columns, sheets or rules) and someone has edited the file since. Redo again to skip this change.";

/// Two cells hold the same thing (a formula's result may differ: it follows other cells).
pub fn same_cell(a: Option<&gridcraft_engine::model::Cell>, b: Option<&gridcraft_engine::model::Cell>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.style == b.style && a.formula == b.formula && a.py == b.py && (a.formula.is_some() || a.value == b.value),
        (None, None) => true,
        (Some(c), None) | (None, Some(c)) => {
            c.formula.is_none()
                && c.py.is_none()
                && matches!(c.value, gridcraft_engine::core::Value::Empty)
                && c.style == gridcraft_engine::model::StyleId::DEFAULT
        }
    }
}

/// Whether two workbooks hold the same in everything a file keeps, unlike [`fingerprint`], which leaves out comments, charts,
/// rules and more (card 518). Only the results of formulas, the sheet in view and the selection may differ. Compared as they
/// travel between a tab and the server, so nothing counts that one side only works out or keeps for itself (the lookup beside
/// the styles, a parsed formula, the folder it was read from). Anything else that differs, even if nobody would see it, counts
/// as not the same.
pub fn same_content(a: &Workbook, b: &Workbook) -> bool {
    a.sheets.len() == b.sheets.len()
        && a.sheets.iter().zip(&b.sheets).all(|(a, b)| Arc::ptr_eq(a, b) || same_sheet_content(a, b))
        && same_json(rest_as_sent(a), rest_as_sent(b))
}

/// What can't be written as JSON can't be compared, and is not the same.
fn same_json(a: serde_json::Result<Json>, b: serde_json::Result<Json>) -> bool {
    matches!((a, b), (Ok(a), Ok(b)) if a == b)
}

/// The workbook without its sheets, as it travels.
fn rest_as_sent(w: &Workbook) -> serde_json::Result<Json> {
    let mut w = w.clone();
    w.sheets = Vec::new();
    w.active_sheet = Default::default();
    let mut json = serde_json::to_value(&w)?;
    // A workbook that came from the server holds its macros as they came; the others in it are this tab's own.
    if !w.macros_read.is_empty() {
        json["macros"] = Json::from(w.macros_read);
    }
    Ok(json)
}

fn same_sheet_content(a: &Sheet, b: &Sheet) -> bool {
    let rest = |sh: &Sheet| {
        let mut sh = sh.clone();
        sh.cells = Default::default();
        (sh.view_active, sh.view_top_left) = (CellRef::new(0, 0), CellRef::new(0, 0));
        serde_json::to_value(&sh)
    };
    a.cells.diff(&b.cells).into_iter().all(|at| same_cell_as_sent(a.cells.get(at), b.cells.get(at))) && same_json(rest(a), rest(b))
}

/// [`same_cell`] by the text of a formula, not by how it was parsed.
fn same_cell_as_sent(a: Option<&Cell>, b: Option<&Cell>) -> bool {
    if let (Some(a), Some(b)) = (a, b)
        && let (Some(f), Some(g)) = (&a.formula, &b.formula)
    {
        return a.style == b.style && a.py == b.py && (&f.text, &f.array, f.dynamic) == (&g.text, &g.array, g.dynamic);
    }
    same_cell(a, b)
}

/// Whether `file`, the server's copy, is what this tab had as `ours`. Either of them may have been written to a file and read
/// again since, which settles small things (the numbers of styles, a row's height), so each is also compared as it reads back.
/// `file_back` keeps that of `file` for the next question about it.
pub fn same_file(ours: &Workbook, file: &Workbook, file_back: &OnceCell<Option<Workbook>>) -> bool {
    if same_content(ours, file) {
        return true;
    }
    // Reading back takes a while for a big file, and can't help where a cell was filled, emptied or given another value.
    let holds = |c: Option<&Cell>| c.filter(|c| c.has_content()).map(|c| c.formula.is_none().then(|| c.value.clone()));
    let typed = |a: &Sheet, b: &Sheet| a.cells.diff(&b.cells).into_iter().all(|at| holds(a.cells.get(at)) == holds(b.cells.get(at)));
    if ours.sheets.len() != file.sheets.len() || !ours.sheets.iter().zip(&file.sheets).all(|(a, b)| typed(a, b)) {
        return false;
    }
    let theirs = || file_back.get_or_init(|| read_back(file)).as_ref();
    if theirs().is_some_and(|file| same_content(ours, file)) {
        return true;
    }
    read_back(ours).is_some_and(|ours| same_content(&ours, file) || theirs().is_some_and(|file| same_content(&ours, file)))
}

/// `wb` as it is after it was written to a file and read again. None: that doesn't work.
fn read_back(wb: &Workbook) -> Option<Workbook> {
    let mut file = wb.clone();
    // An .xlsx holds no VBA, and a workbook from the server doesn't have its macros in place yet: both stay as they are.
    file.vba_project = None;
    into_host(&mut file);
    let bytes = gridcraft_engine::io::save_bytes(&file, "a.xlsx").ok()?;
    let (mut back, _) = gridcraft_engine::io::open_bytes("a.xlsx", &bytes).ok()?;
    from_host(&mut back);
    fit_grids(&mut back);
    back.vba_project = wb.vba_project.clone();
    (back.macros, back.macros_read) = (wb.macros.clone(), wb.macros_read.clone());
    Some(back)
}

/// Puts back what one change (`from` → `to`) did to cells, on top of later changes by others:
/// each cell it changed goes back to its `from` state, provided nobody has changed that cell
/// since (it still holds its `to` state). Only a change that touched nothing but cells (values,
/// formulas, formats) can be undone this way. Undo is (before, after); redo is (after, before).
pub fn undo_cells(from: &Workbook, to: &Workbook, current: &Workbook) -> Result<Workbook, &'static str> {
    if from.sheets.len() != to.sheets.len() || from.sheets.iter().zip(&to.sheets).any(|(a, b)| a.name != b.name) {
        return Err(UNDO_LAYOUT);
    }
    // Nothing outside the sheets may differ, except styles the change added (they're kept).
    let outside = |w: &Workbook| {
        let mut c = w.clone();
        c.sheets = Vec::new();
        c.styles = from.styles.clone();
        c.active_sheet = Default::default();
        c
    };
    if outside(from) != outside(to) {
        return Err(UNDO_LAYOUT);
    }
    let mut out = current.clone();
    for (a, b) in from.sheets.iter().zip(&to.sheets) {
        if Arc::ptr_eq(a, b) {
            continue;
        }
        // Only cells: the sheet with `from`'s cells (and results that follow them) must equal `from`.
        let mut only_cells = (**b).clone();
        only_cells.cells = a.cells.clone();
        only_cells.spill = a.spill.clone();
        only_cells.spill_ranges = a.spill_ranges.clone();
        if only_cells != **a {
            return Err(UNDO_LAYOUT);
        }
        let Some(j) = current.sheet_index(&b.name) else { return Err(UNDO_LAYOUT) };
        let touched = a.cells.diff(&b.cells);
        let now = &current.sheets[j];
        if touched.iter().any(|c| !same_cell(now.cells.get(*c), b.cells.get(*c))) {
            return Err(UNDO_CHANGED);
        }
        let sh = Arc::make_mut(&mut out.sheets[j]);
        for c in touched {
            match a.cells.get(c) {
                Some(cell) => sh.cells.set(c, cell.clone()),
                None => {
                    sh.cells.remove(c);
                }
            }
        }
    }
    Ok(out)
}

/// Puts `wb` in place (keeping this side's sheet and selection) and recalculates everything.
pub fn set_workbook_recalc(s: &mut Session, wb: Workbook) {
    set_workbook(s, wb);
    if let Some(d) = s.active_mut() {
        let (wb, calc) = (&mut d.wb, &mut d.calc);
        calc.recalc_all(Arc::make_mut(wb));
    }
}

// ---------------------------------------------------------------- whole workbooks and patches

/// What JSON doesn't carry (unmodelled parts of the .xlsx, macros) comes from `from`.
fn keep_unserialized(wb: &mut Workbook, from: &Workbook) {
    for i in 0..wb.sheets.len() {
        keep_sheet_unserialized(wb, i, from);
    }
    keep_workbook_unserialized(wb, from);
}

fn keep_workbook_unserialized(wb: &mut Workbook, from: &Workbook) {
    wb.preserved = from.preserved.clone();
    wb.source_dir = from.source_dir.clone();
    wb.source_path = from.source_path.clone();
    wb.region = from.region;
    wb.macros = from.macros.clone();
    wb.macros_unread = from.macros_unread.clone();
    wb.vba_project = from.vba_project.clone();
}

/// A sheet that came as JSON gets back what JSON doesn't carry (its unmodelled file content and
/// the file's sheet id) from the sheet of the same name in `from`: without them, saving dropped
/// whatever GridCraft keeps unread for that sheet.
fn keep_sheet_unserialized(wb: &mut Workbook, i: usize, from: &Workbook) {
    let Some(name) = wb.sheets.get(i).map(|sh| sh.name.clone()) else { return };
    let Some(old) = from.sheets.iter().find(|o| o.name == name) else { return };
    if old.preserved.is_none() && old.file_id == 0 {
        return;
    }
    let (preserved, file_id) = (old.preserved.clone(), old.file_id);
    if let Some(sh) = wb.sheet_mut(i) {
        if sh.preserved.is_none() {
            sh.preserved = preserved;
        }
        if sh.file_id == 0 {
            sh.file_id = file_id;
        }
    }
}

/// Grows every sized grid to hold everything its sheet has (`Sheet::fit_grid_to_content`), and
/// brings a broken size into range. Run on every workbook or sheet that arrives from somewhere
/// else (another tab's change, the server's copy), so a size can never hide data.
pub fn fit_grids(wb: &mut Workbook) {
    for sh in wb.sheets.iter_mut() {
        if sh.grid_rows.is_none() && sh.grid_cols.is_none() {
            continue;
        }
        let broken = sh.grid_rows.is_some_and(|n| n == 0 || n > gridcraft_engine::core::MAX_ROWS)
            || sh.grid_cols.is_some_and(|n| n == 0 || n > gridcraft_engine::core::MAX_COLS);
        let hidden = sh.content_end().is_some_and(|e| e.row >= sh.row_count() || e.col >= sh.col_count());
        if broken || hidden {
            Arc::make_mut(sh).fit_grid_to_content();
        }
    }
}

pub fn workbook_json(wb: &Workbook) -> Whole {
    whole(wb)
}

pub fn workbook_from_json(v: &Whole, current: Option<&Workbook>) -> Result<Workbook, String> {
    let mut wb: Workbook = serde_json::from_str(v.get()).map_err(|e| format!("bad workbook: {e}"))?;
    if let Some(c) = current {
        keep_unserialized(&mut wb, c);
    }
    fit_grids(&mut wb);
    Ok(wb)
}

/// A whole workbook from the server with what its formulas spill: complete, nothing to
/// recalculate (protocol 5; before, every tab recalculated the whole file on joining).
pub fn workbook_from_parts(v: &Whole, spills: &[SheetSpill], current: Option<&Workbook>) -> Result<Workbook, String> {
    let mut wb = workbook_from_json(v, current)?;
    put_spills(&mut wb, spills);
    fit_grids(&mut wb);
    Ok(wb)
}

/// [`workbook_from_json`], recalculated: what a tab shows when the server sends it the whole
/// file. JSON doesn't carry the values array formulas spill (`{A2:C2;SORTN(…)}` would show only
/// its first cell until an edit reached it), so they are worked out again here, as opening a
/// file does. Formula results never count in fingerprints, so this can't upset the check.
pub fn workbook_from_json_recalc(v: &Whole, current: Option<&Workbook>) -> Result<Workbook, String> {
    let mut wb = workbook_from_json(v, current)?;
    gridcraft_engine::calc::Calc::new().recalc_all(&mut wb);
    Ok(wb)
}

/// The finished state of what a change altered: sheets it changed in full, the others as
/// `{"keep": i}` (sheet `i` of the workbook it was made on), and the workbook's other parts.
pub fn make_patch(before: &Workbook, after: &Workbook) -> Patch {
    let mut rest = after.clone();
    rest.sheets = Vec::new();
    let mut spills = Vec::new();
    let sheets = after
        .sheets
        .iter()
        .enumerate()
        .map(|(i, sh)| match before.sheets.iter().position(|b| Arc::ptr_eq(b, sh)) {
            Some(k) => PatchSheet::Keep(k),
            None => {
                spills.extend(spill_of(i, sh));
                PatchSheet::Sheet(whole(&**sh))
            }
        })
        .collect();
    Patch { rest: whole(&rest), sheets, spills, by: String::new() }
}

/// A tab's change by command `id` as its finished state.
pub fn state_change(id: &str, before: &Workbook, after: &Workbook) -> Change {
    Change::State { patch: Patch { by: id.to_string(), ..make_patch(before, after) } }
}

pub fn apply_patch(current: &Workbook, patch: &Patch) -> Result<Workbook, String> {
    let mut wb: Workbook = serde_json::from_str(patch.rest.get()).map_err(|e| format!("bad change: {e}"))?;
    let mut sheets = Vec::new();
    for e in &patch.sheets {
        match e {
            PatchSheet::Keep(i) => sheets.push(current.sheets.get(*i).cloned().ok_or("the change refers to a sheet that isn't there")?),
            PatchSheet::Sheet(raw) => {
                let sh: Sheet = serde_json::from_str(raw.get()).map_err(|e| format!("bad sheet: {e}"))?;
                sheets.push(Arc::new(sh));
            }
        }
    }
    if sheets.is_empty() {
        return Err("a workbook needs a sheet".into());
    }
    wb.sheets = sheets;
    let kept = |i: usize| matches!(patch.sheets.get(i), Some(PatchSheet::Keep(_)));
    for i in (0..wb.sheets.len()).filter(|i| !kept(*i)) {
        keep_sheet_unserialized(&mut wb, i, current);
    }
    keep_workbook_unserialized(&mut wb, current);
    put_spills(&mut wb, &patch.spills);
    fit_grids(&mut wb);
    Ok(wb)
}

// ---------------------------------------------------------------- big messages on the wire

/// Messages at least this long travel compressed, as a binary WebSocket frame (protocol 7);
/// shorter ones stay text frames. A whole workbook is mostly repeated JSON keys, so it shrinks a
/// lot (140 MB to a few MB for two million cells), which matters most away from home.
pub const PACK_FROM: usize = 64 * 1024;

/// `text` compressed for a binary frame, when it is long enough to be worth it.
pub fn pack(text: &str) -> Option<Vec<u8>> {
    use std::io::Write as _;
    if text.len() < PACK_FROM {
        return None;
    }
    let mut e = flate2::write::DeflateEncoder::new(Vec::with_capacity(text.len() / 8), flate2::Compression::fast());
    e.write_all(text.as_bytes()).ok()?;
    e.finish().ok()
}

/// The biggest frame the server takes from a tab (compressed or not); bigger ones end the
/// connection. A tab's biggest message is a change sent as its finished state: the sheets it
/// changed, in full. Two million cells are 140 MB of JSON and 15.5 MB packed, so 16 MB carries a
/// change to a sheet of about two million cells, more than a browser tab edits comfortably.
/// (The server's own messages to tabs, such as a whole workbook, aren't limited by this.)
pub const MAX_FRAME: usize = 16 * 1024 * 1024;

/// The longest message a packed frame may unpack to. Deflate can grow up to about a thousand
/// times, so a 16 MB frame could otherwise become 16 GB on the server. 256 MB is about 3.5
/// million cells of JSON, above what a full 16 MB frame of ordinary cells unpacks to (about
/// 145 MB); only very repetitive sheets pack smaller, and the tab checks both limits first.
pub const MAX_UNPACKED: usize = 256 * 1024 * 1024;
// A full frame of ordinary cells must unpack within the limit.
const _: () = assert!(MAX_UNPACKED > MAX_FRAME * 9);

/// The text of a binary frame made by [`pack`]; refused when it unpacks to more than
/// [`MAX_UNPACKED`] bytes.
pub fn unpack(bytes: &[u8]) -> Result<String, String> {
    unpack_at_most(bytes, MAX_UNPACKED)
}

fn unpack_at_most(bytes: &[u8], limit: usize) -> Result<String, String> {
    use std::io::Read as _;
    let mut out = String::new();
    flate2::read::DeflateDecoder::new(bytes).take(limit as u64 + 1).read_to_string(&mut out).map_err(|e| format!("unreadable message: {e}"))?;
    if out.len() > limit {
        return Err(format!("message too big: it unpacks to more than {} MB", limit / (1024 * 1024)));
    }
    Ok(out)
}

/// Whether a message of this text fits what the server takes (see [`MAX_FRAME`]): the tab
/// checks before sending, so a change too big to send is dropped and said, not sent over and
/// over (the server would end the connection each time, and the tab would send it again).
pub fn fits(text: &str, packed: Option<&[u8]>) -> bool {
    text.len() <= MAX_UNPACKED && packed.map_or(text.len(), <[u8]>::len) <= MAX_FRAME
}

// ---------------------------------------------------------------- fingerprints

struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn bytes(&mut self, b: &[u8]) {
        for x in b {
            self.0 ^= u64::from(*x);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn json<T: Serialize + ?Sized>(&mut self, v: &T) {
        self.bytes(&serde_json::to_vec(v).unwrap_or_default());
    }
}

impl Fnv {
    fn u32(&mut self, x: u32) {
        self.bytes(&x.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        self.bytes(&(s.len() as u64).to_le_bytes());
        self.bytes(s.as_bytes());
    }
}

/// One cell, hashed field by field (no JSON per cell: a big sheet has millions). A formula's
/// result can differ from tab to tab (NOW, RAND): only its text counts.
fn hash_cell(h: &mut Fnv, at: CellRef, cell: Option<&Cell>) {
    use gridcraft_engine::core::Value;
    h.u32(at.row);
    h.u32(at.col);
    let Some(cell) = cell else {
        h.bytes(b"-");
        return;
    };
    h.u32(cell.style.0);
    if let Some(f) = &cell.formula {
        h.bytes(b"=");
        h.str(&f.text);
        if let Some(r) = &f.array {
            h.json(r);
        }
        return;
    }
    if let Some(py) = &cell.py {
        h.bytes(b"p");
        h.json(&**py);
        return;
    }
    match &cell.value {
        Value::Empty => h.bytes(b"e"),
        Value::Number(n) => {
            h.bytes(b"n");
            h.bytes(&n.to_bits().to_le_bytes());
        }
        Value::Text(t) => {
            h.bytes(b"t");
            h.str(t);
        }
        Value::Bool(b) => h.bytes(if *b { b"T" } else { b"F" }),
        Value::Error(e) => {
            h.bytes(b"!");
            h.json(e);
        }
        Value::Array(_) => h.json(&cell.value),
    }
}

/// A sheet's name, merges and row and column sizes.
fn hash_sheet_shape(h: &mut Fnv, i: usize, sh: &Sheet) {
    h.bytes(&(i as u64).to_le_bytes());
    h.str(&sh.name);
    h.json(&sh.merges);
    h.json(&sh.cols);
    h.json(&sh.rows);
    h.json(&(sh.grid_rows, sh.grid_cols));
}

fn hash_sheet(h: &mut Fnv, i: usize, sh: &Sheet) {
    hash_sheet_shape(h, i, sh);
    for (at, cell) in sh.cells.iter() {
        hash_cell(h, at, Some(cell));
    }
}

/// A sheet a change altered, given the sheet it was before: only the cells that differ, which
/// `CellStore::diff` finds by visiting just the 64-row bands the change copied.
fn hash_sheet_change(h: &mut Fnv, i: usize, before: &Sheet, after: &Sheet) {
    h.bytes(&(i as u64).to_le_bytes());
    h.str(&after.name);
    // Only what changed: hashing a big sheet's row sizes on every edit would cost as much as
    // the cells did.
    if after.merges != before.merges {
        h.json(&after.merges);
    }
    if after.cols != before.cols {
        h.json(&after.cols);
    }
    if after.rows != before.rows {
        h.json(&after.rows);
    }
    // Always: a change that only resizes the grid (Add rows) must still be checked.
    h.json(&(after.grid_rows, after.grid_cols));
    for at in after.cells.diff(&before.cells) {
        let (b, a) = (before.cells.get(at), after.cells.get(at));
        // A formula whose result alone moved (NOW(), RAND(), or recalculated after the edit)
        // isn't part of the change: results differ from tab to tab with the clock.
        if let (Some(b), Some(a)) = (b, a)
            && b.style == a.style
            && let (Some(fb), Some(fa)) = (&b.formula, &a.formula)
            && fb.text == fa.text
            && fb.array == fa.array
        {
            continue;
        }
        hash_cell(h, at, a);
    }
}

/// Fingerprint of what a change altered: in each sheet it changed, the cells that differ (a
/// sheet it added, in full), the sheet names, the defined names and the size of the style table.
/// The tab and the server each work it out from their own copy; equal means the change did the
/// same thing on both.
pub fn change_fingerprint(before: &Workbook, after: &Workbook) -> String {
    let mut h = Fnv::new();
    for (i, sh) in after.sheets.iter().enumerate() {
        h.str(&sh.name);
        if before.sheets.iter().any(|b| Arc::ptr_eq(b, sh)) {
            continue;
        }
        match before.sheets.iter().find(|b| b.uid.get() == sh.uid.get()) {
            Some(b) => hash_sheet_change(&mut h, i, b, sh),
            None => hash_sheet(&mut h, i, sh),
        }
    }
    h.json(&after.names);
    h.bytes(&(after.styles.len() as u64).to_le_bytes());
    format!("{:016x}", h.0)
}

/// Fingerprint of the whole workbook.
pub fn fingerprint(wb: &Workbook) -> String {
    let mut h = Fnv::new();
    for (i, sh) in wb.sheets.iter().enumerate() {
        hash_sheet(&mut h, i, sh);
    }
    h.json(&wb.names);
    h.bytes(&(wb.styles.len() as u64).to_le_bytes());
    // How a text file writes a new date (card 668): a tab with another region must take the server's copy.
    if wb.csv_date.is_some() || wb.csv_cut {
        h.bytes(b"text file");
        h.json(&(&wb.csv_date, wb.csv_cut));
    }
    // What IMPORTRANGE shows is data the server delivered, the same for every tab (unlike other
    // formula results): a tab holding another snapshot must notice.
    if !wb.imports.is_empty() {
        h.bytes(b"imports");
        h.json(&wb.imports);
    }
    format!("{:016x}", h.0)
}

/// The styles in the order of their numbers, without the link of a font to the theme's: a file made
/// elsewhere can get it the first time it is saved here, and it looks the same.
fn unlinked_styles(wb: &Workbook) -> Vec<gridcraft_engine::model::Style> {
    let mut styles: Vec<_> = wb.styles.iter().map(|(_, s)| s.clone()).collect();
    styles.iter_mut().for_each(|s| s.font.minor = false);
    styles
}

/// Fingerprint of what whole sheets sent by a tab take for granted about the sheets it left alone:
/// the sheet names in order, and every style by its number. Reading a saved file again can change
/// the numbers (two styles the file can't tell apart become one).
pub fn look(wb: &Workbook) -> String {
    let mut h = Fnv::new();
    h.json(&wb.sheets.iter().map(|sh| sh.name.as_str()).collect::<Vec<_>>());
    h.json(&unlinked_styles(wb));
    format!("{:016x}", h.0)
}

/// What the server answers an Undo / Redo that has nothing to act on. A tab shows nothing for
/// these (as in Google Sheets), unless the connection was lost meanwhile (`queue::Queue::undone`).
pub const NOTHING_TO_UNDO: &str = "Nothing to undo.";
pub const NOTHING_TO_REDO: &str = "Nothing to redo.";

/// Why the server refused whole sheets made on an out-of-date copy (card 401): someone else
/// changed the file since, or something did (your own undo or other tab, a replaced file).
pub const LATE_OTHERS: &str =
    "Someone else changed this spreadsheet just as you did this, so it was undone here to keep their work. Please do it again.";
pub const LATE: &str = "This spreadsheet changed just as you did this, so it was undone here to keep those changes. Please do it again.";

/// Card 529: why the server refused a change to cells that may be other ones now: someone else put
/// rows, columns or cells in, took them out or sorted them, or something did (your own undo).
pub const MOVED_OTHERS: &str = "Someone else moved rows, columns or cells just as you did this. It could have landed in the wrong place, so it was not put in. Please look where it belongs now and do it again.";
pub const MOVED: &str = "Rows, columns or cells may have moved since you did this. It could have landed in the wrong place, so it was not put in. Please look where it belongs now and do it again.";

/// Why the server refused a change made before the tab heard that an earlier one was refused, when
/// that earlier refusal had words of its own ("those cells aren't empty").
pub const AFTER_REFUSED: &str = "Something you did just before this wasn't saved, so this was undone too. Please do it again.";
/// The same for an undo or redo.
pub const UNDO_AFTER_REFUSED: &str =
    "Something you did just before this was already undone here, so nothing more was undone. Undo again to go back another step.";

/// Why a change on a sheet that was deleted meanwhile is refused.
pub const NO_SHEET: &str = "The sheet you did this on was deleted, so it was undone here.";

/// Why a delete of notes or comments is refused that doesn't say what the person saw there (card 580).
pub const NOT_SEEN: &str = "This page is out of date, so nothing was deleted. Reload it and try again.";

/// Whether this change is a person typing into one cell.
pub fn is_typing(change: &Change) -> bool {
    matches!(change, Change::Cmd { id, .. } if id == "cell.set")
}

/// Card 401: whether a change may still go in although the tab made it before it heard that an
/// earlier one of its changes was refused. What it saw then was never in the file: rows it had
/// "emptied" by cut and paste still hold what was cut. So only typing into a cell that is empty in
/// `wb`, the server's copy; anything else, or a cell that can't be told, may take something away.
/// `moved`: one of the refused changes `could_move` cells, so the typing may mean another place.
/// The server and the tab both decide with this.
pub fn only_adds(wb: &Workbook, change: &Change, moved: bool) -> bool {
    if moved {
        return false;
    }
    let Change::Cmd { sheet, params, .. } = change else { return false };
    let plain = is_typing(change) && params.get("sheet").is_none() && params.get("array").is_none_or(|a| a == &Json::Bool(false));
    let at = params.get("cell").and_then(Json::as_str).and_then(gridcraft_engine::core::CellRef::parse);
    let (true, Some(at), Some(sh)) = (plain, at, wb.sheet(*sheet)) else { return false };
    sh.cell(at).is_none_or(|c| !c.has_content())
}

/// Commands after which every cell is still at the same address, on the same sheet number.
const STAY_PUT: &[&str] = &[
    "cell.set",
    "cell.toggleCheckbox",
    "range.setValues",
    "range.fill",
    "edit.paste",
    "edit.pasteSpecial",
    "edit.formatPainter",
    "edit.clearAll",
    "edit.clearFormats",
    "edit.clearContents",
    "edit.clearComments",
    "edit.clearHyperlinks",
    "edit.fillDown",
    "edit.fillRight",
    "edit.fillUp",
    "edit.fillLeft",
    "edit.autoFill",
    "edit.fillSeries",
    "edit.flashFill",
    "edit.replace",
    "home.bold",
    "home.italic",
    "home.underline",
    "home.strikethrough",
    "home.fontName",
    "home.fontSize",
    "home.fontColor",
    "home.fillColor",
    "home.borders",
    "home.formatCells",
    "home.numberFormat",
    "home.wrapText",
    "home.rowHeight",
    "home.columnWidth",
    "home.autofitRowHeight",
    "home.autofitColumnWidth",
    "insert.picture",
    "insert.link",
    "review.newComment",
    "review.replyComment",
    "formulas.calculateNow",
    "formulas.calculateSheet",
    // Card 529: looks, notes, filters and views. Not merging: a cell can end up hidden under it.
    "home.alignLeft",
    "home.alignCenter",
    "home.alignRight",
    "home.justify",
    "home.alignTop",
    "home.alignMiddle",
    "home.alignBottom",
    "home.increaseIndent",
    "home.decreaseIndent",
    "home.orientation",
    "home.shrinkToFit",
    "home.increaseFontSize",
    "home.decreaseFontSize",
    "home.doubleUnderline",
    "home.subscript",
    "home.superscript",
    "home.accounting",
    "home.percent",
    "home.comma",
    "home.increaseDecimal",
    "home.decreaseDecimal",
    "home.cellStyle",
    "home.conditionalFormat",
    "home.clearRules",
    "home.manageRules",
    "home.lockCell",
    "home.defaultWidth",
    "home.hideRows",
    "home.unhideRows",
    "home.hideColumns",
    "home.unhideColumns",
    "data.filter",
    "data.filterBy",
    "data.clearFilter",
    "data.reapply",
    "data.createFilterView",
    "data.updateFilterView",
    "data.deleteFilterView",
    "data.validation",
    "insert.checkbox",
    "review.newNote",
    "review.deleteComment",
    "review.resolveComment",
    "sheet.tabColor",
    "view.freezePanes",
    "view.freezeTopRow",
    "view.freezeFirstColumn",
    "view.unfreezePanes",
    "view.gridlines",
];

/// Card 401: whether a cell may have another address, or its sheet another number, after `change`
/// (sheets, rows, columns or cells added, deleted, moved or sorted). A command not known to leave
/// everything in its place counts, and so does a finished state that doesn't say what made it.
pub fn could_move(change: &Change) -> bool {
    !STAY_PUT.contains(&command(change))
}

/// The command that made `change`.
pub fn command(change: &Change) -> &str {
    match change {
        Change::Cmd { id, .. } => id,
        Change::State { patch } => &patch.by,
    }
}

/// Card 529: what a change does to the cells that somebody who hasn't heard of it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    Nothing,
    /// Other rows are hidden now. Clearing and filling leave out what a filter hides, so they would
    /// reach other cells; what is typed into one cell would not.
    Hidden,
    /// They may have another address.
    Cells,
}

/// Commands that hide rows or show them again.
const HIDES: &[&str] = &[
    "data.filter",
    "data.filterBy",
    "data.clearFilter",
    "data.reapply",
    "data.createFilterView",
    "data.updateFilterView",
    "data.deleteFilterView",
    "home.hideRows",
    "home.unhideRows",
];

/// What `change`, which made `after` of `before`, does to them. A paste doesn't say whether the cells
/// were cut: then the place they came from is empty now.
pub fn moves(change: &Change, before: &Workbook, after: &Workbook) -> Moves {
    let pasted = matches!(command(change), "edit.paste" | "edit.pasteSpecial");
    if could_move(change) || (pasted && emptied(before, after)) {
        Moves::Cells
    } else if HIDES.contains(&command(change)) {
        Moves::Hidden
    } else {
        Moves::Nothing
    }
}

/// Whether a cell that held something is empty now, on any sheet.
fn emptied(before: &Workbook, after: &Workbook) -> bool {
    let filled = |c: Option<&Cell>| c.is_some_and(Cell::has_content);
    after.sheets.iter().any(|now| {
        let was = before.sheets.iter().find(|s| s.name == now.name).filter(|s| !Arc::ptr_eq(s, now));
        was.is_some_and(|was| now.cells.diff(&was.cells).into_iter().any(|c| filled(was.cells.get(c)) && !filled(now.cells.get(c))))
    })
}

/// Card 401: whether a cell still being typed in when a refusal arrives may stay open. `shown` is
/// the cell as the tab showed it, `now` as it is in the file. Not when cells may have `moved`, nor
/// when it holds something there that the person never saw: Enter would type over that. A formula
/// whose result changed is still the same cell.
pub fn draft_stays(shown: Option<&gridcraft_engine::model::Cell>, now: Option<&gridcraft_engine::model::Cell>, moved: bool) -> bool {
    !moved && (now.is_none_or(|c| !c.has_content()) || same_cell(shown, now))
}

/// The one box a tab shows for a refused change and everything it had to undo with it. `id`: the
/// refused change's command, None when it went with an earlier refusal, which said so already.
/// `followed`: something done after it was undone too; `kept`: something done after it was not.
pub fn refusal_box(id: Option<&str>, why: &str, followed: bool, kept: bool) -> Option<String> {
    let id = id?;
    match (followed, kept) {
        (true, false) => Some(format!("{why} What you did right after it was not done either.")),
        (true, true) => Some(format!("{why} Some of what you did right after it was not done either.")),
        (false, _) => say_refusal(id, why).then(|| why.to_string()),
    }
}

/// Whether the tab says that the server refused its change `id`. Calculate now (F9) also travels
/// as whole sheets, but the person changed nothing: a late one is dropped without a word.
pub fn say_refusal(id: &str, why: &str) -> bool {
    !(is_recalculation(id) && (why == LATE || why == LATE_OTHERS))
}

/// Calculate now or Calculate sheet: nothing the person did is lost when it is not done.
pub fn is_recalculation(id: &str) -> bool {
    matches!(id, "formulas.calculateNow" | "formulas.calculateSheet")
}

/// A new spreadsheet's first trip to the server. `log` holds what the tab did before the file
/// existed there. Returns the workbook to upload (`doc` as it was before those steps) and the steps
/// to send afterwards as ordinary changes, so the server's undo history holds them: uploading the
/// edited workbook instead left the first edit with nothing to undo it (2026-11-29). An undo or
/// redo among the steps makes them one step (whole state). None: nothing was done to `doc`.
pub fn new_file_plan(log: &[gridcraft_engine::SyncStep], doc: u64) -> Option<(Arc<Workbook>, Vec<gridcraft_engine::SyncStep>)> {
    let mut steps: Vec<gridcraft_engine::SyncStep> = log.iter().filter(|s| s.doc == doc).cloned().collect();
    let (first, last) = (steps.first()?.clone(), steps.last()?.clone());
    if steps.iter().any(|s| s.id == "edit.undo" || s.id == "edit.redo") {
        steps = if Arc::ptr_eq(&first.before, &last.after) {
            Vec::new()
        } else {
            vec![gridcraft_engine::SyncStep { id: NEW_FILE_STATE.into(), params: Json::Null, after: last.after, ..first.clone() }]
        };
    }
    Some((first.before, steps))
}

/// The id of the one step `new_file_plan` makes of steps it can't send singly ("file." is never replayable,
/// so it travels as the finished state).
pub const NEW_FILE_STATE: &str = "file.newFileState";

// ---------------------------------------------------------------- IMPORTRANGE

fn calls_importrange(cell: Option<&Cell>) -> bool {
    const NAME: &[u8] = b"IMPORTRANGE";
    cell.and_then(|c| c.formula.as_ref()).is_some_and(|f| f.text.as_bytes().windows(NAME.len()).any(|w| w.eq_ignore_ascii_case(NAME)))
}

/// Most cells [`importrange_written`] names.
const WRITTEN_MAX: usize = 1_000;

/// The cells (`Sheet1!B2`, as `imports.list` names them) where a change wrote a formula that
/// calls IMPORTRANGE: a new or changed formula, not one whose result alone moved. The server
/// fetches an import only for the person whose change wrote its formula.
pub fn importrange_written(before: &Workbook, after: &Workbook) -> Vec<String> {
    let mut out = Vec::new();
    for sh in &after.sheets {
        if before.sheets.iter().any(|b| Arc::ptr_eq(b, sh)) {
            continue;
        }
        let mut note = |at: CellRef, cell: Option<&Cell>| {
            if out.len() < WRITTEN_MAX && calls_importrange(cell) {
                out.push(format!("{}!{}", sh.name, at.a1()));
            }
        };
        match before.sheets.iter().find(|b| b.uid.get() == sh.uid.get()) {
            Some(b) => {
                for at in sh.cells.diff(&b.cells) {
                    let (old, new) = (b.cells.get(at), sh.cells.get(at));
                    let text = |c: Option<&Cell>| c.and_then(|c| c.formula.as_ref()).map(|f| f.text.clone());
                    if old.is_none() || text(old) != text(new) {
                        note(at, new);
                    }
                }
            }
            None => {
                for (at, cell) in sh.cells.iter() {
                    note(at, Some(cell));
                }
            }
        }
    }
    out
}

/// An import the workbook's formulas ask for.
#[derive(Clone, Debug, PartialEq)]
pub struct WantedImport {
    pub source: String,
    pub range: String,
    /// The first cells asking for it (`Sheet1!B2`).
    pub cells: Vec<String>,
    /// Whether the workbook holds a snapshot for it (not waiting, not an error).
    pub ready: bool,
}

/// The imports the open workbook's formulas ask for. Imports no formula asks for any more are
/// forgotten on the way (the second answer says whether any were), so deleted formulas don't
/// use up the workbook's 50.
pub fn wanted_imports(s: &mut Session) -> (Vec<WantedImport>, bool) {
    let Ok(list) = s.execute("imports.list", serde_json::json!({})) else { return (Vec::new(), false) };
    let text = |v: &Json, k: &str| v[k].as_str().unwrap_or_default().to_string();
    let wanted = list["imports"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| WantedImport {
                    source: text(i, "source"),
                    range: text(i, "range"),
                    cells: i["cells"].as_array().map(|c| c.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
                    ready: i["state"] == "ready",
                })
                .collect()
        })
        .unwrap_or_default();
    let mut forgot = false;
    for u in list["unused"].as_array().into_iter().flatten() {
        let p = serde_json::json!({"source": u["source"], "range": u["range"], "clear": true});
        forgot |= s.execute("imports.set", p).is_ok_and(|r| r["changed"] == true);
    }
    (wanted, forgot)
}

/// Gives the open workbook what the server read for IMPORTRANGE(source, range): `Ok` the rows of
/// values (as `imports.set` takes them), `Err` the error's name (`notFound`, `badRange`, …).
/// Says whether the workbook changed.
pub fn set_import(s: &mut Session, source: &str, range: &str, got: &Result<Json, String>) -> Result<bool, String> {
    let mut p = serde_json::json!({"source": source, "range": range});
    match got {
        Ok(values) => p["values"] = values.clone(),
        Err(name) => p["error"] = Json::String(name.clone()),
    }
    s.execute("imports.set", p).map(|r| r["changed"] == true).map_err(|e| e.to_string())
}

/// Imports are the server's, not an edit: after a change put the open workbook in place of
/// another (undo, redo, a tab's finished state made before a snapshot arrived), this gives it
/// the imports `now` holds again and recalculates. Says whether it had to.
pub fn keep_imports(s: &mut Session, now: &Workbook) -> bool {
    let Some(d) = s.active() else { return false };
    if (d.wb.imports.is_empty() && now.imports.is_empty()) || d.wb.imports == now.imports {
        return false;
    }
    let mut wb = (*d.wb).clone();
    wb.imports = now.imports.clone();
    set_workbook_recalc(s, wb);
    true
}

#[cfg(test)]
mod bare_cells_tests;
#[cfg(test)]
mod cell_loss_tests;
#[cfg(test)]
mod row_reuse_shapes_tests;
#[cfg(test)]
mod row_reuse_tests;
#[cfg(test)]
mod slowsheet_roundtrip_tests;
#[cfg(test)]
mod store_lock_tests;
#[cfg(test)]
mod tests;

pub mod boardcolumns;
pub mod boardfields;
pub mod clash;
pub mod queue;
pub mod region;
pub mod slowsheet;
mod still;
pub mod taken;
pub mod textmerge;

#[cfg(feature = "thumbs")]
pub mod thumb;

/// Copies sheet `index` of `src` to the end of `dst` (another workbook): cell, row and column
/// formats are added to `dst`'s own style list, the copy gets a free name ("Name (2)" when taken),
/// a new id, and table names that don't clash. Formulas that point at other sheets keep their
/// text (they may show #REF! where those sheets don't exist), as in Sheets. Returns its name.
pub fn copy_sheet_into(src: &Workbook, index: usize, dst: &mut Workbook) -> Option<String> {
    use gridcraft_engine::model::StyleId;
    let plain = gridcraft_engine::io::without_text_file_forms(src);
    let src = plain.as_ref().unwrap_or(src);
    let mut sheet: Sheet = (**src.sheets.get(index)?).clone();
    let mut map: std::collections::HashMap<StyleId, StyleId> = std::collections::HashMap::new();
    let mut remap = |id: StyleId, dst: &mut Workbook| {
        *map.entry(id).or_insert_with(|| if id == StyleId::DEFAULT { StyleId::DEFAULT } else { dst.styles.intern(src.styles.get(id).clone()) })
    };
    let styled: Vec<(gridcraft_engine::core::CellRef, StyleId)> =
        sheet.cells.iter().filter(|(_, c)| c.style != StyleId::DEFAULT).map(|(r, c)| (r, c.style)).collect();
    for (r, id) in styled {
        let new = remap(id, dst);
        sheet.set_style(r, new);
    }
    for line in sheet.rows.values_mut().chain(sheet.cols.values_mut()) {
        if let Some(id) = line.style {
            line.style = Some(remap(id, dst));
        }
    }
    let taken = |n: &str, dst: &Workbook| dst.sheets.iter().any(|s| s.name.eq_ignore_ascii_case(n));
    let base: String = sheet.name.chars().take(26).collect();
    let mut name = sheet.name.clone();
    let mut k = 2;
    while taken(&name, dst) {
        name = format!("{base} ({k})");
        k += 1;
    }
    sheet.name = name.clone();
    sheet.uid = gridcraft_engine::model::SheetUid::fresh();
    let tables: Vec<String> = dst.sheets.iter().flat_map(|s| s.tables.iter().map(|t| t.name.to_lowercase())).collect();
    for t in &mut sheet.tables {
        let mut n = t.name.clone();
        let mut k = 2;
        while tables.contains(&n.to_lowercase()) {
            n = format!("{}_{k}", t.name);
            k += 1;
        }
        t.name = n;
    }
    dst.sheets.push(Arc::new(sheet));
    Some(name)
}

// ---------------------------------------------------------------- the sheet a file reopens on

/// The sheet to open a file on for someone who was last on the sheet with file id `file_id`
/// (0: none known) and name `name`: that sheet by its id, else by its name (a sheet added since
/// the file was opened has no id yet), else the first sheet shown. Hidden sheets are skipped.
pub fn pick_sheet(wb: &Workbook, file_id: u32, name: &str) -> usize {
    let shown = |sh: &Sheet| sh.visibility == gridcraft_engine::model::Visibility::Visible;
    let find = |f: &dyn Fn(&Sheet) -> bool| wb.sheets.iter().position(|sh| shown(sh) && f(sh));
    (if file_id != 0 { find(&|sh| sh.file_id == file_id) } else { None })
        .or_else(|| find(&|sh| sh.name == name))
        .or_else(|| find(&|_| true))
        .unwrap_or(0)
}

// ---------------------------------------------------------------- Clip in StarSheets' section

/// The key of Google Sheets' "Clip" text wrapping in StarSheets' section of a file: Excel has no
/// such setting, so the cells that have it are listed there (`[{"sheet", "ranges"}]`).
const CLIP_KEY: &str = "clip";

/// Before writing a file: lists the cells whose style clips their text in the section (and drops
/// the list when there are none).
pub fn clip_into_host(wb: &mut Workbook) {
    let mut entries = Vec::new();
    for sh in &wb.sheets {
        let cells: Vec<gridcraft_engine::core::CellRef> =
            sh.cells.iter().filter(|(_, c)| wb.styles.get(c.style).align.clip).map(|(at, _)| at).collect();
        if !cells.is_empty() {
            entries.push(serde_json::json!({ "sheet": sh.name, "ranges": runs(&cells) }));
        }
    }
    let mut host: serde_json::Map<String, Json> = wb.host_data.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    if entries.is_empty() {
        if host.remove(CLIP_KEY).is_none() {
            return;
        }
    } else {
        host.insert(CLIP_KEY.into(), Json::Array(entries));
        host.entry("v").or_insert(Json::from(1));
    }
    let only_version = host.keys().all(|k| k == "v");
    wb.host_data = if only_version { None } else { serde_json::to_string(&host).ok() };
}

/// After reading a file: gives the listed cells the clip style again, and takes the list out of
/// the section (while the file is open the cells' styles say it).
pub fn clip_from_host(wb: &mut Workbook) {
    let Some(mut host) = wb.host_data.as_deref().and_then(|t| serde_json::from_str::<serde_json::Map<String, Json>>(t).ok()) else { return };
    let Some(entries) = host.remove(CLIP_KEY) else { return };
    for e in entries.as_array().into_iter().flatten() {
        let (Some(name), Some(ranges)) = (e.get("sheet").and_then(Json::as_str), e.get("ranges").and_then(Json::as_str)) else { continue };
        let Some(i) = wb.sheets.iter().position(|s| s.name == name) else { continue };
        let mut sh = (*wb.sheets[i]).clone();
        for r in ranges.split(',').filter_map(|r| gridcraft_engine::core::RangeRef::parse(r.trim())) {
            // A list from an edited copy may point anywhere: only cells that exist, and not too many.
            for at in r.iter().take(1_000_000) {
                let Some(cell) = sh.cells.get(at).cloned() else { continue };
                let mut st = wb.styles.get(cell.style).clone();
                if st.align.clip {
                    continue;
                }
                st.align.clip = true;
                st.align.wrap = false;
                let style = wb.styles.intern(st);
                sh.cells.set(at, gridcraft_engine::model::Cell { style, ..cell });
            }
        }
        wb.sheets[i] = Arc::new(sh);
    }
    let only_version = host.keys().all(|k| k == "v");
    wb.host_data = if only_version { None } else { serde_json::to_string(&host).ok() };
}

// ---------------------------------------------------------------- imports in StarSheets' section

/// The key of the workbook's IMPORTRANGE snapshots in StarSheets' section of a file: what the
/// other files' ranges held when the server last read them, so a file opened again (the live
/// room closed in between) shows them without anyone's opening fetching anything.
const IMPORTS_KEY: &str = "imports";

/// Before writing a file: StarSheets' section (Clip, imports) from the open workbook.
pub fn into_host(wb: &mut Workbook) {
    clip_into_host(wb);
    let mut host: serde_json::Map<String, Json> = wb.host_data.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    let had = host.remove(IMPORTS_KEY).is_some();
    if wb.imports.is_empty() && !had {
        return;
    }
    if !wb.imports.is_empty()
        && let Ok(list) = serde_json::to_value(&wb.imports)
    {
        host.insert(IMPORTS_KEY.into(), list);
        host.entry("v").or_insert(Json::from(1));
    }
    let only_version = host.keys().all(|k| k == "v");
    wb.host_data = if only_version { None } else { serde_json::to_string(&host).ok() };
}

/// After reading a file: StarSheets' section (Clip, imports) back into the workbook. Says
/// whether imports came back (the formulas showing them then need recalculating:
/// [`from_host_recalc`]). Each import goes through the workbook's own checks (key, size, count),
/// since a section from an edited copy may hold anything.
pub fn from_host(wb: &mut Workbook) -> bool {
    // The server's own (card 401), read by it before this: never shown, sent or saved by a tab.
    let _ = taken::take(wb);
    clip_from_host(wb);
    let Some(mut host) = wb.host_data.as_deref().and_then(|t| serde_json::from_str::<serde_json::Map<String, Json>>(t).ok()) else { return false };
    let Some(list) = host.remove(IMPORTS_KEY) else { return false };
    let mut imports = gridcraft_engine::model::Imports::default();
    for item in list.as_array().into_iter().flatten().take(gridcraft_engine::model::IMPORT_MAX_COUNT) {
        let Ok(i) = serde_json::from_value::<gridcraft_engine::model::Import>(item.clone()) else { continue };
        let Some(key) = gridcraft_engine::model::ImportKey::new(&i.key.source, &i.key.range) else { continue };
        let _ = imports.set(key, Some(i.state));
    }
    let only_version = host.keys().all(|k| k == "v");
    wb.host_data = if only_version { None } else { serde_json::to_string(&host).ok() };
    let back = !imports.is_empty();
    wb.imports = imports;
    back
}

/// [`from_host`] on the session's open workbook, recalculating when imports came back (a file
/// just opened was calculated without them, so its IMPORTRANGE cells and their dependents say
/// `#REF!`). Only those cells and what reads them are recalculated: the file was calculated in
/// full on reading, and a second full pass cost a big sheet 1.6 s of its open.
pub fn from_host_recalc(s: &mut Session) {
    if let Some(d) = s.active_mut()
        && from_host(Arc::make_mut(&mut d.wb))
    {
        let (wb, calc) = (&mut d.wb, &mut d.calc);
        // The partial pass is only an optimisation and must end exactly where a full pass
        // would; whenever that is not certain, the full pass runs (as before this change).
        // Manual mode: cells_changed evaluates only the cells named, so the imports'
        // dependents would keep their #REF! until F9. Iterative calculation: a full pass
        // iterates every loop again, the partial one only loops that read an import.
        if wb.calc.mode == gridcraft_engine::model::CalcMode::Manual || wb.calc.iterative {
            calc.recalc_all(Arc::make_mut(wb));
            return;
        }
        let before: Vec<_> = wb.sheets.iter().map(|s| s.spill_ranges.clone()).collect();
        let cells = import_cells(wb);
        calc.cells_changed(Arc::make_mut(wb), &cells);
        // Spills: which of two overlapping spill areas wins (#SPILL!) depends on the order of
        // the full pass. Any change to a spill area, or any #SPILL! at all, and the full pass
        // decides.
        let spills_moved = wb.sheets.iter().zip(&before).any(|(s, b)| s.spill_ranges != *b);
        if spills_moved || any_spill_error(wb) {
            calc.recalc_all(Arc::make_mut(wb));
        }
    }
}

/// True when any cell shows `#SPILL!`.
fn any_spill_error(wb: &Workbook) -> bool {
    use gridcraft_engine::core::{CellError, Value};
    wb.sheets.iter().any(|s| s.cells.iter().any(|(_, c)| c.formula.is_some() && c.value == Value::Error(CellError::Spill)))
}

/// Every cell whose formula calls IMPORTRANGE (the engine's own list is private to it).
fn import_cells(wb: &Workbook) -> Vec<(usize, gridcraft_engine::core::CellRef)> {
    use gridcraft_engine::formula::Expr;
    let calls = |e: &Expr| {
        let mut found = false;
        e.walk(&mut |x| found |= matches!(x, Expr::Call(n, _) if n.eq_ignore_ascii_case("IMPORTRANGE")));
        found
    };
    let mut out = Vec::new();
    for (si, sheet) in wb.sheets.iter().enumerate() {
        for (c, cell) in sheet.cells.iter() {
            if cell.formula.as_ref().and_then(|f| f.with_expr(calls)) == Some(true) {
                out.push((si, c));
            }
        }
    }
    out
}

/// Cells as few ranges as simply found: runs along each row, then runs of equal row runs.
fn runs(cells: &[gridcraft_engine::core::CellRef]) -> String {
    use gridcraft_engine::core::{CellRef, RangeRef};
    let mut sorted = cells.to_vec();
    sorted.sort_by_key(|c| (c.row, c.col));
    let mut row_runs: Vec<(u32, u32, u32)> = Vec::new();
    for c in sorted {
        match row_runs.last_mut() {
            Some((r, _, end)) if *r == c.row && *end + 1 == c.col => *end = c.col,
            _ => row_runs.push((c.row, c.col, c.col)),
        }
    }
    let mut blocks: Vec<RangeRef> = Vec::new();
    for (r, a, b) in row_runs {
        match blocks.iter_mut().find(|x| x.end.row + 1 == r && x.start.col == a && x.end.col == b) {
            Some(x) => x.end.row = r,
            None => blocks.push(RangeRef::new(CellRef::new(r, a), CellRef::new(r, b))),
        }
    }
    blocks.iter().map(|r| r.a1()).collect::<Vec<_>>().join(",")
}

/// File extensions the apps open as video (lower case). No `ts`: that is TypeScript source far more
/// often than a video, and it must keep opening as text. The server's mime tables and the prepared
/// copy (`/playable`) are made for exactly these; the apps use this one list to tell a video.
pub const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "webm", "ogv", "mov", "mkv", "avi", "wmv", "mpg", "mpeg", "m2ts", "mts", "3gp", "flv"];

/// Whether a file name (any case) ends in one of [`VIDEO_EXTS`].
pub fn is_video_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| VIDEO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

#[cfg(test)]
mod video_list_tests {
    use super::*;

    #[test]
    fn the_shared_video_list() {
        for n in ["a.mp4", "a.MKV", "x.avi", "x.wmv", "x.mpg", "x.3gp", "x.flv", "x.m2ts"] {
            assert!(is_video_name(n), "{n}");
        }
        for n in ["a.mp3", "a.png", "avi", "a.", "a.avi.txt", "mkv", "main.ts"] {
            assert!(!is_video_name(n), "{n}");
        }
    }
}
