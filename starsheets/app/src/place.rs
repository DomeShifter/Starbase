//! Card 706: where a person's place went when somebody else changed the sheet. A selection is a place
//! in the table, not an address: it goes along with its rows and columns, so that what is typed next is
//! not written over another row. It moves only by edits that are known: rows put in and taken out, from the
//! engine's own log or from the server's word about an undo. When only the sheet before and after are known (a
//! lost connection, a sort), nothing moves, and unless it is certain that nothing moved there
//! (`sync::nothing_moved`) the person is told to look. Cells that somebody cut or dragged away go without her.
use std::sync::Arc;

use gridcraft_engine::Selection;
use gridcraft_engine::core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};
use gridcraft_engine::formula::adjust::{Axis, Edit, adjust};
use gridcraft_engine::formula::{Anchor, Expr, RefKind, Reference, SheetSel};
use gridcraft_engine::model::{Sheet, Workbook};
use gridcraft_ui_egui::SheetApp;
use starsheets_sync::queue::Heard;
use starsheets_sync::{self as sync, Change};

/// The row, the column of the active cell was taken out: it is in the one that took its place.
pub type TakenOut = (bool, bool);

const DELETED: &str = "The sheet was deleted";
const CHECK: &str = "Check where you are";
const LOOK: &str = "Somebody may have changed the rows or columns, and it can't be told where your place is now. Look where you are before you type.";
const TAKEN: &str = "Somebody deleted the row, column or cells you were in. Look where you are before you type.";

/// Where the active cell of the sheet in view went.
pub struct Went {
    /// That sheet, as it was numbered before.
    pub sheet: usize,
    pub from: CellRef,
    pub to: CellRef,
    pub out: TakenOut,
    /// Another cell is there now, or that can't be told: a word half composed for the old one isn't for it (card 710).
    pub lost: bool,
}

/// Something arrived and is on screen (as in `opencell::arrived`): the selection goes along, here and as
/// remembered for the other sheets, and so does a run of Tabs.
pub fn follow(app: &mut SheetApp, shown: &Workbook, change: Option<&Change>, heard: &Heard) -> Option<Went> {
    let open = app.editor.as_ref().or(app.held_editor.as_ref());
    if !heard.changed {
        return None;
    }
    let (typing, sheet_gone) = (open.is_some(), open.is_some_and(|e| e.sheet_uid == crate::opencell::GONE));
    // Her own Undo may take her along, but she knows what she did.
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
    let lost = step.lost(from, moved.as_ref().map(|(to, _)| to.active));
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
        return Some(Went { sheet, from, to: from, out, lost: true });
    };
    let at = to.active;
    d.selection = to;
    if let Some((doc, _, col, _)) = run {
        app.tab_run = Some((doc, view, start.map_or(col, |(s, _)| s.active.col), at));
    }
    if !stays {
        let_go(app);
    }
    if taken && !quiet {
        crate::arrived::say(app, CHECK, TAKEN.into(), Some(at.a1()));
    }
    Some(Went { sheet, from, to: at, out, lost })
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
    /// Every row and column is where it was, whatever became of the cells: also when some were dragged elsewhere.
    stays: bool,
    /// The command, when it may have dragged or cut cells away: `edits` doesn't say which.
    carried: Option<&'a str>,
    /// Empty, unless `stays`: not known.
    edits: &'a [(String, Edit)],
}

impl<'a> Step<'a> {
    /// `was`, `now`: the sheet on screen before and after; `change`, `heard`: as in `opencell::arrived`.
    pub fn new(was: &Arc<Sheet>, now: &Arc<Sheet>, change: Option<&'a Change>, heard: &'a Heard) -> Step<'a> {
        let (before, after) = crate::opencell::by_others(heard, was, now);
        // While a row change of her own waits, the edits count in the server's rows, not in hers.
        let edits = if heard.own_waits { &[][..] } else { &heard.edits[..] };
        let stays = heard.stays || change.is_some_and(|c| !sync::could_move(c) || sync::command(c) == "range.move");
        let carried = change.map(sync::command).filter(|id| matches!(*id, "range.move" | "edit.paste" | "edit.pasteSpecial"));
        let (was, now, shown) = (before.unwrap_or_else(|| was.clone()), after.unwrap_or_else(|| now.clone()), now.clone());
        Step { was, now, shown, stays: stays && !heard.own_waits, carried, edits }
    }

    /// Where `sel` is now; `out`: what is known of its active cell from before. None: it can't be told.
    pub fn moved(&self, sel: &Selection, mut out: TakenOut) -> Option<(Selection, TakenOut)> {
        if self.edits.is_empty() && !self.stays && !self.certain(sel) {
            return None;
        }
        let mut to = sel.clone();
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

    /// Whether the cell `at` was taken out, dragged away or covered: it isn't where its row and column went, or the active
    /// cell `to` isn't (a merge that begins at another cell was laid over it; None: it can't be told).
    fn lost(&self, at: CellRef, to: Option<CellRef>) -> bool {
        let along = self.known().fold(at, |at, edit| cell_after(at, edit).0);
        let holds = |sheet: &Sheet| sheet.cells.get(at).map(|c| c.input_text()).unwrap_or_default();
        let (before, after) = (holds(&self.was), holds(&self.now));
        // A paste over her cell is as a value typed there: hers goes on top. Emptied by one, it was cut.
        let away = self.carried.is_some_and(|id| before != after && (id == "range.move" || after.is_empty()));
        away || to != Some(along) || sync::follow(at, &self.was.name, self.edits) != Some(along)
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

    /// Whether it is certain that nothing moved at any corner of the selection.
    fn certain(&self, sel: &Selection) -> bool {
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
        // Each one is looked up in the whole sheet: not for a great many areas.
        const MANY: usize = 16;
        Arc::ptr_eq(&self.was, &self.now) || (corners.len() <= MANY && corners.iter().all(|c| sync::nothing_moved(&self.was, &self.now, *c)))
    }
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
