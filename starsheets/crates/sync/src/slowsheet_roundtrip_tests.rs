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

// ---- Card 328 slice 2b-2: the bytes a save writes, and the csv and ods round trips ----

/// FNV-1a over the bytes: a fixed checksum that does not depend on the Rust version.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// The parts of a zip package and their bytes, in the order they were written.
fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip package");
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).expect("a zip entry");
            let mut out = Vec::new();
            f.read_to_end(&mut out).expect("the entry reads");
            (f.name().to_string(), out)
        })
        .collect()
}

/// What the slow workbook (2,000 rows, 300 numbers) saved to as xlsx and csv with the store
/// before rows became sorted lists (fork pin 65b09aa, slice 2b-1), taken by
/// `print_save_checksums` at that pin. The store change must not move a byte.
const XLSX_BEFORE: u64 = 0xf20d_dc8c_a506_d2e8;
const CSV_BEFORE: u64 = 0x86a7_8f81_cdc9_8ccb;

/// Two saves of the same workbook write the same bytes: the xlsx writer holds no clock (every
/// zip entry gets the fixed zip date, fork `crates/xlsx/src/package.rs` `last_modified_time(zip::DateTime::default())`,
/// and `docProps/core.xml` carries no dates). And the bytes equal what the old store wrote.
#[test]
fn slow_workbook_saves_the_same_bytes_as_before() {
    let (made, _) = workbook(2_000, 300);
    let xlsx = gridcraft_engine::io::save_bytes(&made, "slow.xlsx").expect("saves");
    let again = gridcraft_engine::io::save_bytes(&made, "slow.xlsx").expect("saves again");
    assert!(xlsx.len() > 10_000, "a real package was written ({} bytes)", xlsx.len());
    assert_eq!(xlsx, again, "two saves of one workbook");
    assert_eq!(fnv(&xlsx), XLSX_BEFORE, "xlsx bytes equal the old store's");
    let csv = gridcraft_engine::io::save_bytes(&made, "slow.csv").expect("saves as csv");
    assert_eq!(fnv(&csv), CSV_BEFORE, "csv bytes equal the old store's");
}

/// Strips every ` ht="..."` (a row's height) from sheet xml.
fn without_row_heights(xml: &[u8]) -> String {
    let s = String::from_utf8_lossy(xml).to_string();
    let (mut out, mut rest) = (String::new(), &s[..]);
    while let Some(i) = rest.find(" ht=\"") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 5..];
        rest = &tail[tail.find('"').expect("a closing quote") + 1..];
    }
    out.push_str(rest);
    out
}

/// Reopening a saved file and saving it again writes the same parts with the same bytes, except
/// the sheet part, which already differed with the old store (checked at fork pin 65b09aa, card
/// 328 slice 2b-2). Found: the only difference is that the rows holding a 14 pt cell get an
/// explicit row height (`ht="19.09"`) the first save did not write; no value, style or cell
/// differs. With the row heights stripped the sheet part is equal too.
#[test]
fn a_reopened_workbook_saves_the_same_parts() {
    let (made, _) = workbook(2_000, 300);
    let first = gridcraft_engine::io::save_bytes(&made, "slow.xlsx").expect("saves");
    let second = gridcraft_engine::io::save_bytes(&open("slow.xlsx", &first), "slow.xlsx").expect("saves again");
    let (a, b) = (parts(&first), parts(&second));
    assert!(a.len() >= 5, "a real package ({} parts)", a.len());
    let names = |p: &[(String, Vec<u8>)]| p.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    assert_eq!(names(&a), names(&b), "the same parts in the same order");
    let differ: Vec<&str> = a.iter().zip(&b).filter(|(x, y)| x.1 != y.1).map(|(x, _)| x.0.as_str()).collect();
    assert_eq!(differ, ["xl/worksheets/sheet1.xml"], "only the sheet part differs, as with the old store");
    let (sa, sb) =
        (&a.iter().find(|p| p.0 == "xl/worksheets/sheet1.xml").unwrap().1, &b.iter().find(|p| p.0 == "xl/worksheets/sheet1.xml").unwrap().1);
    assert_ne!(sa, sb, "the row heights are what differs (if this fails the writer changed: re-read the doc above)");
    assert!(sb.len() > sa.len() && sb.len() - sa.len() == 4 * " ht=\"19.09\"".len(), "four rows gained a height");
    assert_eq!(without_row_heights(sa), without_row_heights(sb), "with row heights stripped the sheet part is equal");
}

/// csv: save, open: the values of the saved sheet as before (csv keeps no styles). A second save
/// is shorter than the first only by trailing empty cells and rows (the first writes the 2,000 rows
/// of styled empty cells as lines of commas; after reopening those cells are gone, and only the
/// two values remain): with trailing empty lines removed both saves are equal. Only the first
/// save's bytes are pinned (`CSV_BEFORE`).
#[test]
fn csv_round_trip_keeps_values() {
    let (made, _) = workbook(2_000, 300);
    let csv = gridcraft_engine::io::save_bytes(&made, "slow.csv").expect("saves as csv");
    let back = open("slow.csv", &csv);
    let values = |wb: &Workbook| -> Vec<((u32, u32), Value)> {
        wb.sheets[wb.active_sheet()].cells.iter().filter(|(_, c)| !c.value.is_empty()).map(|(p, c)| ((p.row, p.col), c.value.clone())).collect()
    };
    let (want, got) = (values(&made), values(&back));
    assert!(!want.is_empty(), "the saved sheet holds values");
    assert_eq!(got, want);
    let again = gridcraft_engine::io::save_bytes(&back, "slow.csv").expect("saves again");
    let trim = |b: &[u8]| -> String {
        let s = String::from_utf8_lossy(b).to_string();
        let mut lines: Vec<&str> = s.lines().collect();
        while lines.last().is_some_and(|l| l.chars().all(|c| c == ',')) {
            lines.pop();
        }
        lines.join("\n")
    };
    assert!(again.len() < csv.len(), "the second save is shorter");
    assert_eq!(trim(&again), trim(&csv), "equal once trailing empty lines are dropped");
}

/// ods (read only: Sheets saves ods as xlsx): a sheet of numbers, text and repeated cells, read,
/// saved as xlsx and read again: every cell's value and style as read.
#[test]
fn ods_round_trip_keeps_every_value() {
    use std::io::Write;
    let mut rows = String::new();
    for r in 0..150 {
        rows.push_str("<table:table-row>");
        for c in 0..30 {
            if (r + c) % 7 == 0 {
                rows.push_str(r#"<table:table-cell table:number-columns-repeated="2"/>"#);
            } else if c % 5 == 0 {
                rows.push_str(&format!(r#"<table:table-cell office:value-type="string"><text:p>t{r}-{c}</text:p></table:table-cell>"#));
            } else {
                rows.push_str(&format!(r#"<table:table-cell office:value-type="float" office:value="{}"/>"#, r * 100 + c));
            }
        }
        rows.push_str("</table:table-row>");
    }
    let content = format!(
        r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="Data">{rows}</table:table></office:spreadsheet></office:body></office:document-content>"#
    );
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, body) in [("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", content.as_str())] {
        zip.start_file(name, stored).expect("zip entry");
        zip.write_all(body.as_bytes()).expect("zip write");
    }
    let ods = zip.finish().expect("zip").into_inner();
    let read = see(&open("made.ods", &ods));
    assert!(count(&read) > 3_000, "the ods cells were read ({})", count(&read));
    let xlsx = gridcraft_engine::io::save_bytes(&open("made.ods", &ods), "made.xlsx").expect("saves as xlsx");
    let back = see(&open("made.xlsx", &xlsx));
    assert_eq!(count(&back), count(&read), "every cell compared");
    assert_eq!(back, read);
}

/// Prints the checksums `slow_workbook_saves_the_same_bytes_as_before` pins (run at the old pin).
#[test]
#[ignore = "prints the checksums to pin"]
fn print_save_checksums() {
    let (made, _) = workbook(2_000, 300);
    let xlsx = gridcraft_engine::io::save_bytes(&made, "slow.xlsx").expect("saves");
    let csv = gridcraft_engine::io::save_bytes(&made, "slow.csv").expect("saves as csv");
    println!("CHECKSUMS xlsx={:#x} csv={:#x}", fnv(&xlsx), fnv(&csv));
}

// ---- Card 328 slice 2b-3: the reader's short-cut for formatting-only cells ----

/// Formatting-only cells (a style, no value) in one row, in a scrambled column order and with the
/// same style twice: after save and reopen each keeps its own style at its own place. The saved
/// sheet is checked to hold them as bare `<c r=".." s=".."/>` cells (positive control: these are
/// the cells the reader's short-cut takes), and the count compared is asserted.
#[test]
fn formatting_only_cells_keep_their_style_through_save_and_reopen() {
    let mut wb = shape(30, 5);
    let (a, b, c) = (
        wb.styles.derive(StyleId::default(), |s| s.font.italic = true),
        wb.styles.derive(StyleId::default(), |s| s.font.bold = true),
        wb.styles.derive(StyleId::default(), |s| s.font.size = 16.0),
    );
    let sh = Arc::make_mut(&mut wb.sheets[0]);
    let at = [((12, 40), c), ((12, 38), a), ((12, 39), b), ((12, 41), a), ((12, 37), b)];
    for ((r, col), st) in at {
        sh.cells.set(CellRef::new(r, col), Cell { style: st, ..Cell::default() });
    }
    let before = see(&wb);
    let bytes = gridcraft_engine::io::save_bytes(&wb, "bare.xlsx").expect("saves");
    let sheet_xml = String::from_utf8(parts(&bytes).into_iter().find(|p| p.0 == "xl/worksheets/sheet1.xml").expect("a sheet part").1).expect("utf-8");
    for col in ["AL", "AM", "AN", "AO", "AP"] {
        assert!(sheet_xml.contains(&format!("<c r=\"{col}13\" s=\"")), "{col}13 is written as a formatting-only cell");
    }
    let back = see(&open("bare.xlsx", &bytes));
    assert_eq!(count(&back), count(&before), "every cell kept");
    assert!(count(&back) > 1_000, "compared {} cells", count(&back));
    for ((r, col), _) in at {
        let find = |s: &Seen| s.sheets[0].cells.iter().find(|(p, ..)| *p == (r, col)).map(|(_, v, st)| (v.clone(), st.clone()));
        let (want, got) = (find(&before), find(&back));
        assert!(want.is_some(), "({r},{col}) is in the made workbook");
        assert_eq!(got, want, "({r},{col}) kept its style");
    }
    assert_eq!(back, before);
}
