//! Card 396 slices 3 and 4: the sentences whose words are easy to get wrong ("only", "every", "the
//! rest stays") against what the menu row really does: each test runs the row the menu runs and
//! checks the sheet, then the words that say so. A command that changes breaks its sentence here.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::core::CellRef;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use crate::menu_help::describe;
use crate::merge::MergeGuard;
use crate::shell::{Shell, entries, run_found};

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

type Page = Harness<'static, (SheetApp, Shell, MergeGuard)>;

/// Chooses a row that may ask first, on a page that draws its question, and says whether it asked.
fn choose_asking(cells: &[(&str, &str)], range: &str, path: &str) -> (Page, bool) {
    let mut app = sheet(&[]);
    app.fonts_ready = true;
    // Text goes in as it is: a tab stays in its cell.
    for (cell, v) in cells {
        app.session.execute("range.setValues", json!({"range": cell, "values": [[v]], "parse": v.starts_with('=')})).unwrap();
    }
    app.session.execute("selection.set", json!({"range": range})).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1600.0, 900.0)).allow_missing_glyphs().build_ui_state(
        |ui, (app, shell, guard): &mut (SheetApp, Shell, MergeGuard)| {
            shell.ui(app, ui);
            let ctx = ui.ctx().clone();
            guard.ui(app, &ctx);
        },
        (app, Shell::default(), MergeGuard::default()),
    );
    h.run_steps(4);
    let e = entries().into_iter().find(|e| e.path == path).unwrap_or_else(|| panic!("no menu row {path}"));
    let ctx = h.ctx.clone();
    run_found(&mut h.state_mut().0, &ctx, &e);
    h.run_steps(6);
    let asked = h.query_by_label("Heads up!").is_some();
    (h, asked)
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
fn clear_formatting_keeps_the_contents_and_does_not_always_unmerge() {
    let path = "Format › Clear formatting";
    let merges = |a: &SheetApp| a.session.active().unwrap().wb.active().unwrap().merges.len();
    for (with_bold, left) in [(true, 0), (false, 1)] {
        let mut a = sheet(&[("A1", "word")]);
        if with_bold {
            choose(&mut a, "A1:B1", "Format › Text › Bold");
        }
        a.session.execute("home.mergeCells", json!({"range": "A1:B1"})).unwrap();
        assert!(bold(&a, "A1") == with_bold && merges(&a) == 1, "positive control");
        choose(&mut a, "A1:B1", path);
        assert!(!bold(&a, "A1"));
        assert_eq!(merges(&a), left, "bold first: {with_bold}");
        assert_eq!(at(&a, "A1"), "word");
    }
    says(path, &["Resets", "what the cells hold stays"]);
    assert!(!describe(path).unwrap().contains("merge"), "it unmerges only sometimes, so it promises nothing");
}

#[test]
fn a_total_takes_the_selected_cells_or_the_numbers_up_to_a_cell_without_one() {
    for f in ["SUM", "AVERAGE", "COUNT", "MAX", "MIN"] {
        let path = format!("Insert › Function › {f}");
        let column = [("A1", "1"), ("A3", "3"), ("A4", "5")];
        let mut a = sheet(&column);
        choose(&mut a, "A5", &path);
        assert_eq!(at(&a, "A5"), format!("={f}(A3:A4)"), "above, up to the empty A2");
        let mut a = sheet(&column);
        choose(&mut a, "A1:A4", &path);
        assert_eq!(at(&a, "A5"), format!("={f}(A1:A4)"), "the selected cells, the gap too");
        let mut a = sheet(&[("A1", "1"), ("C1", "3"), ("D1", "5")]);
        choose(&mut a, "E1", &path);
        assert_eq!(at(&a, "E1"), format!("={f}(C1:D1)"), "left, up to the empty B1");
        let mut a = sheet(&[("A1", "1"), ("A2", "word"), ("A3", "3"), ("A4", "5")]);
        choose(&mut a, "A5", &path);
        assert_eq!(at(&a, "A5"), format!("={f}(A3:A4)"), "a word stops it as well as an empty cell");
        says(&path, &["above or left", "up to a gap"]);
    }
}

#[test]
fn a_total_of_several_columns_or_rows_is_one_for_each() {
    for f in ["SUM", "AVERAGE", "COUNT", "MAX", "MIN"] {
        let path = format!("Insert › Function › {f}");
        let block = [("A1", "1"), ("B1", "2"), ("A2", "3"), ("B2", "4")];
        let mut a = sheet(&block);
        choose(&mut a, "A1:B2", &path);
        assert_eq!([at(&a, "A3"), at(&a, "B3")], [format!("={f}(A1:A2)"), format!("={f}(B1:B2)")], "one below each column");
        let mut a = sheet(&block);
        choose(&mut a, "A1:B1", &path);
        assert_eq!([at(&a, "C1"), at(&a, "C2")], [format!("={f}(A1:B1)"), String::new()], "one row: right of it");
        let mut a = sheet(&block);
        choose(&mut a, "A1:C2", &path);
        assert_eq!([at(&a, "C1"), at(&a, "C2")], [format!("={f}(A1:B1)"), format!("={f}(A2:B2)")], "an empty last column: one for each row");
        says(&path, &["in each selected column or row"]);
    }
}

#[test]
fn a_chart_takes_the_selected_cells_or_the_block_round_one_cell() {
    let path = "Insert › Chart";
    for (range, whole) in [("A1", true), ("A1:A2", false)] {
        let mut a = sheet(&[("A1", "1"), ("B1", "2"), ("A2", "3"), ("B2", "4"), ("A3", "5"), ("B3", "6")]);
        a.session.execute("selection.set", json!({"range": range})).unwrap();
        let ctx = egui::Context::default();
        let e = entries().into_iter().find(|e| e.path == path).unwrap();
        run_found(&mut a, &ctx, &e);
        let mut panel = crate::chartpanel::ChartPanel::default();
        panel.intercept(&mut a, &ctx);
        assert!(a.message.is_none(), "{:?}", a.message);
        let charts = &a.session.active().unwrap().wb.active().unwrap().charts;
        assert_eq!(charts.len(), 1, "{range}");
        let refs: String = charts[0].series.iter().map(|s| format!("{} ", s.values)).collect();
        assert_eq!((refs.contains("$B$"), refs.contains("$3")), (whole, whole), "{range} charts {refs}");
    }
    says(path, &["selected cells", "block you are in", "opens a panel"]);
}

#[test]
fn smart_fill_follows_the_pattern_in_the_empty_cells_of_its_column() {
    let mut a =
        sheet(&[("A1", "Ada Lovelace"), ("B1", "Ada"), ("A2", "Alan Turing"), ("B2", "Alan"), ("A3", "Grace Hopper"), ("A4", "Mary Shelley")]);
    choose(&mut a, "B3", "Tools › Suggestion controls › Smart Fill");
    assert_eq!(["B1", "B2", "B3", "B4", "B5"].map(|c| at(&a, c)), ["Ada", "Alan", "Grace", "Mary", ""]);
    assert_eq!([at(&a, "A3"), at(&a, "C3")], ["Grace Hopper", ""], "only this column");
    says("Tools › Suggestion controls › Smart Fill", &["empty cells in this column", "pattern"]);
}

#[test]
fn merging_keeps_the_first_value_and_asks_before_losing_others() {
    let several = [("B1", "two"), ("A2", "three"), ("B2", "four")];
    for (how, one, kept) in
        [("all", "into one", ["two", ""]), ("vertically", "each column", ["three", "two"]), ("horizontally", "each row", ["two", ""])]
    {
        let path = format!("Format › Merge cells › Merge {how}");
        let (h, asked) = choose_asking(&several, "A1:B2", &path);
        assert!(asked, "{path}: no question");
        assert_eq!([at(&h.state().0, "A1"), at(&h.state().0, "B1")], ["", "two"], "{path}: nothing changes before the answer");
        let mut h = h;
        h.get_by_label("Merge").click();
        h.run_steps(6);
        assert_eq!([at(&h.state().0, "A1"), at(&h.state().0, "B1")], kept, "{path}: the first value, not the empty first cell");
        let (h, asked) = choose_asking(&[("B2", "lone")], "A1:B2", &path);
        assert!(!asked, "{path}: nothing is lost, so nothing to ask");
        assert!(["A1", "B1", "A2"].iter().any(|c| at(&h.state().0, c) == "lone"), "{path}: a lone value is kept");
        says(&path, &[one, "keeps the first value", "asks before losing others"]);
    }
}

/// What each download holds of a sheet with a hidden row and column, the row as a click on it runs.
#[test]
fn downloads_hold_or_leave_out_hidden_rows_and_columns_as_they_say() {
    let got: Rc<RefCell<Vec<Vec<u8>>>> = Rc::default();
    let keep = got.clone();
    let download = move |_: &str, bytes: &[u8]| keep.borrow_mut().push(bytes.to_vec());
    let mut a = SheetApp::new(gridcraft_engine::Session::new(), Services { download: Some(Box::new(download)), ..Default::default() });
    a.session.execute("file.new", json!({})).unwrap();
    for (cell, v) in [("A1", "shown"), ("C1", "hiddencol"), ("A2", "hiddenrow"), ("A300", "last")] {
        a.session.execute("cell.set", json!({"cell": cell, "input": v})).unwrap();
    }
    let pages = |a: &mut SheetApp| a.session.execute("file.exportPdf", json!({})).unwrap()["pages"].as_u64().unwrap();
    a.session.execute("cell.set", json!({"cell": "AZ1", "input": "far right"})).unwrap();
    let whole = pages(&mut a);
    a.session.execute("home.hideColumns", json!({"cols": "C:AZ"})).unwrap();
    let narrow = pages(&mut a);
    a.session.execute("home.hideRows", json!({"rows": "2:299"})).unwrap();
    assert!(whole > narrow && narrow > 1 && pages(&mut a) == 1, "hidden columns, then rows, take no room in the PDF: {whole}, {narrow}");

    let mut file = |row: &str| {
        got.borrow_mut().clear();
        choose(&mut a, "A1", &format!("File › Download › {row}"));
        assert_eq!(got.borrow().len(), 1, "{row}: one file");
        got.borrow()[0].clone()
    };
    let (wb, _) = gridcraft_engine::io::open_bytes("t.xlsx", &file("Microsoft Excel (.xlsx)")).unwrap();
    let sh = wb.sheet(0).unwrap();
    let text = |c: &str| sh.input_text(CellRef::parse(c).unwrap());
    assert_eq!([text("C1"), text("A2")], ["hiddencol", "hiddenrow"]);
    assert!(sh.is_col_hidden(2) && sh.is_row_hidden(1), "still hidden in Excel");
    let page = String::from_utf8(file("Web page (.html)")).unwrap();
    assert!(page.contains("shown") && !page.contains("hiddencol") && !page.contains("hiddenrow"), "{page}");
    let csv = String::from_utf8(file("Comma-separated values (.csv)")).unwrap();
    assert!(csv.contains("shown") && csv.contains("hiddencol") && csv.contains("hiddenrow"), "{csv}");

    says("File › Download › Microsoft Excel (.xlsx)", &["all sheets", "hidden rows and columns come too, still hidden"]);
    for row in ["PDF document (.pdf)", "Web page (.html)"] {
        says(&format!("File › Download › {row}"), &["hidden rows and columns are left out"]);
    }
    says("File › Download › Comma-separated values (.csv)", &["with its hidden rows and columns"]);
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
fn sort_range_moves_just_the_selected_cells_or_the_whole_block_or_table() {
    let cells = [("A1", "Zoe"), ("B1", "z"), ("A2", "Al"), ("B2", "a")];
    let path = "Data › Sort range › Sort range by column {col} (A to Z)";
    let mut a = sheet(&cells);
    choose(&mut a, "A1:A2", path);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "B1"), at(&a, "B2")], ["Al", "Zoe", "z", "a"], "the next column stays");
    let mut a = sheet(&cells);
    choose(&mut a, "A1", path);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "B1"), at(&a, "B2")], ["Al", "Zoe", "a", "z"], "one cell: its whole block");
    let mut a = sheet(&[("A1", "Name"), ("B1", "Age"), ("A2", "Zoe"), ("B2", "1"), ("A3", "Al"), ("B3", "2")]);
    a.session.execute("insert.table", json!({"range": "A1:B3", "header": true})).unwrap();
    assert_eq!(a.session.active().unwrap().wb.active().unwrap().tables.len(), 1, "positive control");
    choose(&mut a, "A2:A3", path);
    assert_eq!(
        [at(&a, "A2"), at(&a, "A3"), at(&a, "B2"), at(&a, "B3")],
        ["Al", "Zoe", "2", "1"],
        "in a table: all of it, not just the selected cells"
    );
    let down = "Data › Sort range › Sort range by column {col} (Z to A)";
    let cells = [("A1", "Al"), ("B1", "a"), ("A2", "Zoe"), ("B2", "z")];
    let mut a = sheet(&cells);
    choose(&mut a, "A1:A2", down);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "B1"), at(&a, "B2")], ["Zoe", "Al", "a", "z"], "Z first, the next column stays");
    let mut a = sheet(&cells);
    choose(&mut a, "A1", down);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "B1"), at(&a, "B2")], ["Zoe", "Al", "z", "a"], "one cell: its whole block");
    let mut a = sheet(&[("A1", "1"), ("A2", "10"), ("A3", "2")]);
    choose(&mut a, "A1:A3", down);
    assert_eq!([at(&a, "A1"), at(&a, "A2"), at(&a, "A3")], ["10", "2", "1"], "largest first");
    says(path, &["smallest or A first"]);
    says(down, &["largest or Z first"]);
    for order in ["A to Z", "Z to A"] {
        says(&format!("Data › Sort range › Sort range by column {{col}} ({order})"), &["selected cells", "table", "one cell", "the whole block"]);
    }
}

#[test]
fn removing_duplicates_works_on_the_selected_cells_or_the_whole_block_or_table() {
    let path = "Data › Data clean-up › Remove duplicates";
    let cells = [("A1", "Name"), ("B1", "N"), ("A2", "Al"), ("B2", "1"), ("A3", "Al"), ("B3", "2"), ("A4", "Al"), ("B4", "1")];
    let column = |a: &SheetApp, c: &str| [2, 3, 4].map(|r| at(a, &format!("{c}{r}")));
    // Column A alone repeats twice; whole rows repeat once.
    let mut a = sheet(&cells);
    choose(&mut a, "A2:A4", path);
    assert_eq!((column(&a, "A"), column(&a, "B")), (["Al", "", ""].map(String::from), ["1", "2", "1"].map(String::from)), "just the selected cells");
    let mut a = sheet(&cells);
    choose(&mut a, "A2", path);
    assert_eq!(
        (column(&a, "A"), column(&a, "B")),
        (["Al", "Al", ""].map(String::from), ["1", "2", ""].map(String::from)),
        "one cell: its whole block"
    );
    let mut a = sheet(&cells);
    a.session.execute("insert.table", json!({"range": "A1:B4", "header": true})).unwrap();
    choose(&mut a, "A2:A4", path);
    assert_eq!((column(&a, "A"), column(&a, "B")), (["Al", "Al", ""].map(String::from), ["1", "2", ""].map(String::from)), "in a table: all of it");
    says(path, &["selected cells", "table", "one cell", "the whole block"]);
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
fn split_text_splits_the_first_column_at_tabs_keeps_formulas_and_asks_first() {
    let path = "Data › Split text to columns";
    let (h, asked) = choose_asking(&[("A1", "a\tb"), ("A2", "c,d e"), ("A3", "=1/3"), ("C1", "x\ty")], "A1:C3", path);
    let a = &h.state().0;
    assert!(!asked, "B1 is empty, so nothing to ask");
    assert_eq!([at(a, "A1"), at(a, "B1"), at(a, "A2"), at(a, "B2")], ["a", "b", "c,d e", ""]);
    assert_eq!([at(a, "A3"), at(a, "C1")], ["=1/3", "x\ty"], "a formula stays one, and only the first column is split");
    let (h, asked) = choose_asking(&[("A1", "a\tb"), ("B1", "mine")], "A1", path);
    assert!(asked, "B1 is filled: no question");
    assert_eq!([at(&h.state().0, "A1"), at(&h.state().0, "B1")], ["a\tb", "mine"], "nothing changes before the answer");
    says(path, &["first selected column", "tab", "keeps formulas", "asks before replacing"]);
}
