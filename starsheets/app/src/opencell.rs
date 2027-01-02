//! Card 528: the cell being typed in while somebody else changes the sheet. It stays open where it
//! is as long as that is the same place. When it can't be told that it is, it is parked: typing goes
//! on, but Enter writes nothing and a message shows what was typed. Native, so that tests reach it.
//! Card 533: a formula is also parked when what it points to moved, although its own cell did not, or when
//! that can't be told.
//! Card 706: the message waits in the bar, which takes no keys, and Enter goes on to the next cell.
//!
//! Parked is `sheet_uid` 0, which GridCraft never enters anywhere (`dropped_draft` hands it back).
//! A cell whose sheet is gone has another number: then a box says so, and Enter stays where it is,
//! because the sheet in view is not the one that was typed in.
use crate::messages::NOT_ENTERED;
use crate::place::{Step, Went, as_reference};
use gridcraft_engine::core::addr::letters_to_col;
use gridcraft_engine::formula::adjust::{Edit, adjust};
use gridcraft_engine::formula::lexer::{Tok, tokenize};
use gridcraft_engine::formula::{Expr, RefKind, Reference, SheetSel};
use gridcraft_engine::model::{Sheet, Workbook};
use gridcraft_engine::{DocState, Selection};
use gridcraft_ui_egui::SheetApp;
use gridcraft_ui_egui::editor::{EditState, formula_refs, sheet_order};
use starsheets_sync::queue::{Heard, Refusal};
use starsheets_sync::{self as sync, Change};
use std::sync::Arc;

/// Something arrived from the server and is on screen. `shown`: the workbook before it; `change`:
/// what it was, None for the whole file again; `heard`: what the queue made of it. Before
/// `after_engine`, which would throw the typing away when its sheet came as a new one. True: the active
/// cell is another one now than before, or that can't be told, so what is being composed for it (card 710)
/// goes nowhere.
pub fn arrived(app: &mut SheetApp, shown: Option<&Workbook>, change: Option<&Change>, heard: &Heard) -> bool {
    let Some(shown) = shown else { return false };
    let view = crate::place::follow(app, shown, change, heard);
    // None though something changed: the sheet in view was deleted.
    let lost = view.as_ref().map_or(heard.changed, |v| v.lost);
    let Some(d) = app.session.active() else { return lost };
    // The draft that "Heads up!" asks about goes with its cell too.
    for e in [app.editor.as_mut(), app.held_editor.as_mut()].into_iter().flatten().filter(|e| e.doc == d.uid) {
        follow(e, d, shown, change, heard, view.as_ref());
    }
    lost
}

/// The server refused a change of hers, which is undone now. True as in `arrived`: rows, columns or cells went back, and
/// nobody says how.
pub fn refused(undone: &Refusal) -> bool {
    undone.draft == Some(true)
}

fn follow(e: &mut EditState, d: &DocState, shown: &Workbook, change: Option<&Change>, heard: &Heard, view: Option<&Went>) {
    if e.sheet_uid == 0 {
        // Parked before: its own sheet stays in view after Enter, wherever that sheet is now.
        match sync::same_sheet(shown, e.sheet, &d.wb) {
            Some(i) => {
                go_along(e, &Step::new(&shown.sheets[e.sheet], &d.wb.sheets[i], change, heard), view.filter(|v| v.sheet == e.sheet));
                (e.sheet, e.sheet_order) = (i, sheet_order(&d.wb));
            }
            None => (e.sheet, e.sheet_uid, e.sheet_order) = (d.wb.active_sheet(), GONE, sheet_order(&d.wb)),
        }
        return;
    }
    // `act` may have put it back on its sheet already: then by name.
    let named = || d.wb.sheet(e.sheet_in(&d.wb)?).and_then(|sh| shown.sheets.iter().position(|s| s.name == sh.name));
    let was = e.sheet_in(shown).or_else(named);
    let now = was.and_then(|i| e.sheet_in(&d.wb).or_else(|| sync::same_sheet(shown, i, &d.wb)));
    let (Some(was_at), Some(i)) = (was, now) else {
        // Its sheet is gone: typing goes on, on the sheet in view.
        e.sheet = d.wb.active_sheet();
        e.sheet_order = sheet_order(&d.wb);
        return;
    };
    let (Some(was), Some(sheet)) = (shown.sheets.get(was_at), d.wb.sheets.get(i)) else { return };
    let (before, after) = by_others(heard, was, sheet);
    let (before, after) = (before.as_ref().unwrap_or(was), after.as_ref().unwrap_or(sheet));
    let same_place = sync::cell_still_there(before, after, e.cell, change, heard);
    let elsewhere = || match sync::moves_known(change, heard) {
        true => points_elsewhere(e, &was.name, &heard.edits),
        false => {
            // As in `by_others`: without a value of our own that turned out not to be in the file.
            let (a, b) = heard.server.as_ref().map_or((shown, &*d.wb), |(a, b)| (&**a, &**b));
            points_to(e).iter().any(|(on, _)| on.as_ref().map_or(!sync::same_entries(before, after), |name| sheet_changed(a, b, name)))
        }
    };
    if same_place && !elsewhere() {
        if e.sheet_uid != sheet.uid.get() {
            (e.sheet, e.sheet_uid, e.sheet_order) = (i, sheet.uid.get(), sheet_order(&d.wb));
        }
    } else {
        go_along(e, &Step::new(was, sheet, change, heard), view.filter(|v| v.sheet == was_at));
        (e.sheet, e.sheet_uid, e.sheet_order) = (i, 0, sheet_order(&d.wb));
    }
}

/// A parked cell goes where its row and column went, with the selection when it is there (`view`), so
/// that Enter goes on from there and the message names the place as it is now.
fn go_along(e: &mut EditState, step: &Step, view: Option<&Went>) {
    let to = match view.filter(|v| v.from == e.cell) {
        Some(v) => Some((v.to, v.out)),
        None => step.moved(&Selection::at(e.cell), e.taken_out).map(|(sel, out)| (sel.active, out)),
    };
    (e.cell, e.taken_out) = to.unwrap_or((e.cell, e.taken_out));
}

/// The number of a parked cell whose sheet was deleted after that: no sheet has it.
pub const GONE: u64 = u64::MAX;

/// Joined again: the sheet `was`, now `sheet`, as others changed it, without a value of our own
/// that turned out not to be in the file. Both or neither.
pub fn by_others(heard: &Heard, was: &Sheet, sheet: &Sheet) -> (Option<Arc<Sheet>>, Option<Arc<Sheet>>) {
    let named = |wb: &Workbook, name: &str| wb.sheets.iter().find(|s| s.name == name).cloned();
    heard.server.as_ref().and_then(|(a, b)| named(a, &was.name).zip(named(b, &sheet.name))).unzip()
}

/// Whether an entered formula with this text, in a cell of `sheet`, would read otherwise after
/// `edits`.
fn points_elsewhere(e: &EditState, sheet: &str, edits: &[(String, Edit)]) -> bool {
    points_to(e).into_iter().any(|(on, kind)| {
        let was = Expr::Ref(Reference { sheet: SheetSel::Current, kind });
        edits.iter().fold(was.clone(), |now, (target, edit)| adjust(now, on.as_deref().unwrap_or(sheet), target, edit)) != was
    })
}

/// What a formula being typed points to: the sheet it names, None for its own, and the cells.
fn points_to(e: &EditState) -> Vec<(Option<String>, RefKind)> {
    if !e.is_formula() {
        return Vec::new();
    }
    let text = readable(&e.text);
    let mut all = Vec::new();
    for (_, end, r, on, _) in formula_refs(text) {
        // Of `C2:E`, `formula_refs` gives only C2.
        let down_to = open_column(&text[end..]).map(|c| RefKind::Cols(c.min(r.start.col), false, c.max(r.start.col), false));
        all.extend([Some(as_reference(r)), down_to].into_iter().flatten().map(|kind| (on.clone(), kind)));
    }
    all
}

/// Whether anything entered on the sheet called `name` is another now, or the sheet is gone.
fn sheet_changed(was: &Workbook, now: &Workbook, name: &str) -> bool {
    let named = was.sheets.iter().position(|s| s.name.to_lowercase() == name.to_lowercase());
    named.is_some_and(|i| sync::same_sheet(was, i, now).is_none_or(|to| !sync::same_entries(&was.sheets[i], &now.sheets[to])))
}

/// The column in the `:E` that follows a cell: from there down to the end of the sheet.
fn open_column(rest: &str) -> Option<u32> {
    let toks = tokenize(rest).ok()?;
    let mut toks = toks.iter().map(|t| &t.tok).filter(|t| **t != Tok::Space);
    match (toks.next()?, toks.next()?) {
        (Tok::Colon, Tok::Word(w)) => letters_to_col(w.trim_start_matches('$')),
        _ => None,
    }
}

/// A half-typed formula up to a quote that is still open: `formula_refs` finds nothing in a text
/// with one.
fn readable(mut text: &str) -> &str {
    while let Err(e) = tokenize(text) {
        let last = text.char_indices().next_back().map_or(0, |(i, _)| i);
        text = text.get(..e.pos.min(last)).unwrap_or("");
    }
    text
}

/// What was typed in a cell that GridCraft could not enter anywhere: said in our words, not its own.
/// In the bar when the cell may have moved: typing goes on below it. In a box when the sheet was
/// deleted: another one is in view, where nothing may be typed unseen.
pub fn say(app: &mut SheetApp) {
    let Some(e) = app.dropped_draft.take() else { return };
    // GridCraft's own words about it go; another box that waits stays.
    drop(app.message.take_if(|(title, _)| title == "GridCraft"));
    match words(&e) {
        Some(text) if e.sheet_uid == 0 => {
            // On another sheet than the one in view, with that one's name.
            let elsewhere = app.session.active().filter(|d| d.wb.active_sheet() != e.sheet).and_then(|d| d.wb.sheet(e.sheet));
            let place = elsewhere.map_or_else(|| e.cell.a1(), |sh| format!("{} on {}", e.cell.a1(), sh.name));
            crate::arrived::say(app, NOT_ENTERED, text, Some(place));
        }
        Some(text) => app.message = Some((NOT_ENTERED.into(), text)),
        None => {}
    }
}

/// For the cell being typed in, when Enter would not enter it: what `say` would show.
pub fn lost(app: &SheetApp) -> Option<String> {
    let (e, d) = (app.editor.as_ref()?, app.session.active()?);
    if e.doc == d.uid && e.sheet_in(&d.wb).is_none() { words(e) } else { None }
}

/// From now on this person may only view the spreadsheet: Enter would say so and drop what was being typed. The cell
/// is closed, and the bar has the words.
pub fn view_only(app: &mut SheetApp) {
    let Some(doc) = app.session.active().map(|d| d.uid) else { return };
    let open = [app.editor.take_if(|e| e.doc == doc), app.held_editor.take_if(|e| e.doc == doc)];
    for e in open.into_iter().flatten().filter(typed) {
        let text = format!("This spreadsheet became view only while you were typing, so this was not entered:\n\n{}", e.text);
        crate::arrived::say(app, NOT_ENTERED, text, Some(e.cell.a1()));
    }
}

fn typed(e: &EditState) -> bool {
    e.original.as_ref() != Some(&e.text) && !e.text.is_empty()
}

/// A word was being composed for a cell (card 710) that is another one now, so the page entered it nowhere: the bar has it,
/// as after a cell that was open. `place`: the page's `__ssPlace` when it began, the file first.
pub fn composed(app: &SheetApp, place: &str, text: &str) {
    let here = app.session.active().map(|d| d.uid.to_string());
    if here.is_some() && here.as_deref() == place.split(' ').next() {
        crate::arrived::say(app, NOT_ENTERED, not_entered(GONE_OR_COVERED, text), None);
    }
}

/// Also when her sheet was deleted, or a dialog, Drive, a print preview or the version history came over the cells.
const GONE_OR_COVERED: &str = "Your cell changed or something came over it while you were typing";
const MOVED: &str = "Somebody may have changed the rows or columns while you were typing";

fn not_entered(why: &str, text: &str) -> String {
    format!("{why}, so this was not entered:\n\n{text}")
}

/// None: nothing was typed.
fn words(e: &EditState) -> Option<String> {
    if !typed(e) {
        return None;
    }
    let why = if e.sheet_uid == 0 { MOVED } else { "The sheet was deleted while you were typing" };
    Some(not_entered(why, &e.text))
}
