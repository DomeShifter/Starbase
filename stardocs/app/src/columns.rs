//! Card 623: Format › Columns: One, Two, Three with a tick at the present one. The row used to run the
//! engine's command without a number, which means one column: nothing to see in most documents, and in
//! one that has columns it took them away.

use serde_json::{Value, json};
use wordcraft_doc::StoryRef;
use wordcraft_doc::section::Columns;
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

/// The columns of every section the selection is in.
fn selected(app: &WordApp) -> Vec<Columns> {
    let s = &app.session;
    let (a, b) = s.sel.ordered();
    if a.story != StoryRef::Body || b.story != StoryRef::Body {
        return vec![wordcraft_engine::cmd::page::sect(s).columns];
    }
    let at = |p: &wordcraft_doc::Pos| s.doc.section_index_of(p.path.0.first().copied().unwrap_or(0) as usize);
    let (first, last) = (at(&a), at(&b));
    s.doc.sections().into_iter().skip(first).take(last - first + 1).map(|(_, x)| x.columns.clone()).collect()
}

fn equal(c: &Columns) -> bool {
    c.widths.first().is_none_or(|f| c.widths.iter().all(|w| (w.0 - f.0).abs() < 0.5))
}

/// Whether everything selected stands in `count` columns of the same width.
pub fn is_on(app: &WordApp, count: u32) -> bool {
    selected(app).iter().all(|c| c.count.max(1) == count && (count == 1 || equal(c)))
}

/// What a pick runs `layout.columns` with; `None` when the text stands so already (nothing to undo).
/// The gap and the line between columns stay as they are.
pub fn pick(app: &WordApp, count: u32) -> Option<Value> {
    if is_on(app, count) {
        return None;
    }
    let now = wordcraft_engine::cmd::page::sect(&app.session).columns;
    Some(if count > 1 && now.count > 1 {
        json!({ "count": count, "space": now.widths.first().map_or(now.space, |w| w.1), "separator": now.separator })
    } else {
        json!({ "count": count })
    })
}
