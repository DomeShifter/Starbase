//! Card 528: the cell being typed in while somebody else changes the sheet. It stays open where it
//! is as long as that is the same place. When it can't be told that it is, it is parked: typing goes
//! on, but Enter writes nothing and a box shows what was typed. Native, so that tests reach it.
//!
//! Parked is `sheet_uid` 0, which GridCraft never enters anywhere (`dropped_draft` hands it back).
//! A cell whose sheet is gone keeps its sheet's number, so the box can say which it was.
use gridcraft_engine::formula::adjust::Edit;
use gridcraft_engine::model::Workbook;
use gridcraft_ui_egui::SheetApp;
use gridcraft_ui_egui::editor::{EditState, sheet_order};
use starsheets_sync::{self as sync, Change};

pub const NOT_ENTERED: &str = "Not entered";

/// Something arrived from the server and is on screen. `shown`: the workbook before it; `change`
/// and `edits`: what it was, None and empty for the whole file again. Before `after_engine`, which
/// would throw the typing away when its sheet came as a new one.
pub fn arrived(app: &mut SheetApp, shown: Option<&Workbook>, change: Option<&Change>, edits: &[(String, Edit)]) {
    let (Some(e), Some(d), Some(shown)) = (app.editor.as_mut(), app.session.active(), shown) else { return };
    if e.doc != d.uid {
        return;
    }
    // `act` may have put it back on its sheet already: then by name.
    let named = || d.wb.sheet(e.sheet_in(&d.wb)?).and_then(|sh| shown.sheets.iter().position(|s| s.name == sh.name));
    let was = e.sheet_in(shown).or_else(named);
    let now = was.and_then(|i| e.sheet_in(&d.wb).or_else(|| same_sheet(shown, i, &d.wb)));
    let (Some(was), Some(i)) = (was.and_then(|i| shown.sheet(i)), now) else {
        // Its sheet is gone, or it was parked before: typing goes on, on the sheet in view.
        e.sheet = d.wb.active_sheet();
        e.sheet_order = sheet_order(&d.wb);
        return;
    };
    let Some(sheet) = d.wb.sheet(i) else { return };
    if sync::cell_still_there(was, sheet, e.cell, change, edits) {
        if e.sheet_uid != sheet.uid.get() {
            (e.sheet, e.sheet_uid, e.sheet_order) = (i, sheet.uid.get(), sheet_order(&d.wb));
        }
    } else {
        (e.sheet, e.sheet_uid) = (i, 0);
    }
}

/// Which sheet of `now` is sheet `i` of `shown`, come again as a new one: the new sheet with its
/// name or, renamed by the same change, the new one in its place. None: it was deleted.
fn same_sheet(shown: &Workbook, i: usize, now: &Workbook) -> Option<usize> {
    let name = &shown.sheet(i)?.name;
    let new = |j: &usize| now.sheet(*j).is_some_and(|sh| !shown.sheets.iter().any(|s| s.uid.get() == sh.uid.get()));
    let renamed = || now.sheets.len() == shown.sheets.len() && now.sheet(i).is_some_and(|sh| !shown.sheets.iter().any(|s| s.name == sh.name));
    now.sheets.iter().position(|sh| sh.name == *name).filter(new).or_else(|| Some(i).filter(|_| renamed()).filter(new))
}

/// What was typed in a cell that GridCraft could not enter anywhere: the box says so in our words.
pub fn say(app: &mut SheetApp) {
    if let Some(e) = app.dropped_draft.take() {
        app.message = words(&e).map(|text| (NOT_ENTERED.into(), text));
    }
}

/// For the cell being typed in, when Enter would not enter it: what `say` would show.
pub fn lost(app: &SheetApp) -> Option<String> {
    let (e, d) = (app.editor.as_ref()?, app.session.active()?);
    if e.doc == d.uid && e.sheet_in(&d.wb).is_none() { words(e) } else { None }
}

/// None: nothing was typed.
fn words(e: &EditState) -> Option<String> {
    if e.original.as_ref() == Some(&e.text) || e.text.is_empty() {
        return None;
    }
    let why =
        if e.sheet_uid == 0 { "Somebody changed the rows or columns while you were typing" } else { "The sheet was deleted while you were typing" };
    Some(format!("{why}, so this was not entered:\n\n{}", e.text))
}
