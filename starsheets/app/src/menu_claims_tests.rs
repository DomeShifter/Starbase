//! Card 396 slices 3 and 4: the sentences whose words are easy to get wrong ("only", "every", "the
//! rest stays") against what the menu row really does: each test runs the row the menu runs and
//! checks the sheet, then the words that say so. A command that changes breaks its sentence here.

use gridcraft_engine::core::CellRef;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use crate::menu_help::describe;
use crate::shell::{entries, run_found};

fn sheet(cells: &[(&str, &str)]) -> SheetApp {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), Services::default());
    app.session.execute("file.new", json!({})).unwrap();
    for (cell, v) in cells {
        app.session.execute("cell.set", json!({"cell": cell, "input": v})).unwrap();
    }
    app
}

/// Selects `range` and chooses the menu row `path`; no message box may answer.
fn choose(app: &mut SheetApp, range: &str, path: &str) {
    app.session.execute("selection.set", json!({"range": range})).unwrap();
    let e = entries().into_iter().find(|e| e.path == path).unwrap_or_else(|| panic!("no menu row {path}"));
    run_found(app, &egui::Context::default(), &e);
    assert!(app.message.is_none(), "{path}: {:?}", app.message);
}

fn at(app: &SheetApp, a1: &str) -> String {
    app.session.active().unwrap().wb.active().unwrap().input_text(CellRef::parse(a1).unwrap())
}

fn shown(app: &SheetApp, a1: &str) -> String {
    let wb = &app.session.active().unwrap().wb;
    gridcraft_engine::display::cell_text(wb, wb.active().unwrap(), CellRef::parse(a1).unwrap())
}

fn bold(app: &SheetApp, a1: &str) -> bool {
    let wb = &app.session.active().unwrap().wb;
    wb.styles.get(wb.active().unwrap().style_id(CellRef::parse(a1).unwrap())).font.bold
}

fn says(path: &str, words: &[&str]) {
    let s = describe(path).unwrap_or_else(|| panic!("no sentence for {path}"));
    for w in words {
        assert!(s.contains(w), "{path} should say {w:?}: {s:?}");
    }
}

#[test]
fn inserting_adds_as_many_as_selected_and_moves_the_cells_down() {
    let mut a = sheet(&[("A1", "a"), ("A2", "b"), ("B2", "side")]);
    choose(&mut a, "A1:A2", "Insert › Rows › Insert row above");
    assert_eq!([at(&a, "A3"), at(&a, "A4")], ["a", "b"], "two rows selected, two added");
    says("Insert › Rows › Insert row above", &["above", "as many as you have selected"]);
    let mut a = sheet(&[("A1", "a"), ("A2", "b"), ("B1", "side")]);
    choose(&mut a, "A1", "Insert › Cells › Insert cells");
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "A3"), at(&a, "B1")], ["", "a", "b", "side"]);
    says("Insert › Cells › Insert cells", &["move down"]);
}

#[test]
fn a_sparkline_replaces_the_cell_to_the_right() {
    let mut a = sheet(&[("A1", "1"), ("B1", "5"), ("C1", "was here")]);
    choose(&mut a, "A1:B1", "Insert › Sparkline");
    assert_eq!(at(&a, "C1"), "=SPARKLINE(A1:B1)");
    says("Insert › Sparkline", &["right", "replacing"]);
}

#[test]
fn tick_boxes_leave_what_is_already_typed() {
    let mut a = sheet(&[("A1", "word")]);
    choose(&mut a, "A1:A2", "Insert › Tick box");
    assert_eq!([at(&a, "A1"), at(&a, "A2")], ["word", "FALSE"]);
    says("Insert › Tick box", &["empty"]);
}

#[test]
fn automatic_shows_a_date_as_a_number_and_plain_text_keeps_the_next_typing() {
    let mut a = sheet(&[("A1", "2008-09-26")]);
    assert_ne!(shown(&a, "A1"), "39717", "positive control: it shows as a date first");
    choose(&mut a, "A1", "Format › Number › Automatic");
    assert_eq!(shown(&a, "A1"), "39717");
    says("Format › Number › Automatic", &["date", "number"]);
    choose(&mut a, "B1", "Format › Number › Plain text");
    a.session.execute("cell.set", json!({"cell": "B1", "input": "007"})).unwrap();
    a.session.execute("cell.set", json!({"cell": "C1", "input": "007"})).unwrap();
    assert_eq!([shown(&a, "B1"), shown(&a, "C1")], ["007", "7"]);
    says("Format › Number › Plain text", &["type next", "007"]);
}

#[test]
fn clear_formatting_unmerges_and_keeps_the_contents() {
    let mut a = sheet(&[("A1", "word")]);
    choose(&mut a, "A1:B1", "Format › Text › Bold");
    choose(&mut a, "A1:B1", "Format › Merge cells › Merge all");
    let merges = |a: &SheetApp| a.session.active().unwrap().wb.active().unwrap().merges.len();
    assert!(bold(&a, "A1") && merges(&a) == 1, "positive control");
    choose(&mut a, "A1:B1", "Format › Clear formatting");
    assert!(!bold(&a, "A1") && merges(&a) == 0);
    assert_eq!(at(&a, "A1"), "word");
    says("Format › Clear formatting", &["unmerges", "contents stay"]);
}

#[test]
fn a_table_gets_a_header_row_when_there_is_none() {
    let mut a = sheet(&[("A1", "1"), ("A2", "2")]);
    choose(&mut a, "A1", "Format › Convert to table");
    let sh = a.session.active().unwrap().wb.active().unwrap();
    assert!(sh.tables[0].header_row && sh.tables[0].filter_button && sh.tables[0].banded_rows);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "A3")], ["Column1", "1", "2"]);
    says("Format › Convert to table", &["header row", "filter", "striped"]);
}

#[test]
fn sort_sheet_moves_whole_rows_and_spares_only_the_frozen_ones() {
    let cells = [("A1", "Name"), ("B1", "x"), ("A2", "Zoe"), ("B2", "y"), ("A3", "Al"), ("B3", "z")];
    let path = "Data › Sort sheet › Sort sheet by column {col} (A to Z)";
    let mut a = sheet(&cells);
    choose(&mut a, "A2", path);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "A3")], ["Al", "Name", "Zoe"], "a heading that is not frozen is sorted too");
    assert_eq!([at(&a, "B1"), at(&a, "B2"), at(&a, "B3")], ["z", "x", "y"], "whole rows");
    let mut a = sheet(&cells);
    a.session.execute("view.freezeTopRow", json!({})).unwrap();
    choose(&mut a, "A2", path);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "A3")], ["Name", "Al", "Zoe"]);
    says(path, &["whole rows", "frozen"]);
}

#[test]
fn sort_range_moves_just_the_selected_cells_or_the_whole_block() {
    let cells = [("A1", "Zoe"), ("B1", "z"), ("A2", "Al"), ("B2", "a")];
    let path = "Data › Sort range › Sort range by column {col} (A to Z)";
    let mut a = sheet(&cells);
    choose(&mut a, "A1:A2", path);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "B1"), at(&a, "B2")], ["Al", "Zoe", "z", "a"], "the next column stays");
    let mut a = sheet(&cells);
    choose(&mut a, "A1", path);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "B1"), at(&a, "B2")], ["Al", "Zoe", "a", "z"], "one cell: its whole block");
    says(path, &["selected cells", "block"]);
}

#[test]
fn randomise_leaves_the_formatting_where_it_is() {
    let cells: Vec<(String, String)> = (1..=30).map(|n| (format!("A{n}"), n.to_string())).collect();
    let mut a = sheet(&cells.iter().map(|(c, v)| (c.as_str(), v.as_str())).collect::<Vec<_>>());
    choose(&mut a, "A1", "Format › Text › Bold");
    choose(&mut a, "A1:A30", "Data › Randomise range");
    let now: Vec<String> = (1..=30).map(|n| at(&a, &format!("A{n}"))).collect();
    assert!(now.iter().enumerate().any(|(i, v)| *v != (i + 1).to_string()), "shuffled: {now:?}");
    assert!(bold(&a, "A1") && !(2..=30).any(|n| bold(&a, &format!("A{n}"))));
    says("Data › Randomise range", &["formatting stays"]);
}

#[test]
fn split_text_splits_the_first_column_at_tabs_and_nowhere_else() {
    let mut a = sheet(&[("A2", "c,d e")]);
    a.session.execute("range.setValues", json!({"range": "A1", "values": [["a\tb"]], "parse": false})).unwrap();
    choose(&mut a, "A1:A2", "Data › Split text to columns");
    assert_eq!([at(&a, "A1"), at(&a, "B1"), at(&a, "A2"), at(&a, "B2")], ["a", "b", "c,d e", ""]);
    says("Data › Split text to columns", &["first selected column", "tab"]);
}
