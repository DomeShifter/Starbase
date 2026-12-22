//! Which workbook something was worked out from: the one rule for "has this spreadsheet changed
//! since?" (cards 350 and 410), used by the quick sum, Smart Fill, the pivot table editor and the
//! web font loader.

use std::sync::{Arc, Weak};

use gridcraft_engine::DocState;
use gridcraft_engine::model::Workbook;

/// A workbook as it was when something was worked out from it.
///
/// The workbook's address stands for its contents. Every change goes through `Arc::make_mut` or
/// puts a new `Arc` in place, and while this `Weak` is alive `make_mut` can't edit in place (it
/// moves the workbook to a new address) and the old address can't be reused. So the same address
/// means the same contents, also after what the engine's `revision` misses: Calculate now, filter
/// views, someone else's paste or import, and undo and redo in a live file. Only the open sheet
/// changes in place: whoever depends on it, or on the selection, keeps that beside the mark.
/// Never keep an `Arc` here: with a second one, each change would copy the workbook.
pub struct WorkbookMark {
    at: Weak<Workbook>,
    doc: u64,
}

impl WorkbookMark {
    pub fn of(d: &DocState) -> WorkbookMark {
        WorkbookMark { at: Arc::downgrade(&d.wb), doc: d.uid }
    }

    /// Whether `d` is the same file with the same contents as when the mark was made.
    pub fn matches(&self, d: &DocState) -> bool {
        self.at.as_ptr() == Arc::as_ptr(&d.wb) && self.doc == d.uid
    }
}

#[cfg(test)]
#[path = "workbookmark_tests.rs"]
mod tests;
