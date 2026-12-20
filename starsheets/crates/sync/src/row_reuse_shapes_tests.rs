//! Card 328 slice 2c-T2: more workbooks for the old-vs-new comparison of the xlsx reader's row
//! reuse (`row_reuse_tests.rs`), on awkward files: notes, comments, links, a picture, a table,
//! dates, error cells (all made by the repo's own writer), and hand-written sheets with cells
//! without `r`, rows out of order, a cell whose `r` names another row, a sparse A1 + XFD1, a date
//! cell with a style, shared formulas with followers, rich inline strings, merges across rows,
//! row heights, an empty sheet and a row of 16,384 cells. Every file is read both ways through
//! `old_vs_new` (cells, row heights, merges, whole workbook, warnings) and then its EXPECTED
//! cells are asserted outright: two readers can be wrong the same way. All content is made up
//! here; nothing is real application output (no LibreOffice on the build box to make some).

use std::io::Write;

use gridcraft_engine::Session;
use gridcraft_engine::core::{CellError, CellRef, Value};
use gridcraft_engine::model::{StyleId, Workbook};
use serde_json::json;

use crate::bare_cells_tests::same_cells;
use crate::row_reuse_tests::{old_vs_new, read};

const MAIN: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
/// Style 1 = built-in date format 14, style 2 = bold, style 3 = number format 0.000.
fn styles() -> String {
    format!(
        r#"<?xml version="1.0"?><styleSheet {MAIN}><numFmts count="1"><numFmt numFmtId="164" formatCode="0.000"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs><cellXfs count="4"><xf/><xf numFmtId="14" applyNumberFormat="1"/><xf fontId="1" applyFont="1"/><xf numFmtId="164" applyNumberFormat="1"/></cellXfs></styleSheet>"#
    )
}

/// A one-sheet package ("Data") whose worksheet is `<worksheet>{body}</worksheet>`.
fn package(body: &str) -> Vec<u8> {
    let wb = format!(
        r#"<?xml version="1.0"?><workbook {MAIN} xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let rel = |id: &str, ty: &str, target: &str| {
        format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{ty}" Target="{target}"/>"#)
    };
    let rels = format!(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}{}</Relationships>"#,
        rel("rId1", "worksheet", "worksheets/sheet1.xml"),
        rel("rId2", "styles", "styles.xml")
    );
    let root = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let ct = r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/></Types>"#;
    let sheet = format!(r#"<?xml version="1.0"?><worksheet {MAIN}>{body}</worksheet>"#);
    let st = styles();
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in [
        ("[Content_Types].xml", ct),
        ("_rels/.rels", root),
        ("xl/workbook.xml", wb.as_str()),
        ("xl/_rels/workbook.xml.rels", rels.as_str()),
        ("xl/styles.xml", st.as_str()),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn at(a: &str) -> CellRef {
    CellRef::parse(a).unwrap()
}

/// Reads `bytes` both ways (asserting they agree, with at least `min_cells` compared) and
/// returns the workbook, its first sheet's name checked, and the warnings.
fn both(bytes: &[u8], min_cells: usize) -> (Workbook, Vec<String>) {
    let (cells, ..) = old_vs_new(bytes);
    assert!(cells >= min_cells, "compared {cells} cells, expected at least {min_cells}");
    let (wb, warnings) = read(bytes, true);
    assert_eq!(wb.sheets[0].cells.len(), cells, "the compared count is the stored count");
    (wb, warnings)
}

fn num(wb: &Workbook, a: &str) -> Value {
    wb.sheets[0].value(at(a))
}

fn column_name(mut n: u32) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return s;
        }
        n = n / 26 - 1;
    }
}

/// A workbook the repo's own writer makes: notes, a comment, links, a table, a cell picture,
/// dates, error cells, a merge, hidden rows and a row height; saved, then read both ways.
fn written_workbook() -> (Vec<u8>, Workbook) {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    for (c, v) in [("A1", "Name"), ("B1", "Day"), ("C1", "Amount"), ("A2", "north"), ("A3", "south"), ("C2", "10"), ("C3", "20")] {
        s.execute("cell.set", json!({"cell": c, "input": v})).unwrap();
    }
    s.execute("cell.set", json!({"cell": "B2", "input": "2024-03-05"})).unwrap();
    s.execute("cell.set", json!({"cell": "B3", "input": "2024-03-06"})).unwrap();
    s.execute("cell.set", json!({"cell": "E1", "input": "=1/0"})).unwrap();
    s.execute("cell.set", json!({"cell": "E2", "input": "=NA()"})).unwrap();
    s.execute("cell.set", json!({"cell": "E3", "input": "=SUM(C2:C3)"})).unwrap();
    s.execute("review.newNote", json!({"cell": "A2", "text": "a note", "author": "tester"})).unwrap();
    s.execute("review.newComment", json!({"cell": "A3", "text": "a comment", "author": "tester"})).unwrap();
    s.execute("insert.link", json!({"cell": "A4", "target": "https://example.com/", "text": "site"})).unwrap();
    s.execute("insert.link", json!({"cell": "B4", "target": "Data!A1", "text": "top"})).unwrap();
    s.execute("insert.table", json!({"range": "A1:C3", "header": true})).unwrap();
    s.execute("home.mergeCells", json!({"range": "G1:H1"})).unwrap();
    s.execute("home.hideRows", json!({"rows": "6:7"})).unwrap();
    s.execute("home.fillColor", json!({"range": "A6:C9", "color": "#FFFF00"})).unwrap();
    // A 1x1 PNG.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
    s.execute("insert.picture", json!({"placement": "cell", "at": "G3", "base64": png, "alt": "dot"})).unwrap();
    let wb = s.active().unwrap().wb.as_ref().clone();
    let bytes = gridcraft_engine::io::save_bytes(&wb, "t.xlsx").expect("saves");
    (bytes, wb)
}

#[test]
fn a_workbook_the_writer_made_with_notes_links_a_table_a_picture_dates_and_errors_reads_the_same() {
    let (bytes, made) = written_workbook();
    assert!(bytes.len() < 200_000);
    let (wb, _) = both(&bytes, 12);
    let (s, m) = (&wb.sheets[0], &made.sheets[0]);
    // What the writer made is what comes back.
    assert_eq!(s.comments.len(), 2, "the note and the comment");
    assert_eq!(s.comments.keys().map(|c| c.a1()).collect::<Vec<_>>(), vec!["A2", "A3"]);
    assert_eq!(s.hyperlinks.keys().map(|c| c.a1()).collect::<Vec<_>>(), vec!["A4", "B4"]);
    assert_eq!(s.tables.len(), 1);
    assert_eq!(s.merges, vec![gridcraft_engine::core::RangeRef::parse("G1:H1").unwrap()]);
    assert!(s.rows.get(&5).is_some_and(|r| r.hidden) && s.rows.get(&6).is_some_and(|r| r.hidden));
    assert!(s.cell(at("G3")).is_some(), "the picture's cell");
    assert_eq!(s.comments.len(), m.comments.len());
    assert_eq!(s.hyperlinks.len(), m.hyperlinks.len());
    // Cells, written out in full.
    assert_eq!(num(&wb, "A1"), Value::text("Name"));
    assert_eq!(num(&wb, "A2"), Value::text("north"));
    assert_eq!(num(&wb, "C3"), Value::Number(20.0));
    assert_eq!(num(&wb, "B2"), m.value(at("B2")));
    assert_eq!(num(&wb, "B3"), m.value(at("B3")));
    assert_eq!(num(&wb, "E1"), Value::Error(CellError::Div0));
    assert_eq!(num(&wb, "E2"), Value::Error(CellError::NA));
    assert_eq!(num(&wb, "E3"), Value::Number(30.0));
    assert_eq!(s.cell(at("E3")).unwrap().formula.as_ref().unwrap().text, "SUM(C2:C3)");
    assert_ne!(s.cell(at("A7")).unwrap().style, StyleId::DEFAULT, "a formatting-only cell in a hidden row");
}

#[test]
fn cells_and_rows_without_a_position_take_the_next_one() {
    let body = r#"<sheetData><row><c><v>1</v></c><c><v>2</v></c><c s="2"/></row><row><c s="2"/><c t="inlineStr"><is><t>x</t></is></c></row><row r="5"><c><v>5</v></c></row><row><c><v>6</v></c></row></sheetData>"#;
    let (wb, warnings) = both(&package(body), 7);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(num(&wb, "A1"), Value::Number(1.0));
    assert_eq!(num(&wb, "B1"), Value::Number(2.0));
    assert_ne!(wb.sheets[0].cell(at("C1")).unwrap().style, StyleId::DEFAULT);
    assert_eq!(num(&wb, "B2"), Value::text("x"));
    assert_eq!(num(&wb, "A5"), Value::Number(5.0));
    assert_eq!(num(&wb, "A6"), Value::Number(6.0));
    assert_eq!(wb.sheets[0].cells.len(), 7);
}

#[test]
fn rows_out_of_order_or_repeated_and_a_cell_naming_another_row() {
    let body = concat!(
        r#"<sheetData>"#,
        r#"<row r="4"><c r="A4"><v>4</v></c><c r="A1"><v>-1</v></c><c r="C4"><v>44</v></c><c r="B4"><v>43</v></c></row>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1" s="2"/></row>"#,
        r#"<row r="2" ht="30" customHeight="1"><c r="A2"><v>2</v></c><c r="D9"><v>99</v></c></row>"#,
        r#"<row r="2"><c r="B2"><v>22</v></c></row>"#,
        r#"<row><c><v>33</v></c></row>"#,
        r#"</sheetData>"#
    );
    let (wb, _) = both(&package(body), 8);
    // Row 4 first, then row 1 (its A1 replaces the one row 4 carried), row 2 twice, then the row after it.
    assert_eq!(num(&wb, "A1"), Value::Number(1.0), "the later A1 wins");
    assert_eq!(num(&wb, "A2"), Value::Number(2.0));
    assert_eq!(num(&wb, "B2"), Value::Number(22.0));
    assert_eq!(num(&wb, "A3"), Value::Number(33.0));
    assert_eq!(num(&wb, "A4"), Value::Number(4.0));
    assert_eq!(num(&wb, "B4"), Value::Number(43.0));
    assert_eq!(num(&wb, "C4"), Value::Number(44.0));
    assert_eq!(num(&wb, "D9"), Value::Number(99.0), "stored in the row its r names");
    assert_eq!(wb.sheets[0].cells.len(), 9);
    assert!(wb.sheets[0].rows.get(&1).is_some_and(|r| r.custom), "row 2 keeps its height after the repeat");
    let order: Vec<String> = wb.sheets[0].cells.iter().map(|(p, _)| p.a1()).collect();
    assert_eq!(order, vec!["A1", "B1", "A2", "B2", "A3", "A4", "B4", "C4", "D9"], "cells come out in sheet order");
}

#[test]
fn a_sparse_sheet_with_a_cell_at_each_end_of_the_grid() {
    let body = r#"<sheetData><row r="1"><c r="A1"><v>1</v></c><c r="XFD1"><v>2</v></c></row><row r="1048576"><c r="A1048576"><v>3</v></c><c r="XFD1048576" s="2"/></row></sheetData>"#;
    let (wb, warnings) = both(&package(body), 4);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(num(&wb, "A1"), Value::Number(1.0));
    assert_eq!(num(&wb, "XFD1"), Value::Number(2.0));
    assert_eq!(num(&wb, "A1048576"), Value::Number(3.0));
    assert_ne!(wb.sheets[0].cell(at("XFD1048576")).unwrap().style, StyleId::DEFAULT);
    assert_eq!(wb.sheets[0].cells.len(), 4);
}

#[test]
fn a_cell_past_the_grid_is_dropped_the_same_way_by_both_readers() {
    let body = r#"<sheetData><row r="1"><c r="A1"><v>1</v></c><c r="XFE1"><v>2</v></c><c r="B1"><v>3</v></c></row><row r="1048577"><c r="A1"><v>4</v></c></row></sheetData>"#;
    let (wb, _) = both(&package(body), 2);
    assert_eq!(wb.sheets[0].cells.len(), 2);
    assert_eq!(num(&wb, "A1"), Value::Number(1.0));
    assert_eq!(num(&wb, "B1"), Value::Number(3.0));
}

#[test]
fn a_date_cell_with_a_style_and_error_cells() {
    let body = concat!(
        r#"<sheetData><row r="1"><c r="A1" s="1"><v>45292</v></c><c r="B1" t="d" s="1"><v>2024-01-01T00:00:00</v></c><c r="C1" t="d"><v>2024-12-31T12:00:00</v></c><c r="D1" s="3"><v>1.5</v></c></row>"#,
        r#"<row r="2"><c r="A2" t="e"><v>#DIV/0!</v></c><c r="B2" t="e"><v>#N/A</v></c><c r="C2" t="e"><v>#REF!</v></c><c r="D2" t="e"><v>#NAME?</v></c><c r="E2" t="e"><v>#NOT-AN-ERROR</v></c><c r="F2" t="e" s="2"/></row></sheetData>"#
    );
    let (wb, _) = both(&package(body), 9);
    let s = &wb.sheets[0];
    assert_eq!(num(&wb, "A1"), Value::Number(45292.0));
    assert_eq!(num(&wb, "B1"), Value::Number(45292.0));
    assert_eq!(num(&wb, "C1"), Value::Number(45657.5));
    assert_eq!(s.cell(at("A1")).unwrap().style, s.cell(at("B1")).unwrap().style);
    assert_ne!(s.cell(at("A1")).unwrap().style, s.cell(at("D1")).unwrap().style);
    assert_eq!(s.cell(at("C1")).unwrap().style, StyleId::DEFAULT);
    assert_eq!(num(&wb, "D1"), Value::Number(1.5));
    assert_eq!(num(&wb, "A2"), Value::Error(CellError::Div0));
    assert_eq!(num(&wb, "B2"), Value::Error(CellError::NA));
    assert_eq!(num(&wb, "C2"), Value::Error(CellError::Ref));
    assert_eq!(num(&wb, "D2"), Value::Error(CellError::Name));
    assert_eq!(num(&wb, "E2"), Value::Error(CellError::Value), "an unknown error text reads as #VALUE!");
    assert_eq!(num(&wb, "F2"), Value::Empty);
    assert_ne!(s.cell(at("F2")).unwrap().style, StyleId::DEFAULT);
}

#[test]
fn shared_formulas_with_followers_in_reused_rows() {
    let body = concat!(
        r#"<sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><f t="shared" ref="B1:B4" si="0">A1*2</f><v>2</v></c><c r="C1"><f>SUM(A1:B1)</f><v>3</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c><c r="B2"><f t="shared" si="0"/><v>4</v></c></row>"#,
        r#"<row r="3"><c r="A3"/><c r="B3"><f t="shared" si="0"/><v>6</v></c></row>"#,
        r#"<row r="4"><c r="B4"><f t="shared" si="0"/><v>8</v></c></row></sheetData>"#
    );
    let (wb, _) = both(&package(body), 7);
    let f = |a: &str| wb.sheets[0].cell(at(a)).unwrap().formula.as_ref().map(|f| f.text.to_string());
    assert_eq!(f("B1").as_deref(), Some("A1*2"));
    assert_eq!(f("B2").as_deref(), Some("A2*2"));
    assert_eq!(f("B3").as_deref(), Some("A3*2"));
    assert_eq!(f("B4").as_deref(), Some("A4*2"));
    assert_eq!(f("C1").as_deref(), Some("SUM(A1:B1)"));
    assert_eq!(f("A2"), None, "row 2's A2 holds no formula of row 1");
    assert_eq!(num(&wb, "B4"), Value::Number(8.0));
    assert!(wb.sheets[0].cell(at("A3")).is_none(), "a blank <c/> is not stored");
}

#[test]
fn inline_strings_with_rich_runs_between_reused_rows() {
    let body = concat!(
        r#"<sheetData><row r="1"><c r="A1" s="2"/><c r="B1" t="inlineStr"><is><r><t>rich </t></r><r><rPr><b/></rPr><t>text</t></r><rPh><t>x</t></rPh></is></c><c r="C1" s="2"/></row>"#,
        r#"<row r="2"><c r="A2" s="2"/></row>"#,
        r#"<row r="3"><c r="A3" t="inlineStr"><is><t xml:space="preserve"> padded </t></is></c></row></sheetData>"#
    );
    let (wb, _) = both(&package(body), 5);
    assert_eq!(num(&wb, "B1"), Value::text("rich text"));
    assert_eq!(num(&wb, "A3"), Value::text(" padded "));
    assert_eq!(wb.sheets[0].cells.iter().filter(|(p, _)| p.row == 1).count(), 1);
}

#[test]
fn merges_heights_and_hidden_rows_across_reused_rows() {
    let body = concat!(
        r#"<sheetData><row r="1" ht="40" customHeight="1"><c r="A1" s="2"/><c r="B1" s="2"/></row>"#,
        r#"<row r="2" hidden="1"><c r="A2" s="2"/><c r="C2" s="2"/></row>"#,
        r#"<row r="3" ht="12.5" customHeight="1" hidden="1" outlineLevel="1"><c r="C3" s="2"/></row>"#,
        r#"<row r="4" outlineLevel="2" collapsed="1" s="2" customFormat="1"><c r="C4" s="2"/></row></sheetData>"#,
        r#"<mergeCells count="2"><mergeCell ref="A1:B2"/><mergeCell ref="C2:C4"/></mergeCells>"#
    );
    let (wb, _) = both(&package(body), 6);
    let s = &wb.sheets[0];
    assert_eq!(s.merges, vec![gridcraft_engine::core::RangeRef::parse("A1:B2").unwrap(), gridcraft_engine::core::RangeRef::parse("C2:C4").unwrap()]);
    assert!(s.rows.get(&0).is_some_and(|r| r.custom && !r.hidden));
    assert!(s.rows.get(&1).is_some_and(|r| r.hidden && !r.custom));
    assert!(s.rows.get(&2).is_some_and(|r| r.hidden && r.custom && r.outline == 1));
    assert!(s.rows.get(&3).is_some_and(|r| r.outline == 2 && r.collapsed && r.style.is_some()));
    assert_eq!(s.rows.len(), 4);
}

#[test]
fn a_sheet_with_no_rows() {
    for body in [r#"<sheetData/>"#, r#"<sheetData></sheetData>"#, r#"<dimension ref="A1"/><sheetData/>"#] {
        let bytes = package(body);
        let (a, _) = read(&bytes, true);
        let (b, _) = read(&bytes, false);
        assert!(a == b);
        assert_eq!(same_cells(&a, &b), 0);
        assert_eq!(a.sheets.len(), 1);
        assert_eq!(a.sheets[0].name, "Data");
        assert_eq!(a.sheets[0].cells.len(), 0);
    }
}

#[test]
fn a_row_of_16384_cells_and_the_rows_after_it() {
    let mut row = String::from(r#"<row r="1">"#);
    for c in 0..16_384u32 {
        let name = column_name(c);
        if c % 1000 == 7 {
            row.push_str(&format!(r#"<c r="{name}1"><v>{c}</v></c>"#));
        } else {
            row.push_str(&format!(r#"<c r="{name}1" s="{}"/>"#, 1 + c % 3));
        }
    }
    row.push_str("</row>");
    let body = format!(r#"<sheetData>{row}<row r="2"><c r="B2"><v>2</v></c></row><row r="3"/><row r="4"><c r="XFD4" s="2"/></row></sheetData>"#);
    let bytes = package(&body);
    assert!(bytes.len() < 200_000, "{} bytes", bytes.len());
    let (wb, warnings) = both(&bytes, 16_386);
    assert!(warnings.is_empty(), "{warnings:?}");
    let s = &wb.sheets[0];
    assert_eq!(s.cells.len(), 16_384 + 2);
    assert_eq!(column_name(16_383), "XFD");
    assert_eq!(s.cells.iter().filter(|(p, _)| p.row == 0).count(), 16_384);
    assert_eq!(num(&wb, "H1"), Value::Number(7.0));
    assert_eq!(num(&wb, &format!("{}1", column_name(1007))), Value::Number(1007.0));
    assert_eq!(num(&wb, &format!("{}1", column_name(16_007))), Value::Number(16_007.0));
    assert_ne!(s.cell(at("XFD1")).unwrap().style, StyleId::DEFAULT);
    assert_eq!(num(&wb, "B2"), Value::Number(2.0));
    assert_eq!(s.cells.iter().filter(|(p, _)| p.row == 1).count(), 1, "row 2 holds only its own cell");
    assert_eq!(s.cells.iter().filter(|(p, _)| p.row == 2).count(), 0);
    assert_eq!(s.cells.iter().filter(|(p, _)| p.row == 3).count(), 1);
}
