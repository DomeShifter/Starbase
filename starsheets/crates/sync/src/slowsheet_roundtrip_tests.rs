//! Card 328 slice 2b-1: the slow workbook (`slowsheet::shape`: A1:AJ.. of formatting-only cells,
//! made up, never James's data) opened the way the app opens a file, saved and opened again:
//! every cell's value and style (the style itself, not its number in the file's table), every
//! row and column style, and the count of what was compared, before = after. This is the check
//! that a change to how the cell store keeps formatting-only cells (slice 2b-2 on) cannot drop a
//! style or move it one cell along without a test going red. It passes on today's store.
//!
//! The made-up sheet is made harder than the real shape on purpose: a few other styles at
//! single cells, a value with a style, cells beyond the block, a row style and a column style,
//! so a style lost at a block's edge or shifted by one cell shows.
//! The full-size sheet (1,822,000 cells) is `#[ignore]`d: run it in release by hand.

use std::sync::Arc;

use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, Value};
use gridcraft_engine::model::style::Style;
use gridcraft_engine::model::{Cell, LineInfo, StyleId, Workbook};
use serde_json::json;

use crate::slowsheet::{meter, shape};

/// What a person sees of a workbook: per sheet, every stored cell (position, value, the style
/// itself), and every row and column that has a style of its own.
#[derive(Debug, PartialEq)]
struct Seen {
    sheets: Vec<SheetSeen>,
}

#[derive(Debug, PartialEq)]
struct SheetSeen {
    name: String,
    cells: Vec<((u32, u32), Value, Style)>,
    row_styles: Vec<(u32, Style)>,
    col_styles: Vec<(u32, Style)>,
}

fn see(wb: &Workbook) -> Seen {
    let line = |lines: &std::collections::BTreeMap<u32, LineInfo>| -> Vec<(u32, Style)> {
        lines.iter().filter_map(|(i, l)| l.style.map(|s| (*i, wb.styles.get(s).clone()))).collect()
    };
    let sheets = wb
        .sheets
        .iter()
        .map(|sh| SheetSeen {
            name: sh.name.clone(),
            cells: sh.cells.iter().map(|(p, c)| ((p.row, p.col), c.value.clone(), wb.styles.get(c.style).clone())).collect(),
            row_styles: line(&sh.rows),
            col_styles: line(&sh.cols),
        })
        .collect();
    Seen { sheets }
}

fn count(s: &Seen) -> usize {
    s.sheets.iter().map(|sh| sh.cells.len()).sum()
}

/// The slow sheet plus the harder parts. Returns the workbook and how many cells it holds.
fn workbook(rows: u32, data_rows: u32) -> (Workbook, usize) {
    let mut wb = shape(rows, data_rows);
    let red = wb.styles.derive(StyleId::default(), |s| s.font.italic = true);
    let big = wb.styles.derive(StyleId::default(), |s| {
        s.font.size = 14.0;
        s.font.bold = true;
    });
    let row_style = wb.styles.derive(StyleId::default(), |s| s.font.name = "Courier New".into());
    let col_style = wb.styles.derive(StyleId::default(), |s| s.font.size = 7.0);
    let sh = Arc::make_mut(&mut wb.sheets[0]);
    // Single cells of other styles inside the block, at its edges and in the middle.
    for (r, c, st) in [(1, 0, red), (1, 35, red), (rows - 1, 0, big), (rows - 1, 35, big), (rows / 2, 17, red), (63, 5, big), (64, 5, red)] {
        sh.cells.set(CellRef::new(r, c), Cell { style: st, ..Cell::default() });
    }
    // A value with a style, and cells outside the block (right of it, and far below).
    sh.cells.set(CellRef::new(2, 3), Cell::styled(Value::Number(42.0), big));
    sh.cells.set(CellRef::new(3, 36), Cell { style: red, ..Cell::default() });
    sh.cells.set(CellRef::new(5, 40), Cell::styled(Value::from("beyond"), big));
    sh.cells.set(CellRef::new(rows + 10, 2), Cell { style: red, ..Cell::default() });
    sh.rows.insert(3, LineInfo { style: Some(row_style), ..LineInfo::default() });
    sh.cols.insert(40, LineInfo { style: Some(col_style), ..LineInfo::default() });
    let n = meter(&wb).entries;
    (wb, n)
}

/// What `workbook` holds: the block of 36 columns, the data sheet, and the 3 cells it adds
/// outside the block (the other edits restyle cells the block already holds).
fn cells_made(rows: u32, data_rows: u32) -> usize {
    rows as usize * 36 + data_rows as usize + 3
}

/// Opens `bytes` as the app does on a file reply: the engine's open command, then the host recalc.
fn open(name: &str, bytes: &[u8]) -> Workbook {
    let mut s = Session::new();
    s.new_workbook();
    let b64 = gridcraft_engine::io::base64_encode(bytes);
    s.execute("file.open", json!({ "name": name, "base64": b64 })).expect("the file opens");
    crate::from_host_recalc(&mut s);
    Workbook::clone(&s.active().expect("a document is open").wb)
}

/// before = after, for the slow workbook of `rows` rows and `data_rows` numbers; returns the
/// number of cells compared in each of the two round trips.
fn roundtrip(rows: u32, data_rows: u32) -> usize {
    let (made, expect) = workbook(rows, data_rows);
    assert_eq!(expect, cells_made(rows, data_rows), "the meter counts every cell made");
    let before = see(&made);
    assert_eq!(count(&before), expect, "the snapshot holds every cell the meter counts");
    assert!(before.sheets[0].row_styles.len() == 1 && before.sheets[0].col_styles.len() == 1, "the row and column style are in the snapshot");

    // The file as a person's browser first gets it, opened, saved again, opened again.
    let bytes = gridcraft_engine::io::save_bytes(&made, "slow.xlsx").expect("saves");
    let first = open("slow.xlsx", &bytes);
    let opened = see(&first);
    assert_eq!(count(&opened), expect, "opening kept every cell");
    assert_eq!(opened, before, "open: every cell's value and style, and the row and column styles, as saved");

    let again = gridcraft_engine::io::save_bytes(&first, "slow.xlsx").expect("saves again");
    let second = open("slow.xlsx", &again);
    let reopened = see(&second);
    assert_eq!(count(&reopened), expect, "the second round trip kept every cell");
    assert_eq!(reopened, before, "save and reopen: every cell's value and style");
    assert_eq!(bytes, again, "saving what was opened writes the same bytes");
    count(&before) + count(&reopened)
}

#[test]
fn slow_workbook_keeps_every_cell_and_style_through_save_and_reopen() {
    let compared = roundtrip(2_000, 300);
    assert_eq!(compared, 2 * cells_made(2_000, 300), "both round trips compared every cell");
}

/// A style lost or moved is seen by the comparison: the same snapshot with one cell's style
/// changed, or one cell moved a column along, is not equal. (The comparison itself, tried on a
/// known change, so a blind comparison cannot pass the tests above.)
#[test]
fn the_comparison_sees_a_dropped_or_shifted_style() {
    let (wb, _) = workbook(200, 10);
    let want = see(&wb);
    let mut dropped = see(&wb);
    dropped.sheets[0].cells[500].2 = wb.styles.get(StyleId::default()).clone();
    assert_ne!(dropped, want, "a cell that lost its style");
    let mut moved = see(&wb);
    // A2 and B2 hold different styles: swap them.
    let i = moved.sheets[0].cells.iter().position(|(p, ..)| *p == (1, 0)).expect("A2 is stored");
    let j = moved.sheets[0].cells.iter().position(|(p, ..)| *p == (1, 1)).expect("B2 is stored");
    let (x, y) = (moved.sheets[0].cells[i].2.clone(), moved.sheets[0].cells[j].2.clone());
    moved.sheets[0].cells[i].2 = y;
    moved.sheets[0].cells[j].2 = x;
    assert_ne!(moved, want, "a style one cell along");
    assert_eq!(see(&wb), want, "and the snapshot of the same workbook is equal");
}

#[test]
#[ignore = "full size (1,822,000 cells): run by hand in release"]
fn slow_workbook_full_size_round_trip() {
    let compared = roundtrip(50_500, 4_000);
    assert!(compared > 3_600_000, "compared {compared} cells");
}
