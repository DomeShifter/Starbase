//! Card 623: Format › Columns: One, Two, Three with a tick at the present one. The row used to run the
//! engine's command without a number, which means one column: nothing to see in most documents, and in
//! one that has columns it took them away.

use serde_json::{Value, json};
use wordcraft_engine::cmd::page::columns;
use wordcraft_ui_egui::WordApp;

/// The menu command `stardocs.columns1` to `3` as its number of columns.
pub fn count_of(id: &str) -> Option<u32> {
    match id {
        "stardocs.columns1" => Some(1),
        "stardocs.columns2" => Some(2),
        "stardocs.columns3" => Some(3),
        _ => None,
    }
}

/// Whether everything selected stands in `count` columns of the same width.
pub fn is_on(app: &WordApp, count: u32) -> bool {
    let doc = &app.session.doc;
    let here = columns::touched(&app.session);
    doc.sections().iter().enumerate().filter(|(i, _)| here.contains(i)).all(|(_, (_, x))| {
        let c = &x.columns;
        c.count.max(1) == count && (count == 1 || columns::is_even(c))
    })
}

/// What a pick runs `layout.columns` with; `None` when the text stands so already (nothing to undo).
/// Each section keeps its own gap and line between the columns.
pub fn pick(app: &WordApp, count: u32) -> Option<Value> {
    (!is_on(app, count)).then(|| json!({ "patch": { "count": count } }))
}
