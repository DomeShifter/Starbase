//! Card 706: whether a cell is the same place after what somebody else did. Moved rows, columns and
//! cells are known only from the engine's own log, which comes with a change made here and with the
//! server's word about an undo. When only the sheet before and after are known (a lost connection, a sort),
//! nothing is looked up elsewhere: either it is certain that nothing moved at the cell, or it can't be told.
use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, RangeRef, Value};
use gridcraft_engine::formula::adjust::{Axis, Edit, adjust};
use gridcraft_engine::formula::{Anchor, Expr, RefKind, Reference, SheetSel};
use gridcraft_engine::model::{Cell, Comment, Sheet};
use serde::{Deserialize, Serialize};

use crate::queue::Heard;
use crate::{Change, could_move};

/// What the server says of an undo or redo (`ToClient::Applied`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Undid {
    /// The connection that asked for it.
    pub by: String,
    /// Whether a cell may have another address now.
    pub moves: bool,
    /// What it put in, took out and moved, where that is known; empty with `moves`: it isn't.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    edits: Vec<Noted>,
}

/// More edits than this are not sent, nor kept for it.
const MOST_EDITS: usize = 1_000;

impl Undid {
    /// `edits`: what the undone change did, in order; `redo`: it was done again.
    pub fn new(by: &str, moves: bool, edits: &[(String, Edit)], redo: bool) -> Undid {
        let edits: Option<Vec<(String, Edit)>> = match edits.len() {
            0..=MOST_EDITS if redo => Some(edits.to_vec()),
            0..=MOST_EDITS => edits.iter().rev().map(|(on, e)| Some((on.clone(), back(e)?))).collect(),
            _ => None,
        };
        let noted = |(on, edit)| Noted { on, edit };
        Undid { by: by.into(), moves, edits: edits.unwrap_or_default().into_iter().map(noted).collect() }
    }

    pub fn edits(&self) -> Vec<(String, Edit)> {
        self.edits.iter().map(|n| (n.on.clone(), n.edit.clone())).collect()
    }
}

/// What the server knows of the cells since a tab was last connected (`ToClient::Welcome`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Since {
    /// Every cell still has its address. Notes and comments may have been cut from an empty one.
    NothingMoved,
}

/// The edit that takes `edit` back.
pub fn back(edit: &Edit) -> Option<Edit> {
    Some(match edit.clone() {
        Edit::Insert { axis, at, count } => Edit::Delete { axis, at, count },
        Edit::Delete { axis, at, count } => Edit::Insert { axis, at, count },
        Edit::InsertCells { axis, range } => Edit::DeleteCells { axis, range },
        Edit::DeleteCells { axis, range } => Edit::InsertCells { axis, range },
        Edit::Move { from, to_row, to_col } => {
            let end = CellRef { row: to_row + (from.end.row - from.start.row), col: to_col + (from.end.col - from.start.col) };
            Edit::Move { from: RangeRef::new(CellRef { row: to_row, col: to_col }, end), to_row: from.start.row, to_col: from.start.col }
        }
        Edit::MoveToSheet { .. } => return None,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Noted {
    on: String,
    #[serde(with = "EditDef")]
    edit: Edit,
}

/// The engine's own types have no JSON.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Axis", rename_all = "snake_case")]
enum AxisDef {
    Rows,
    Cols,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Edit", rename_all = "snake_case")]
enum EditDef {
    Insert {
        #[serde(with = "AxisDef")]
        axis: Axis,
        at: u32,
        count: u32,
    },
    Delete {
        #[serde(with = "AxisDef")]
        axis: Axis,
        at: u32,
        count: u32,
    },
    Move {
        from: RangeRef,
        to_row: u32,
        to_col: u32,
    },
    InsertCells {
        #[serde(with = "AxisDef")]
        axis: Axis,
        range: RangeRef,
    },
    DeleteCells {
        #[serde(with = "AxisDef")]
        axis: Axis,
        range: RangeRef,
    },
    MoveToSheet {
        from: RangeRef,
        to_sheet: String,
        to_row: u32,
        to_col: u32,
    },
}

/// `crate::apply`, with the rows, columns and cells it put in, took out or moved: the sheet's name and
/// the edit. Empty doesn't mean that nothing moved: a sort, for one, isn't noted.
pub fn apply_noting(s: &mut Session, change: &Change) -> (Result<(), String>, Vec<(String, Edit)>) {
    let log = |s: &mut Session, to| s.active_mut().and_then(|d| std::mem::replace(&mut d.edits, to));
    let before = log(s, Some(Vec::new()));
    let done = crate::apply(s, change);
    (done, log(s, before).unwrap_or_default())
}

/// Card 528: whether the cell at `at` is still the same place after what arrived from the server. `was`
/// and `now`: its sheet before and after; `change`: what arrived, None for the whole file again.
pub fn cell_still_there(was: &Sheet, now: &Sheet, at: CellRef, change: Option<&Change>, heard: &Heard) -> bool {
    // While a row change of her own waits, what is known counts in the server's rows, not in hers.
    if heard.own_waits || now.merge_at(at).is_some_and(|m| m.start != at) {
        return false; // the second: hidden under a merge
    }
    if heard.stays {
        // After an undo the server's word is all of it; after a lost connection a comment may have been cut away.
        return change.is_some() || !comments_moved(was, now, at);
    }
    if !heard.edits.is_empty() {
        return follow(at, &was.name, &heard.edits) == Some(at);
    }
    match change.filter(|c| !could_move(c)) {
        Some(Change::State { .. }) => !comments_moved(was, now, at) && not_cut(was, now, at),
        Some(_) => true,
        None => nothing_moved(was, now, at),
    }
}

/// A paste may write beside the cell, but a cut takes its cells along.
fn not_cut(was: &Sheet, now: &Sheet, at: CellRef) -> bool {
    let filled = |c: Option<&Cell>| c.is_some_and(Cell::has_content);
    let beside = |c: &CellRef| *c != at && (c.row == at.row || c.col == at.col);
    now.cells.diff(&was.cells).into_iter().filter(beside).all(|c| filled(now.cells.get(c)) || !filled(was.cells.get(c)))
}

/// Whether it is certain, from what the sheet holds before and after alone, that nothing moved at `at`:
/// its row still holds what it held, and what tells its column, the topmost value in it, still stands there.
/// Its own cell may be another now, but only when no other cell of its row or column is: else the cells
/// themselves may have moved, as in a sort of that one column. A formula tells no row, for a new row elsewhere can
/// rewrite it; but when a filled cell of its row holds another entry now, or none, a formula too, nothing is certain.
/// One that was empty and is filled now says nothing. A row or value that the sheet has twice tells nothing, and
/// neither does an empty one, unless the whole sheet holds what it held.
pub fn nothing_moved(was: &Sheet, now: &Sheet, at: CellRef) -> bool {
    if std::ptr::eq(was, now) {
        return true;
    }
    if comments_moved(was, now, at) {
        return false;
    }
    let others = changed(was, now);
    if others.is_empty() {
        return true;
    }
    let own = others.contains(&at);
    if own && others.iter().any(|c| *c != at && (c.row == at.row || c.col == at.col)) {
        return false;
    }
    let was_filled = |c: &CellRef| was.cells.get(*c).is_some_and(Cell::has_content);
    if others.iter().any(|c| *c != at && c.row == at.row && was_filled(c)) {
        return false;
    }
    let held: Vec<(u32, &Value)> = entered(was).filter(|(c, _)| c.row == at.row && !(own && *c == at)).map(|(c, v)| (c.col, v)).collect();
    let Some((col, value)) = held.first() else { return false };
    let holds = |sheet: &Sheet, row: u32| held.iter().all(|(col, v)| entered_at(sheet, CellRef { row, col: *col }) == Some(v));
    let only = |sheet: &Sheet| {
        let mut rows = entered(sheet).filter(|(c, v)| c.col == *col && v == value).map(|(c, _)| c.row).filter(|row| holds(sheet, *row));
        rows.next() == Some(at.row) && rows.next().is_none()
    };
    let top = |sheet: &'_ Sheet| entered(sheet).filter(|(c, _)| c.col == at.col).min_by_key(|(c, _)| c.row).map(|(c, v)| (c, v.clone()));
    let Some((head, name)) = top(was) else { return false };
    let once = |sheet: &Sheet| entered(sheet).filter(|(c, v)| c.row == head.row && **v == name).count() == 1;
    only(was) && only(now) && top(now) == Some((head, name.clone())) && once(was) && once(now)
}

/// The cells in which something else is entered now, or nothing any more.
fn changed(was: &Sheet, now: &Sheet) -> Vec<CellRef> {
    now.cells.diff(&was.cells).into_iter().filter(|c| !same_content(was.cells.get(*c), now.cells.get(*c))).collect()
}

/// Whether every cell of the sheet holds what it held.
pub fn same_entries(was: &Sheet, now: &Sheet) -> bool {
    changed(was, now).is_empty()
}

/// Whether it is known what moved, or that nothing did (`change`, `heard`: as for `cell_still_there`).
pub fn moves_known(change: Option<&Change>, heard: &Heard) -> bool {
    heard.stays || !heard.edits.is_empty() || change.is_some_and(|c| !could_move(c))
}

/// Both hold the same or nothing. A formula's result may differ: it follows other cells.
fn same_content(a: Option<&Cell>, b: Option<&Cell>) -> bool {
    match (a.filter(|c| c.has_content()), b.filter(|c| c.has_content())) {
        (Some(a), Some(b)) => a.formula == b.formula && a.py == b.py && (a.formula.is_some() || a.value == b.value),
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// What was entered in a cell; not a formula, which a new row elsewhere can rewrite.
fn plain(c: &Cell) -> Option<&Value> {
    (c.has_content() && c.formula.is_none() && c.py.is_none()).then_some(&c.value)
}

fn entered_at(sheet: &Sheet, at: CellRef) -> Option<&Value> {
    sheet.cells.get(at).and_then(plain)
}

fn entered(sheet: &Sheet) -> impl Iterator<Item = (CellRef, &Value)> {
    sheet.cells.iter().filter_map(|(at, c)| Some((at, plain(c)?)))
}

/// Whether a note or comment of `was` stands further along its row or column in `now`; the one on
/// `own`, anywhere else (cut and pasted).
fn comments_moved(was: &Sheet, now: &Sheet, own: CellRef) -> bool {
    let has = |sh: &Sheet, at: &CellRef, c: &Comment| {
        // A thread by its id; a note has none.
        sh.comments.get(at).is_some_and(|o| o.id == c.id && (!c.id.is_empty() || (&o.author, &o.text) == (&c.author, &c.text)))
    };
    let mut gone = was.comments.iter().filter(|(at, c)| !has(now, at, c));
    let come: Vec<CellRef> = now.comments.iter().filter(|(at, c)| !has(was, at, c)).map(|(at, _)| *at).collect();
    gone.any(|(at, c)| come.iter().any(|to| (*at == own || to.row == at.row || to.col == at.col) && has(now, to, c)))
}

/// Where the cell `at` of `sheet` is after `edits`; None: it was taken out.
pub fn follow(at: CellRef, sheet: &str, edits: &[(String, Edit)]) -> Option<CellRef> {
    edits.iter().filter(|(on, _)| on == sheet).try_fold(at, |at, (on, edit)| {
        let kind = RefKind::Cell(Anchor { row: at.row, col: at.col, row_abs: false, col_abs: false });
        match adjust(Expr::Ref(Reference { sheet: SheetSel::Current, kind }), on, on, edit) {
            Expr::Ref(Reference { sheet: SheetSel::Current, kind: RefKind::Cell(a) }) => Some(CellRef { row: a.row, col: a.col }),
            _ => None,
        }
    })
}
