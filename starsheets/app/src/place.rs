//! Card 706: where a person's place went when somebody else changed the sheet. A selection is a place
//! in the table, not an address: it goes along with its rows and columns, so that what is typed next is
//! not written over another row. Rows put in and taken out are known from the engine's own log. When
//! only the sheet before and after are known (a lost connection, somebody's undo, a sort), the row is
//! looked up by what it holds; if that isn't certain, nothing moves and the person is told to look.
use std::collections::HashMap;
use std::sync::Arc;

use gridcraft_engine::Selection;
use gridcraft_engine::core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};
use gridcraft_engine::formula::adjust::{Axis, Edit, adjust};
use gridcraft_engine::formula::{Anchor, Expr, RefKind, Reference, SheetSel};
use gridcraft_engine::model::{Cell, Sheet, Value, Workbook};
use gridcraft_ui_egui::SheetApp;
use starsheets_sync::queue::Heard;
use starsheets_sync::{self as sync, Change};

/// The row, the column of the active cell was taken out: it is in the one that took its place.
pub type TakenOut = (bool, bool);

const CHECK: &str = "Check where you are";
const LOOK: &str = "Somebody may have changed the rows or columns, and it can't be told where your place is now. Look where you are before you type.";

/// Where the active cell of the sheet in view went.
pub struct Went {
    /// That sheet, as it was numbered before.
    pub sheet: usize,
    pub from: CellRef,
    pub to: CellRef,
    pub out: TakenOut,
}

/// Something arrived and is on screen (as in `opencell::arrived`): the selection goes along, here and as
/// remembered for the other sheets, and so does a run of Tabs.
pub fn follow(app: &mut SheetApp, shown: &Workbook, change: Option<&Change>, heard: &Heard) -> Option<Went> {
    let open = app.editor.as_ref().or(app.held_editor.as_ref());
    // Her own Undo leaves her where she is, but not what she types next in another row than she meant.
    if !heard.changed || (heard.own_undo && open.is_none()) {
        return None;
    }
    let sheet_gone = open.is_some_and(|e| e.sheet_uid == crate::opencell::GONE);
    let d = app.session.active()?;
    let view = d.wb.active_sheet();
    let sheet = sync::same_sheet(&d.wb, view, shown)?;
    let step = Step::new(shown.sheets.get(sheet)?, d.wb.sheets.get(view)?, change, heard);
    let from = d.selection.active;
    let out = open.filter(|e| e.doc == d.uid && e.cell == from).map_or((false, false), |e| e.taken_out);
    let moved = step.moved(&d.selection, out);
    // Of the others only those that are where they were: the engine remembers them by their number.
    let others = d.sheet_selections.iter().enumerate().filter(|(i, _)| *i != view).filter_map(|(i, sel)| {
        let (was, now) = shown.sheets.get(i).zip(d.wb.sheets.get(i)).filter(|(a, b)| a.name == b.name)?;
        Some((i, Step::new(was, now, change, heard).moved(sel, (false, false))?.0))
    });
    let others: Vec<(usize, Selection)> = others.collect();
    let run = app.tab_run.filter(|(doc, on, _, at)| (*doc, *on, *at) == (d.uid, sheet, from));
    let start = run.and_then(|(_, _, col, _)| step.moved(&Selection::at(CellRef { col, ..from }), (false, false)));
    let d = app.session.active_mut()?;
    for (i, sel) in others {
        d.sheet_selections[i] = sel;
    }
    let Some((to, out)) = moved else {
        if !(heard.own_undo || sheet_gone || app.session.read_only) {
            crate::arrived::say(app, CHECK, LOOK.into(), Some(from.a1()));
        }
        return Some(Went { sheet, from, to: from, out });
    };
    let at = to.active;
    d.selection = to;
    if let Some((doc, _, col, _)) = run {
        app.tab_run = Some((doc, view, start.map_or(col, |(s, _)| s.active.col), at));
    }
    Some(Went { sheet, from, to: at, out })
}

/// What happened to one sheet.
pub struct Step<'a> {
    /// The sheet before and after what others did.
    was: Arc<Sheet>,
    now: Arc<Sheet>,
    /// As it is on screen now.
    shown: Arc<Sheet>,
    change: Option<&'a Change>,
    /// Empty: not known.
    edits: &'a [(String, Edit)],
}

impl<'a> Step<'a> {
    /// `was`, `now`: the sheet on screen before and after; `change`, `heard`: as in `opencell::arrived`.
    pub fn new(was: &Arc<Sheet>, now: &Arc<Sheet>, change: Option<&'a Change>, heard: &'a Heard) -> Step<'a> {
        let (before, after) = crate::opencell::by_others(heard, was, now);
        // While a row change of her own waits, the edits count in the server's rows, not in hers.
        let (change, edits) = if heard.own_waits { (None, &[][..]) } else { (change, &heard.edits[..]) };
        Step { was: before.unwrap_or_else(|| was.clone()), now: after.unwrap_or_else(|| now.clone()), shown: now.clone(), change, edits }
    }

    /// Where `sel` is now; `out`: what is known of its active cell from before. None: it can't be told.
    pub fn moved(&self, sel: &Selection, mut out: TakenOut) -> Option<(Selection, TakenOut)> {
        let mut to = sel.clone();
        if self.edits.is_empty() {
            let (rows, cols) = self.found(sel)?;
            let by = |c: CellRef, rows: i64, cols: i64| {
                let add = |n: u32, by: i64, max: u32| (i64::from(n) + by).clamp(0, i64::from(max) - 1) as u32;
                CellRef { row: add(c.row, rows, MAX_ROWS), col: add(c.col, cols, MAX_COLS) }
            };
            (to.active, to.anchor) = (by(sel.active, rows, cols), by(sel.anchor, rows, cols));
            for r in &mut to.ranges {
                // A whole column stays one.
                let (rows, cols) = (if r.is_full_cols() { 0 } else { rows }, if r.is_full_rows() { 0 } else { cols });
                *r = RangeRef::new(by(r.start, rows, cols), by(r.end, rows, cols));
            }
        }
        for edit in self.edits.iter().filter(|(on, _)| *on == self.was.name) {
            let (active, gone) = cell_after(to.active, edit);
            out = (out.0 || gone.0, out.1 || gone.1);
            to.active = active;
            to.anchor = cell_after(to.anchor, edit).0;
            to.ranges.iter_mut().for_each(|r| *r = range_after(*r, edit));
        }
        let hidden = self.shown.merge_at(to.active).is_some_and(|m| m.start != to.active);
        if to != *sel || hidden {
            self.settle(&mut to, &mut out);
        }
        Some((to, out))
    }

    /// Inside the sheet, whole merged cells, the active cell inside the last area.
    fn settle(&self, to: &mut Selection, out: &mut TakenOut) {
        let last = to.current();
        if !last.contains(to.active) {
            if out.0 || out.1 {
                // The last line of the area was taken out: the one before it is the last now.
                let at = to.active;
                to.active = CellRef { row: at.row.clamp(last.start.row, last.end.row), col: at.col.clamp(last.start.col, last.end.col) };
                *out = (out.0 && to.active.row == at.row, out.1 && to.active.col == at.col);
            } else {
                *to = Selection::at(to.active);
            }
        }
        to.active = self.shown.clamp_to_grid(to.active);
        if let Some(m) = self.shown.merge_at(to.active) {
            to.active = m.start;
        }
        for r in &mut to.ranges {
            if !r.is_full_cols() && !r.is_full_rows() {
                *r = RangeRef::new(self.shown.clamp_to_grid(r.start), self.shown.clamp_to_grid(r.end));
            }
        }
        to.expand_merges(&self.shown);
        if !to.current().contains(to.anchor) {
            to.anchor = to.active;
        }
    }

    /// By how many rows and columns the selection moved, by what the sheet holds: every corner of it by
    /// the same.
    fn found(&self, sel: &Selection) -> Option<(i64, i64)> {
        if Arc::ptr_eq(&self.was, &self.now) {
            return Some((0, 0));
        }
        let at = sel.active;
        let mut corners = vec![at, sel.anchor];
        // Enough of many areas to see that not all went the same way.
        const ENOUGH: usize = 32;
        for r in &sel.ranges {
            match (r.is_full_cols(), r.is_full_rows()) {
                (true, true) => {}
                (true, false) => corners.extend([CellRef { row: at.row, ..r.start }, CellRef { row: at.row, ..r.end }]),
                (false, true) => corners.extend([CellRef { col: at.col, ..r.start }, CellRef { col: at.col, ..r.end }]),
                (false, false) => corners.extend([r.start, r.end]),
            }
        }
        let mut seen = std::collections::HashSet::new();
        corners.retain(|c| seen.insert((c.row, c.col)));
        let mut by = corners.into_iter().take(ENOUGH).map(|c| self.cell_found(c));
        let first = by.next()??;
        by.all(|b| b == Some(first)).then_some(first)
    }

    fn cell_found(&self, at: CellRef) -> Option<(i64, i64)> {
        let (was, now) = (&*self.was, &*self.now);
        if sync::cell_still_there(was, now, at, self.change, &[]) {
            return Some((0, 0));
        }
        let by = |to: u32, from: u32| i64::from(to) - i64::from(from);
        match (line_found(was, now, at, Axis::Rows), line_found(was, now, at, Axis::Cols)) {
            (Some(row), None) => Some((by(row, at.row), 0)),
            (None, Some(col)) => Some((0, by(col, at.col))),
            // Its row says that no column moved, and its column that no row did.
            (Some(row), Some(col)) => ((row, col) == (at.row, at.col)).then_some((0, 0)),
            (None, None) => None,
        }
        // Notes that went elsewhere say that something did move.
        .filter(|by| *by != (0, 0) || !sync::comments_moved(was, now, at))
    }
}

/// The row (`Axis::Rows`) or column of `at`, in `now`: the only one that holds what it held, with cells
/// filled or emptied but none changed. An empty one: as far below the nearest filled one above it, when
/// nothing was filled in between. None when there is no such line or more than one, or when the other
/// coordinate may have moved as well.
fn line_found(was: &Sheet, now: &Sheet, at: CellRef, axis: Axis) -> Option<u32> {
    let turn = |c: CellRef| if axis == Axis::Rows { (c.row, c.col) } else { (c.col, c.row) };
    let (own, across) = turn(at);
    let from = filled(was).map(|(c, _)| turn(c).0).filter(|line| *line <= own).max()?;
    let held: HashMap<u32, &Value> = filled(was).filter(|(c, _)| turn(*c).0 == from).filter_map(|(c, v)| Some((turn(c).1, v?))).collect();
    // The lines that hold the same, and the last place where they do.
    let alike = |sheet: &Sheet| {
        let mut lines: HashMap<u32, (usize, usize, u32)> = HashMap::new();
        for (c, value) in filled(sheet) {
            let (line, place) = turn(c);
            let Some(value) = value else { continue };
            let (same, all, last) = lines.entry(line).or_default();
            *all += 1;
            if held.get(&place) == Some(&value) {
                (*same, *last) = (*same + 1, place.max(*last));
            }
        }
        let mut found = lines.into_iter().filter(|(_, (same, all, _))| *same > 0 && (*same == held.len() || same == all));
        let one = found.next().map(|(line, (.., last))| (line, last));
        one.filter(|_| found.next().is_none())
    };
    (alike(was)?.0 == from).then_some(())?;
    let (to, last) = alike(now)?;
    let gap = own - from;
    if filled(now).any(|(c, _)| (to + 1..=to + gap).contains(&turn(c).0)) {
        return None;
    }
    let ends = |sheet: &Sheet| filled(sheet).all(|(c, _)| turn(c).1 <= last);
    (last >= across || (ends(was) && ends(now)) || same_things(was, now, |c| turn(c).1 == across)).then_some(to + gap)
}

/// The filled cells and what was entered in them; None for a formula, which a new row can rewrite.
fn filled(sheet: &Sheet) -> impl Iterator<Item = (CellRef, Option<&Value>)> {
    let entered = |c: &'_ Cell| c.formula.is_none() && c.py.is_none();
    sheet.cells.iter().filter(|(_, c)| c.has_content()).map(move |(at, c)| (at, entered(c).then_some(&c.value)))
}

/// Whether these cells hold the same in both, in whatever order, with some more or some less.
fn same_things(was: &Sheet, now: &Sheet, which: impl Fn(CellRef) -> bool) -> bool {
    let count = |sheet: &Sheet| {
        let mut all: HashMap<String, usize> = HashMap::new();
        filled(sheet).filter(|(at, _)| which(*at)).filter_map(|(_, v)| v).for_each(|v| *all.entry(format!("{v:?}")).or_default() += 1);
        all
    };
    let within = |a: &HashMap<String, usize>, b: &HashMap<String, usize>| a.iter().all(|(v, n)| b.get(v).is_some_and(|m| m >= n));
    let (was, now) = (count(was), count(now));
    !was.is_empty() && !now.is_empty() && (within(&was, &now) || within(&now, &was))
}

/// The cell after one edit, and whether its row or column was taken out.
fn cell_after(at: CellRef, edit: &(String, Edit)) -> (CellRef, TakenOut) {
    if let Some(to) = sync::follow(at, &edit.0, std::slice::from_ref(edit)) {
        return (to, (false, false));
    }
    match &edit.1 {
        Edit::Delete { axis: Axis::Rows, at: row, .. } => (CellRef { row: *row, ..at }, (true, false)),
        Edit::Delete { axis: Axis::Cols, at: col, .. } => (CellRef { col: *col, ..at }, (false, true)),
        Edit::DeleteCells { axis: Axis::Rows, range } => (CellRef { row: range.start.row, ..at }, (true, false)),
        Edit::DeleteCells { axis: Axis::Cols, range } => (CellRef { col: range.start.col, ..at }, (false, true)),
        _ => (at, (false, false)),
    }
}

/// An area as a formula refers to it: whole columns and rows as such.
pub fn as_reference(r: RangeRef) -> RefKind {
    let anchor = |c: CellRef| Anchor { row: c.row, col: c.col, row_abs: false, col_abs: false };
    if r.is_full_cols() {
        RefKind::Cols(r.start.col, false, r.end.col, false)
    } else if r.is_full_rows() {
        RefKind::Rows(r.start.row, false, r.end.row, false)
    } else {
        RefKind::Range(anchor(r.start), anchor(r.end))
    }
}

/// The area after one edit, as a formula's reference goes; taken out whole: the line in its place.
fn range_after(r: RangeRef, edit: &(String, Edit)) -> RangeRef {
    let (on, edit_) = edit;
    let was = Expr::Ref(Reference { sheet: SheetSel::Current, kind: as_reference(r) });
    match adjust(was, on, on, edit_) {
        Expr::Ref(Reference { sheet: SheetSel::Current, kind }) => match kind {
            RefKind::Cols(a, _, b, _) => RangeRef::new(CellRef { row: 0, col: a }, CellRef { row: MAX_ROWS - 1, col: b }),
            RefKind::Rows(a, _, b, _) => RangeRef::new(CellRef { row: a, col: 0 }, CellRef { row: b, col: MAX_COLS - 1 }),
            RefKind::Range(a, b) => RangeRef::new(CellRef { row: a.row, col: a.col }, CellRef { row: b.row, col: b.col }),
            RefKind::Cell(a) => RangeRef::cell(CellRef { row: a.row, col: a.col }),
        },
        _ => RangeRef::new(cell_after(r.start, edit).0, cell_after(r.end, edit).0),
    }
}
