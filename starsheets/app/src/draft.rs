//! The words of a cell that was being typed in when the page loaded itself again (live.rs), kept in this
//! tab's own store. A kept draft belongs to the person who typed it (card 647): the key names their
//! account by its id. Only that person's page reads, writes or removes it. No browser here, so that tests
//! reach it.

use gridcraft_engine::core::CellRef;
use gridcraft_ui_egui::SheetApp;
use serde_json::{Value as Json, json};
pub use starbase_design::unsent::{Owner, Store, owner};

/// An account's id and a file's id have no slash.
fn key(owner: &Owner, file: &str) -> String {
    match owner {
        Owner::Account(id) => format!("starsheets_draft/account/{id}/{file}"),
        Owner::NoAccounts => format!("starsheets_draft/none/{file}"),
    }
}

/// False: there was no room for it.
pub fn keep(store: &dyn Store, owner: &Owner, file: &str, draft: &Json) -> bool {
    store.set(&key(owner, file), &draft.to_string())
}

/// The kept words, left where they are: the file can't be opened.
pub fn words(store: &dyn Store, owner: &Owner, file: &str) -> Option<String> {
    let v = read(store, owner, file)?;
    v["lost"].as_str().or(v["text"].as_str()).filter(|t| !t.is_empty()).map(str::to_string)
}

/// The kept draft, once: the file is on the page and takes it with `open`. It goes from the store only
/// after that, and stays there when `open` says that it could not.
pub fn give_back(store: &dyn Store, owner: &Owner, file: &str, open: impl FnOnce(&Json) -> bool) {
    if read(store, owner, file).is_some_and(|v| open(&v)) {
        store.remove(&key(owner, file));
    }
}

/// Keeps the cell being typed in (sheet, cell, text) across a reload (the page reloads when Sheets itself
/// was updated). False: it could not be kept, it isn't known whose it is, or an earlier draft still waits
/// for its cell: there is one place for a file, and what waits there is not replaced.
pub fn keep_cell(store: &dyn Store, owner: Option<&Owner>, file: &str, app: &SheetApp) -> bool {
    let Some(e) = app.editor.as_ref() else { return true };
    let Some(owner) = owner else { return false };
    let v = json!({ "sheet": e.sheet, "row": e.cell.row, "col": e.cell.col, "text": e.text, "lost": crate::opencell::lost(app) });
    let waits = words(store, owner, file).is_some() && read(store, owner, file).as_ref() != Some(&v);
    !waits && keep(store, owner, file, &v)
}

/// The file is on the page: opens the kept cell again with its text. What comes back is for a box: words
/// that could not be entered anywhere. While a cell is being typed in, or a box is open that may hold
/// typed words, nothing happens: the draft stays kept.
pub fn restore(store: &dyn Store, owner: &Owner, file: &str, app: &mut SheetApp) -> Option<String> {
    if app.editor.is_some() || app.dropped_draft.is_some() || app.message.is_some() {
        return None;
    }
    let mut lost = None;
    give_back(store, owner, file, |v| {
        lost = v["lost"].as_str().map(str::to_string);
        lost.is_some() || open(app, v)
    });
    lost
}

/// False: its own cell did not open with its text (it is locked, merged into another, or its sheet is gone).
fn open(app: &mut SheetApp, v: &Json) -> bool {
    let (sheet, row, col) = (v["sheet"].as_u64().unwrap_or(0), v["row"].as_u64().unwrap_or(0), v["col"].as_u64().unwrap_or(0));
    let (sheet, cell, text) = (sheet as usize, CellRef { row: row as u32, col: col as u32 }, v["text"].as_str().unwrap_or(""));
    let own = |app: &SheetApp| {
        let sh = app.session.active()?.wb.sheet(sheet)?;
        Some(sh.merge_at(cell).is_none_or(|m| m.start == cell))
    };
    if own(app) != Some(true) {
        return false;
    }
    let _ = app.run("sheet.activate", json!({ "sheet": sheet }));
    if app.session.active().is_none_or(|d| d.wb.active_sheet() != sheet) {
        return false;
    }
    let _ = app.run("selection.set", json!({ "range": cell.to_string() }));
    app.begin_edit(Some(text.to_string()), false);
    app.editor.as_ref().is_some_and(|e| e.sheet == sheet && e.cell == cell && e.text == text)
}

fn read(store: &dyn Store, owner: &Owner, file: &str) -> Option<Json> {
    serde_json::from_str(&store.get(&key(owner, file))?).ok()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "draft_tests.rs"]
mod tests;
