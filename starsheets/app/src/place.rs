//! Card 706: where a person's place went when somebody else changed the sheet. A selection is a place
//! in the table, not an address: it goes along with its rows and columns, so that what is typed next is
//! not written over another row. Rows put in and taken out are known from the engine's own log. When
//! only the sheet before and after are known (a lost connection, somebody's undo, a sort), a place is
//! proven only by the one row (or column) that holds everything hers held; without that nothing moves
//! and the person is told to look. Cells that somebody cut or dragged away go without her.
use std::collections::HashMap;
use std::sync::Arc;

use gridcraft_engine::Selection;
use gridcraft_engine::core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef, Value};
use gridcraft_engine::formula::adjust::{Axis, Edit, adjust};
use gridcraft_engine::formula::{Anchor, Expr, RefKind, Reference, SheetSel};
use gridcraft_engine::model::{Cell, Sheet, Workbook};
use gridcraft_ui_egui::SheetApp;
use starsheets_sync::queue::Heard;
use starsheets_sync::{self as sync, Change};

/// The row, the column of the active cell was taken out: it is in the one that took its place.
pub type TakenOut = (bool, bool);

const DELETED: &str = "The sheet was deleted";
const CHECK: &str = "Check where you are";
const LOOK: &str = "Somebody may have changed the rows or columns, and it can't be told where your place is now. Look where you are before you type.";
const TAKEN: &str = "Somebody deleted the row or column you were in, and another one took its place. Look where you are before you type.";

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
    let (typing, sheet_gone) = (open.is_some(), open.is_some_and(|e| e.sheet_uid == crate::opencell::GONE));
    let quiet = heard.own_undo || app.session.read_only;
    let d = app.session.active()?;
    let view = d.wb.active_sheet();
    let sheet = sync::same_sheet(&d.wb, view, shown);
    if sync::same_sheet(shown, shown.active_sheet(), &d.wb).is_none() {
        // The sheet she was on was deleted: her place on the one in view now is that one's own.
        let own = sheet.map(|i| {
            // The engine takes the deleted sheet's selection out when it deletes the sheet itself.
            let own = if change.is_some() && d.sheet_selections.len() <= d.wb.sheets.len() { view } else { i };
            let sel = d.sheet_selections.get(own).cloned().unwrap_or_default();
            let step = Step::new(&shown.sheets[i], &d.wb.sheets[view], change, heard);
            step.moved(&sel, (false, false)).map_or(sel, |(sel, _)| sel)
        });
        let text = format!("Somebody deleted the sheet you were on. You are on \u{201C}{}\u{201D} now.", d.wb.sheets.get(view)?.name);
        app.session.active_mut()?.selection = own.unwrap_or_default();
        app.tab_run = None;
        let_go(app);
        // An open cell says it itself, with what was typed. A box: it takes the keys.
        if !typing && !quiet {
            match app.message {
                None => app.message = Some((DELETED.into(), text)),
                Some(_) => crate::arrived::say(app, DELETED, text, None),
            }
        }
        return None;
    }
    let sheet = sheet?;
    let step = Step::new(shown.sheets.get(sheet)?, d.wb.sheets.get(view)?, change, heard);
    let from = d.selection.active;
    let out = open.filter(|e| e.doc == d.uid && e.cell == from).map_or((false, false), |e| e.taken_out);
    let moved = step.moved(&d.selection, out);
    let (taken, stays) = (step.taken(from), moved.as_ref().is_none_or(|(to, _)| *to == d.selection));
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
        if !(quiet || sheet_gone) {
            crate::arrived::say(app, CHECK, LOOK.into(), Some(from.a1()));
        }
        return Some(Went { sheet, from, to: from, out });
    };
    let at = to.active;
    d.selection = to;
    if let Some((doc, _, col, _)) = run {
        app.tab_run = Some((doc, view, start.map_or(col, |(s, _)| s.active.col), at));
    }
    if !stays {
        let_go(app);
    }
    if taken && !typing && !quiet {
        crate::arrived::say(app, CHECK, TAKEN.into(), Some(at.a1()));
    }
    Some(Went { sheet, from, to: at, out })
}

/// What is being dragged and the menus of a cell belong to the place as it was.
fn let_go(app: &mut SheetApp) {
    let grid = &mut app.grid;
    (grid.drag, grid.drag_select) = (Default::default(), false);
    (grid.fill_menu, grid.filter_menu, grid.header_menu, grid.context_menu) = (None, None, None, None);
    (grid.list_picker, grid.list_key) = (None, None);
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
        for edit in self.known() {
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

    /// The edits of this sheet that take a place along: not a cut or a drag of some cells.
    fn known(&self) -> impl Iterator<Item = &'a (String, Edit)> {
        let along = |edit: &Edit| match edit {
            Edit::Move { from, .. } => from.is_full_rows() || from.is_full_cols(),
            Edit::MoveToSheet { .. } => false,
            _ => true,
        };
        self.edits.iter().filter(move |(on, edit)| *on == self.was.name && along(edit))
    }

    /// Whether the row or column of `at` was taken out.
    fn taken(&self, mut at: CellRef) -> bool {
        self.known().any(|edit| {
            let (to, out) = cell_after(at, edit);
            at = to;
            out != (false, false)
        })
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
        // Known to leave every row and column in its place, whatever it did to the cells: also when some
        // of them were dragged elsewhere.
        if self.change.is_some_and(|c| !sync::could_move(c) || sync::command(c) == "range.move") {
            return Some((0, 0));
        }
        let at = sel.active;
        let mut corners = vec![at, sel.anchor];
        for r in &sel.ranges {
            match (r.is_full_cols(), r.is_full_rows()) {
                (true, true) => {}
                (true, false) => corners.extend([CellRef { row: at.row, ..r.start }, CellRef { row: at.row, ..r.end }]),
                (false, true) => corners.extend([CellRef { col: at.col, ..r.start }, CellRef { col: at.col, ..r.end }]),
                (false, false) => corners.extend([r.start, r.end]),
            }
        }
        corners.sort_by_key(|c| (c.row, c.col));
        corners.dedup();
        if corners.iter().all(|c| sync::cell_still_there(&self.was, &self.now, *c, self.change, &[])) {
            return Some((0, 0));
        }
        // Each one is looked up in the whole sheet: not for a great many areas.
        const MANY: usize = 16;
        let mut by = corners.iter().take(MANY).map(|c| self.cell_found(*c));
        let first = by.next()??;
        (corners.len() <= MANY && by.all(|b| b == Some(first))).then_some(first)
    }

    fn cell_found(&self, at: CellRef) -> Option<(i64, i64)> {
        let (was, now) = (&*self.was, &*self.now);
        if sync::cell_still_there(was, now, at, self.change, &[]) {
            return Some((0, 0));
        }
        let by = |to: u32, from: u32| i64::from(to) - i64::from(from);
        let row = line_found(was, now, at, Axis::Rows).map(|row| (by(row, at.row), 0));
        let col = line_found(was, now, at, Axis::Cols).map(|col| (0, by(col, at.col)));
        let found = if row.is_some() && col.is_some() { row.filter(|_| row == col) } else { row.or(col) };
        // Notes that went elsewhere say that something did move.
        found.filter(|by| *by != (0, 0) || !sync::comments_moved(was, now, at))
    }
}

/// The row (`Axis::Rows`) or column of `at`, in `now`: the only one that holds every value it held, as
/// it was the only one before. None unless it also shows that the other coordinate did not move: by a
/// value at or past it that stands there once. A line of equal values shows nothing.
fn line_found(was: &Sheet, now: &Sheet, at: CellRef, axis: Axis) -> Option<u32> {
    let turn = |c: CellRef| if axis == Axis::Rows { (c.row, c.col) } else { (c.col, c.row) };
    let (own, across) = turn(at);
    let held: HashMap<u32, &Value> = entered(was).filter(|(c, _)| turn(*c).0 == own).map(|(c, v)| (turn(c).1, v)).collect();
    let only = |sheet: &Sheet| {
        let mut same: HashMap<u32, usize> = HashMap::new();
        entered(sheet).filter(|(c, v)| held.get(&turn(*c).1) == Some(v)).for_each(|(c, _)| *same.entry(turn(c).0).or_default() += 1);
        let mut all = same.into_iter().filter(|(_, n)| *n == held.len()).map(|(line, _)| line);
        all.next().filter(|_| all.next().is_none())
    };
    only(was).filter(|line| *line == own)?;
    let to = only(now)?;
    let once = |sheet: &Sheet, line: u32, value: &Value| entered(sheet).filter(|(c, v)| turn(*c).0 == line && *v == value).count() == 1;
    held.iter().any(|(place, v)| *place >= across && once(was, own, v) && once(now, to, v)).then_some(to)
}

/// The filled cells and what was entered in them, without formulas: a new row can rewrite those.
fn entered(sheet: &Sheet) -> impl Iterator<Item = (CellRef, &Value)> {
    let plain = |c: &Cell| c.has_content() && c.formula.is_none() && c.py.is_none();
    sheet.cells.iter().filter(move |(_, c)| plain(c)).map(|(at, c)| (at, &c.value))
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
