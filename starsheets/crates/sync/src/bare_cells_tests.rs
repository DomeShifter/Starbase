//! Slow sheet F3: the xlsx reader's fast path for plain formatting-only cells (GridCraft fork
//! StarSheets 0138) against the full element path it replaces (`read_xlsx_reference`).
//! Every workbook here is read both ways and must give the same cells (value, formula, style,
//! every field), the same workbook and warnings, byte-identical saves, and the same results for
//! the features James named, run on a big formatted area. Synthetic files only: the slow sheet's
//! SHAPE (A1:AJ.. formatting-only cells, one style, widths-only columns, no row or column
//! styles), never its data.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, RangeRef, Value};
use gridcraft_engine::model::{Cell, LineInfo, Sheet, StyleId, Workbook};
use serde_json::json;

use crate::set_workbook_recalc;

fn read(bytes: &[u8], fast: bool) -> (Workbook, Vec<String>) {
    let known = &gridcraft_engine::calc::is_known_function as &dyn Fn(&str) -> bool;
    let opts = (gridcraft_engine::io::XLSX_FUNCTIONS, known);
    let (wb, report) =
        if fast { gridcraft_xlsx::read_xlsx_with(bytes, opts) } else { gridcraft_xlsx::read_xlsx_reference(bytes, opts) }.expect("readable workbook");
    (wb, report.warnings)
}

/// Asserts both workbooks hold the same cells, compared one by one, and are equal as a whole;
/// returns how many cells were compared.
fn same_cells(a: &Workbook, b: &Workbook) -> usize {
    assert_eq!(a.sheets.len(), b.sheets.len());
    let mut n = 0;
    for (sa, sb) in a.sheets.iter().zip(&b.sheets) {
        assert_eq!(sa.cells.len(), sb.cells.len(), "cell count of {}", sa.name);
        for ((pa, ca), (pb, cb)) in sa.cells.iter().zip(sb.cells.iter()) {
            assert_eq!(pa, pb, "cell order of {}", sa.name);
            assert_eq!(ca, cb, "cell {} of {}", pa.a1(), sa.name);
            n += 1;
        }
        assert_eq!(sa.used_range(), sb.used_range(), "used range of {}", sa.name);
    }
    assert!(a == b, "the workbooks differ outside their cells");
    n
}

/// Reads `bytes` both ways and checks they agree; returns the fast path's workbook.
fn both(bytes: &[u8]) -> (Workbook, usize) {
    let (a, wa) = read(bytes, true);
    let (b, wb) = read(bytes, false);
    assert_eq!(wa, wb, "warnings");
    let n = same_cells(&a, &b);
    (a, n)
}

fn save(wb: &Workbook) -> Vec<u8> {
    gridcraft_engine::io::save_bytes(wb, "t.xlsx").expect("saves")
}

/// The slow sheet's shape: `Big` with A1:AJ`rows` formatting-only cells (row 1 one style, the
/// rest another), columns with widths only; beside it a small `Data` sheet with formulas.
fn slow_shape(rows: u32) -> Vec<u8> {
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
    // First, so it is the sheet the sessions below work on.
    wb.sheets.insert(0, Arc::new(big));
    let data = Arc::make_mut(&mut wb.sheets[1]);
    data.name = "Data".into();
    for r in 0..200u32 {
        data.cells.set(CellRef::new(r, 0), Cell { value: Value::Number(f64::from(r)), ..Cell::default() });
    }
    save(&wb)
}

/// A workbook made through commands: styled empties mixed with values and formulas, a merge,
/// conditional formats, validation, hidden rows, several styles, sparse and dense parts.
fn mixed() -> Vec<u8> {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("home.fillColor", json!({"range": "A1:AJ400", "color": "#FFFF00"})).unwrap();
    s.execute("home.bold", json!({"range": "A1:AJ1", "on": true})).unwrap();
    s.execute("home.fillColor", json!({"range": "C5:F60", "color": "#00FF00"})).unwrap();
    for r in 2..=300 {
        if r % 3 == 0 {
            s.execute("cell.set", json!({"cell": format!("D{r}"), "input": format!("{}", r * 7 % 101)})).unwrap();
            s.execute("cell.set", json!({"cell": format!("E{r}"), "input": format!("=D{r}*2")})).unwrap();
        }
    }
    s.execute("cell.set", json!({"cell": "B2", "input": "text"})).unwrap();
    s.execute("home.mergeCells", json!({"range": "A1:C1"})).unwrap();
    s.execute("home.conditionalFormat", json!({"range": "A2:AJ100", "rule": {"type": "noBlanks", "preset": "redBorder"}})).unwrap();
    s.execute("data.validation", json!({"range": "B2:B50", "type": "list", "formula1": "\"a,b,c\""})).unwrap();
    s.execute("home.hideRows", json!({"rows": "5:7"})).unwrap();
    s.execute("home.fillColor", json!({"range": "AX3000", "color": "#FF0000"})).unwrap();
    s.execute("cell.set", json!({"cell": "Z900", "input": "far"})).unwrap();
    save(&s.active().unwrap().wb)
}

fn templates() -> [&'static [u8]; 3] {
    [
        include_bytes!("../../templates/files/blank-spreadsheet.xlsx"),
        include_bytes!("../../templates/files/monthly-budget.xlsx"),
        include_bytes!("../../templates/files/todo-tracker.xlsx"),
    ]
}

#[test]
fn every_test_workbook_reads_the_same_cells_by_both_paths() {
    let mut files: Vec<Vec<u8>> = templates().iter().map(|b| b.to_vec()).collect();
    files.push(mixed());
    files.push(slow_shape(2_000));
    let mut compared = 0;
    for f in &files {
        compared += both(f).1;
    }
    assert!(compared > 2_000 * 36, "compared {compared} cells");
}

#[test]
fn the_full_size_slow_shape_reads_the_same_by_both_paths() {
    let bytes = slow_shape(50_500);
    let (wb, n) = both(&bytes);
    assert_eq!(n, 50_500 * 36 + 200);
    let big = wb.sheets.iter().find(|s| s.name == "Big").unwrap();
    assert_eq!(big.used_range(), RangeRef::parse("A1:AJ50500"));
}

#[test]
fn saves_are_byte_identical_whichever_path_read_the_file() {
    let mut files: Vec<Vec<u8>> = templates().iter().map(|b| b.to_vec()).collect();
    files.push(mixed());
    files.push(slow_shape(3_000));
    for f in &files {
        let (a, _) = read(f, true);
        let (b, _) = read(f, false);
        let (sa, sb) = (save(&a), save(&b));
        assert!(sa.len() > 1000);
        assert!(sa == sb, "saves differ ({} vs {} bytes)", sa.len(), sb.len());
    }
}

/// Two sessions on the same file, one read by each path.
fn pair(bytes: &[u8]) -> (Session, Session) {
    let mut out = Vec::new();
    for fast in [true, false] {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        set_workbook_recalc(&mut s, read(bytes, fast).0);
        out.push(s);
    }
    let b = out.pop().unwrap();
    (out.pop().unwrap(), b)
}

/// Runs one command on both sessions (on their active sheet, `Big`) and compares the results.
fn run(a: &mut Session, b: &mut Session, what: &str, _sheet: &str, cmd: &str, p: serde_json::Value) -> (serde_json::Value, serde_json::Value) {
    let ra = a.execute(cmd, p.clone()).unwrap_or_else(|e| panic!("{what}: {e}"));
    let rb = b.execute(cmd, p).unwrap_or_else(|e| panic!("{what}: {e}"));
    let n = same_cells(&a.active().unwrap().wb, &b.active().unwrap().wb);
    assert!(n > 0, "{what}: nothing compared");
    (ra, rb)
}

fn style_at(s: &Session, sheet: &str, a1: &str) -> Option<StyleId> {
    let wb = &s.active().unwrap().wb;
    wb.sheets.iter().find(|x| x.name == sheet)?.cells.get(CellRef::parse(a1)?).map(|c| c.style)
}

#[test]
fn features_on_a_big_formatted_area_behave_the_same_by_both_paths() {
    let rows = 5_000;
    let (mut a, mut b) = pair(&slow_shape(rows));
    let big = "Big";
    assert_eq!(a.active().unwrap().wb.active_sheet(), 0);
    // Ctrl+End / used range.
    let used = |s: &Session| s.active().unwrap().wb.sheets.iter().find(|x| x.name == big).unwrap().used_range();
    assert_eq!(used(&a), RangeRef::parse(&format!("A1:AJ{rows}")));
    let body = style_at(&a, big, "B5").unwrap();
    assert_ne!(body, StyleId::default());
    // Copy a formatted block and paste it outside the area: the formats travel.
    run(&mut a, &mut b, "copy", big, "edit.copy", json!({"range": "A2:C4"}));
    run(&mut a, &mut b, "paste", big, "edit.paste", json!({"at": "AM10"}));
    assert_eq!(style_at(&a, big, "AN11"), Some(body), "pasted formats");
    // Insert and delete rows and columns through the block.
    run(&mut a, &mut b, "insert rows", big, "home.insertRows", json!({"rows": "5:6"}));
    run(&mut a, &mut b, "delete columns", big, "home.deleteColumns", json!({"cols": "B:C"}));
    run(&mut a, &mut b, "insert column", big, "home.insertColumns", json!({"cols": "D"}));
    run(&mut a, &mut b, "delete row", big, "home.deleteRows", json!({"rows": "10"}));
    // Values to sort and filter by, inside the block.
    for r in 2..=120 {
        run(&mut a, &mut b, "value", big, "cell.set", json!({"cell": format!("E{r}"), "input": format!("{}", r * 37 % 113)}));
    }
    run(&mut a, &mut b, "sort", big, "data.sort", json!({"range": "A2:AJ120", "keys": [{"column": "E", "order": "desc"}]}));
    run(&mut a, &mut b, "filter", big, "data.filter", json!({"range": "A1:AJ120"}));
    run(&mut a, &mut b, "filter by", big, "data.filterBy", json!({"column": "E", "custom": {"op": ">", "value": "50"}}));
    // Conditional format over styled blanks.
    run(&mut a, &mut b, "cf", big, "home.conditionalFormat", json!({"range": "A1:AJ100", "rule": {"type": "noBlanks", "preset": "redBorder"}}));
    // Undo and redo all the way back and forth.
    for _ in 0..3 {
        run(&mut a, &mut b, "undo", big, "edit.undo", json!({}));
    }
    run(&mut a, &mut b, "redo", big, "edit.redo", json!({}));
    run(&mut a, &mut b, "undo 10", big, "edit.undo", json!({"steps": 10}));
    // Printing: the same pages.
    let (pa, pb) = run(&mut a, &mut b, "print", big, "file.printPreview", json!({}));
    assert_eq!(pa, pb);
    assert!(pa["pages"].as_u64().unwrap_or(0) > 1, "{pa}");
    assert_eq!(used(&a), used(&b));
}

#[test]
fn a_single_cell_edit_inside_the_area_is_no_slower() {
    let (mut a, mut b) = pair(&slow_shape(20_000));
    let time = |s: &mut Session| {
        let t = Instant::now();
        for i in 0..200u32 {
            s.execute("cell.set", json!({"cell": format!("{}{}", ["B", "K", "Z"][(i % 3) as usize], 100 + i * 37), "input": format!("{i}")}))
                .unwrap();
        }
        t.elapsed()
    };
    // Alternate so neither side always runs first.
    let (ta, tb) = (time(&mut a), time(&mut b));
    let (ta2, tb2) = (time(&mut b), time(&mut a));
    let (fast, full) = (ta + tb2, tb + ta2);
    same_cells(&a.active().unwrap().wb, &b.active().unwrap().wb);
    assert!(fast <= full * 3 / 2 + Duration::from_millis(50), "200 edits: fast-read {fast:?} vs full-read {full:?}");
}
