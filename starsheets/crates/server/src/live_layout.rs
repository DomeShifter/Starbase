//! Card 682: undo and redo of one person's change among those of others, and what has moved since. A step names cells
//! by their address; once rows, columns or cells moved, that address can be a colleague's cell.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gridcraft_engine::core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};
use gridcraft_engine::formula::adjust::Edit;
use gridcraft_engine::model::{Sheet, Workbook};
use starsheets_sync::{self as sync, Change, Moves, Undid};

use super::{HISTORY, Made, Room};

/// More shifts than this are forgotten: what was done before them can't be undone by address any more.
const MOST_SHIFTS: usize = 1_000;

/// One change that moved cells of a sheet.
struct Shift {
    /// What moved, in order, by the engine's own log; None: it has none (a sort, a paste).
    edits: Option<Vec<(String, Edit)>>,
    /// Where it can only be told from what the cells hold before and after: the rows and columns something may have left,
    /// and those it may leave when this is taken back.
    left: Option<[Lines; 2]>,
    /// It takes this one back.
    undoes: Option<Arc<Shift>>,
}

impl Shift {
    fn back(self: &Arc<Shift>) -> Arc<Shift> {
        let edits = self.edits.as_ref().and_then(|all| all.iter().rev().map(|(on, e)| Some((on.clone(), sync::back(e)?))).collect());
        let left = self.left.clone().map(|[gone, come]| [come, gone]);
        Arc::new(Shift { edits, left, undoes: Some(self.clone()) })
    }

    /// Whether the cell `at` of `sheet` stays where it is, and nothing else comes there.
    fn leaves(&self, sheet: &str, at: CellRef) -> bool {
        if let Some([gone, _]) = &self.left {
            return !gone.rows.contains(&at.row) && !gone.cols.contains(&at.col);
        }
        let Some(edits) = &self.edits else { return false };
        let onto = |(on, edit): &(String, Edit)| match edit {
            Edit::Move { from, to_row, to_col } => on == sheet && lands(from, *to_row, *to_col, at),
            Edit::MoveToSheet { from, to_sheet, to_row, to_col } => to_sheet == sheet && lands(from, *to_row, *to_col, at),
            _ => false,
        };
        !edits.iter().any(onto) && sync::follow(at, sheet, edits) == Some(at)
    }

    /// Whether whole rows or columns were put in another order or place, so what stands beside them counts.
    fn rearranges(&self) -> bool {
        let whole = |r: &RangeRef| r.end.col - r.start.col + 1 >= MAX_COLS || r.end.row - r.start.row + 1 >= MAX_ROWS;
        self.edits.as_ref().is_none_or(|edits| {
            edits.iter().any(|(_, e)| match e {
                Edit::Move { from, .. } | Edit::MoveToSheet { from, .. } => whole(from),
                _ => true,
            })
        })
    }
}

fn lands(from: &RangeRef, to_row: u32, to_col: u32, at: CellRef) -> bool {
    let (rows, cols) = (from.end.row - from.start.row, from.end.col - from.start.col);
    (to_row..=to_row + rows).contains(&at.row) && (to_col..=to_col + cols).contains(&at.col)
}

/// Every shift of each sheet, by its name, since the room opened.
#[derive(Clone, Default)]
pub(super) struct Layout(HashMap<String, Arc<Vec<Arc<Shift>>>>);

impl Layout {
    fn push(&mut self, sheet: &str, shift: Arc<Shift>) {
        let all = Arc::make_mut(self.0.entry(sheet.to_string()).or_default());
        if all.len() >= MOST_SHIFTS {
            *all = vec![Arc::new(Shift { edits: None, left: None, undoes: None })];
        }
        all.push(shift);
    }

    /// What moved on `sheet` since `then`, without what was taken back again. None: it can't be told.
    fn since(&self, then: &Layout, sheet: &str) -> Option<Vec<Arc<Shift>>> {
        let all = |l: &Layout| l.0.get(sheet).cloned().unwrap_or_default();
        let (then, now) = (all(then), all(self));
        if then.len() > now.len() || then.iter().zip(now.iter()).any(|(a, b)| !Arc::ptr_eq(a, b)) {
            return None;
        }
        let mut left: Vec<Arc<Shift>> = Vec::new();
        for shift in &now[then.len()..] {
            match (&shift.undoes, left.last()) {
                (Some(undoes), Some(last)) if Arc::ptr_eq(undoes, last) => drop(left.pop()),
                _ => left.push(shift.clone()),
            }
        }
        Some(left)
    }
}

/// One change of the undo history.
#[derive(Clone)]
pub(super) struct Step {
    /// Whose change it is (`Client::undo_as`).
    pub(super) by: String,
    before: Arc<Workbook>,
    after: Arc<Workbook>,
    /// Its undo and redo do the same.
    moves: Moves,
    /// What it put in, took out and moved, as far as that is known (`sync::apply_noting`).
    edits: Arc<[(String, Edit)]>,
    /// What it moved, last time it was done or undone; where everything was right after that; and its revision.
    shifts: Vec<(String, Arc<Shift>)>,
    layout: Layout,
    seq: u64,
}

/// Commands that write formulas anew for something that moved no cell.
fn only_rewrites(id: &str) -> bool {
    id.starts_with("formulas.")
        || matches!(id, "home.insertSheet" | "home.deleteSheet" | "sheet.rename" | "sheet.move" | "sheet.duplicate" | "data.textToColumns")
}

/// The cells that hold something else in `b` than in `a`, or look different. A formula's result doesn't count.
fn differ(a: &Sheet, b: &Sheet) -> Vec<CellRef> {
    a.cells.diff(&b.cells).into_iter().filter(|c| !sync::same_cell(a.cells.get(*c), b.cells.get(*c))).collect()
}

/// Whether filled cells of `was` hold something else in `now`, so they may have moved. `formulas`: these count as well.
fn mixed_up(was: &Sheet, now: &Sheet, formulas: bool) -> bool {
    let filled = |c: &CellRef| was.cells.get(*c).is_some_and(|c| c.has_content() && (formulas || c.formula.is_none()));
    was.merges != now.merges || differ(was, now).iter().any(filled)
}

/// A set of rows and columns.
#[derive(Clone, Default)]
struct Lines {
    rows: HashSet<u32>,
    cols: HashSet<u32>,
}

impl FromIterator<CellRef> for Lines {
    fn from_iter<T: IntoIterator<Item = CellRef>>(cells: T) -> Lines {
        let (rows, cols) = cells.into_iter().map(|c| (c.row, c.col)).unzip();
        Lines { rows, cols }
    }
}

/// Of a sort, for one: what stands beside a cell that holds something else now may belong elsewhere. A row that holds what
/// it held is as good as the same.
fn changed(was: &Sheet, now: &Sheet) -> Lines {
    differ(was, now).into_iter().collect()
}

/// Of a paste: a cut takes its cells along, so it leaves cells empty, or without their note.
fn emptied(was: &Sheet, now: &Sheet) -> Lines {
    let filled = |sheet: &Sheet, c: &CellRef| sheet.cells.get(*c).is_some_and(|c| c.has_content());
    let cells = was.cells.diff(&now.cells).into_iter().filter(|c| filled(was, c) && !filled(now, c));
    cells.chain(was.comments.keys().filter(|at| !now.comments.contains_key(at)).copied()).collect()
}

/// What `change`, which made `after` of `before`, moved: for each sheet that has any.
fn shifts(change: &Change, moves: Moves, edits: &[(String, Edit)], before: &Workbook, after: &Workbook) -> Vec<(String, Arc<Shift>)> {
    let new = |edits| Arc::new(Shift { edits, left: None, undoes: None });
    let pasted = matches!(change, Change::State { .. });
    let gone = before.sheets.iter().filter(|b| after.sheets.iter().all(|a| a.name != b.name)).map(|b| (b.name.clone(), new(None)));
    let mut out: Vec<_> = gone.collect();
    let id = sync::command(change);
    for now in &after.sheets {
        let on = |(on, e): &&(String, Edit)| *on == now.name || matches!(e, Edit::MoveToSheet { to_sheet, .. } if *to_sheet == now.name);
        let here: Vec<(String, Edit)> = edits.iter().filter(on).cloned().collect();
        let Some(was) = before.sheets.iter().find(|b| b.name == now.name) else {
            out.push((now.name.clone(), new(None)));
            continue;
        };
        if !here.is_empty() {
            out.push((now.name.clone(), new(Some(here))));
        } else if moves == Moves::Cells && !Arc::ptr_eq(was, now) {
            let formulas = edits.is_empty() && !only_rewrites(id);
            if mixed_up(was, now, formulas) {
                let left = (was.merges == now.merges)
                    .then(|| if pasted { [emptied(was, now), emptied(now, was)] } else { [changed(was, now), changed(was, now)] });
                out.push((now.name.clone(), Arc::new(Shift { edits: None, left, undoes: None })));
            }
        }
    }
    out
}

/// Whether anybody changed something beside what a step moved on this sheet (`to`: as the step left it), which would
/// end beside other rows when only the step's own cells (`touched`) go back.
fn neighbours_changed(to: &Sheet, now: &Sheet, touched: &[CellRef]) -> bool {
    let own: HashSet<CellRef> = touched.iter().copied().collect();
    let rows: HashSet<u32> = touched.iter().map(|c| c.row).collect();
    let cols: HashSet<u32> = touched.iter().map(|c| c.col).collect();
    let notes = to.comments.iter().filter(|(at, c)| now.comments.get(at) != Some(c)).map(|(at, _)| *at);
    let more = now.comments.keys().filter(|at| !to.comments.contains_key(at)).copied();
    let written = differ(to, now).into_iter().filter(|c| !own.contains(c));
    written.chain(notes).chain(more).any(|c| rows.contains(&c.row) || cols.contains(&c.col))
}

impl Room {
    /// A change of `by` went in: kept for undo, unless it changed nothing (a delete that left every note, for one).
    pub(super) fn keep_step(&mut self, by: String, change: &Change, moves: Moves, edits: Vec<(String, Edit)>, [before, after]: [&Arc<Workbook>; 2]) {
        if Arc::ptr_eq(before, after) {
            return;
        }
        let shifts = self.moved(change, moves, &edits, before, after);
        let (before, after) = (before.clone(), after.clone());
        self.history.push_back(Step { by, before, after, moves, edits: edits.into(), shifts, layout: self.layout.clone(), seq: self.seq });
        if self.history.len() > HISTORY {
            self.history.pop_front();
        }
    }

    fn moved(&mut self, change: &Change, moves: Moves, edits: &[(String, Edit)], before: &Workbook, after: &Workbook) -> Vec<(String, Arc<Shift>)> {
        let shifts = shifts(change, moves, edits, before, after);
        for (sheet, shift) in &shifts {
            self.layout.push(sheet, shift.clone());
        }
        shifts
    }

    /// Puts back by address what `step` did (`from` → `to`), with everything others did since left as it is.
    fn put_back(&self, step: &Step, from: &Workbook, to: &Workbook, now: &Workbook) -> Result<Workbook, &'static str> {
        let out = sync::undo_cells(from, to, now);
        if out.as_ref().is_err_and(|why| *why == sync::UNDO_LAYOUT) {
            return out;
        }
        let since = || self.history.iter().filter(|s| s.seq > step.seq && s.by != step.by);
        for (a, b) in from.sheets.iter().zip(&to.sheets).filter(|(a, b)| !Arc::ptr_eq(a, b)) {
            let touched = a.cells.diff(&b.cells);
            let moved = self.layout.since(&step.layout, &b.name).ok_or(sync::UNDO_MOVED)?;
            if touched.iter().any(|at| !moved.iter().all(|shift| shift.leaves(&b.name, *at))) {
                return Err(sync::UNDO_MOVED);
            }
            let sheet = |wb: &Workbook| wb.sheets.iter().find(|s| s.name == b.name).cloned();
            // Written since by somebody else, also when it holds the same again: it is theirs.
            let theirs = |s: &Step| {
                let (Some(was), Some(is)) = (sheet(&s.before), sheet(&s.after)) else { return false };
                !Arc::ptr_eq(&was, &is) && touched.iter().any(|c| !sync::same_cell(was.cells.get(*c), is.cells.get(*c)))
            };
            if since().any(theirs) {
                return Err(sync::UNDO_CHANGED);
            }
            let rearranged = step.shifts.iter().any(|(on, shift)| *on == b.name && shift.rearranges());
            if rearranged && sheet(now).is_none_or(|now| neighbours_changed(b, &now, &touched)) {
                return Err(sync::UNDO_MOVED);
            }
        }
        out
    }

    /// Undo of your own latest change. When it's also the file's latest change the whole file goes
    /// back; otherwise the cells it changed go back, as long as it changed only cells, they are still
    /// where they were and nobody has changed them since. Why not, when it isn't done: said once, the next
    /// undo is for the step before.
    pub(super) fn undo(&mut self, client: &str) -> Result<(), &'static str> {
        let me = self.clients.get(client).map(|c| c.undo_as.clone());
        let Some(k) = self.history.iter().rposition(|s| Some(&s.by) == me.as_ref()) else { return Err(sync::NOTHING_TO_UNDO) };
        let current = self.wb().ok_or(sync::NOTHING_TO_UNDO)?;
        let last = k + 1 == self.history.len();
        let Some(mut step) = self.history.remove(k) else { return Err(sync::NOTHING_TO_UNDO) };
        let whole = last && Arc::ptr_eq(&current, &step.after);
        if whole {
            sync::restore_workbook(&mut self.session, &step.before);
        } else {
            let back = self.put_back(&step, &step.before, &step.after, &current)?;
            sync::set_workbook_recalc(&mut self.session, back);
        }
        self.did(client, &mut step, whole, false, current);
        self.undone.push_back(step);
        if self.undone.len() > HISTORY {
            self.undone.pop_front();
        }
        Ok(())
    }

    /// Redo of what you undid, the same way round.
    pub(super) fn redo(&mut self, client: &str) -> Result<(), &'static str> {
        let me = self.clients.get(client).map(|c| c.undo_as.clone());
        let Some(k) = self.undone.iter().rposition(|s| Some(&s.by) == me.as_ref()) else { return Err(sync::NOTHING_TO_REDO) };
        let current = self.wb().ok_or(sync::NOTHING_TO_REDO)?;
        let Some(mut step) = self.undone.remove(k) else { return Err(sync::NOTHING_TO_REDO) };
        let whole = Arc::ptr_eq(&current, &step.before);
        if whole {
            sync::restore_workbook(&mut self.session, &step.after);
        } else {
            let again = self.put_back(&step, &step.after, &step.before, &current).map_err(|why| match why {
                sync::UNDO_CHANGED => sync::REDO_CHANGED,
                sync::UNDO_MOVED => sync::REDO_MOVED,
                _ => sync::REDO_LAYOUT,
            })?;
            sync::set_workbook_recalc(&mut self.session, again);
        }
        self.did(client, &mut step, whole, true, current);
        self.history.push_back(step);
        Ok(())
    }

    /// `step` was undone or done again (`redo`): everybody hears of it. `whole`: nothing else came in between.
    fn did(&mut self, client: &str, step: &mut Step, whole: bool, redo: bool, before: Arc<Workbook>) {
        for (sheet, shift) in &mut step.shifts {
            *shift = shift.back();
            self.layout.push(sheet, shift.clone());
        }
        let undid = Undid::new(client, step.moves == Moves::Cells, if whole { &step.edits } else { &[] }, redo);
        sync::keep_imports(&mut self.session, &before);
        self.send_change(before.clone(), client, Made::Undo, step.moves, Some(undid));
        (step.layout, step.seq) = (self.layout.clone(), self.seq);
        self.has_typed(client);
        self.look_for_imports(&before);
    }
}
