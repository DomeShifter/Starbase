//! Card 328 (a big sheet with many formatting-only cells opens slowly): the slow sheet's shape,
//! made up (never James's data), and a meter of what the cell store holds. Tests and the open
//! profile (app `slowsheet_profile_tests`) use both, so a change to how the store keeps
//! formatting-only cells can be measured against the same sheet before and after.

use std::sync::Arc;

use gridcraft_engine::core::{CellRef, Value};
use gridcraft_engine::model::store::CellStore;
use gridcraft_engine::model::{Cell, LineInfo, Sheet, StyleId, Workbook};

/// The slow sheet's shape: `Big` with A1:AJ`rows` formatting-only cells (row 1 one style, the
/// rest another), columns with widths only and no row or column styles; after it a small `Data`
/// sheet with `data_rows` numbers in column A.
pub fn shape(rows: u32, data_rows: u32) -> Workbook {
    let mut wb = Workbook::new();
    let head = wb.styles.derive(StyleId::default(), |s| s.font.bold = true);
    let body = wb.styles.derive(StyleId::default(), |s| {
        s.font.size = 9.0;
        s.font.name = "Arial".into();
    });
    let mut big = Sheet::new("Big");
    for r in 0..rows {
        for c in 0..36 {
            big.cells.set(CellRef::new(r, c), Cell { style: if r == 0 { head } else { body }, ..Cell::default() });
        }
    }
    for c in 0..36 {
        big.cols.insert(c, LineInfo { size: Some(100.0), custom: true, ..LineInfo::default() });
    }
    // First, so it is the sheet a session opens on.
    wb.sheets.insert(0, Arc::new(big));
    let data = Arc::make_mut(&mut wb.sheets[1]);
    data.name = "Data".into();
    for r in 0..data_rows {
        data.cells.set(CellRef::new(r, 0), Cell { value: Value::Number(f64::from(r)), ..Cell::default() });
    }
    wb
}

/// What the cell stores of a workbook hold, summed over its sheets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meter {
    /// Stored entries (`CellStore::len`).
    pub entries: usize,
    /// Entries with a style and no content (no value, formula or Python code).
    pub formatting_only: usize,
    /// The store's own estimate of its heap bytes: everything it holds, counted as an undo
    /// snapshot that shares nothing (`CellStore::retained_bytes_against` an empty store).
    pub bytes: usize,
}

pub fn meter(wb: &Workbook) -> Meter {
    let empty = CellStore::new();
    let mut m = Meter::default();
    for sh in &wb.sheets {
        m.entries += sh.cells.len();
        m.formatting_only += sh.cells.iter().filter(|(_, c)| !c.has_content()).count();
        m.bytes = m.bytes.saturating_add(sh.cells.retained_bytes_against(&empty));
    }
    m
}
