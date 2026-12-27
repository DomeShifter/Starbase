//! Card 408: every row of File › Download gives a file at the first click, with the right name and
//! content, however the row is reached (the menu, Search the menus, the test hook), and says
//! whether it holds the whole spreadsheet or only the open sheet.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use gridcraft_engine::Session;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use crate::shell::{Shell, entries, run_entry, run_entry_with, run_found};

/// What the browser was given: (file name, bytes).
type Got = Rc<RefCell<Vec<(String, Vec<u8>)>>>;
type Page = Harness<'static, (SheetApp, Shell)>;

const EXCEL: &str = "Microsoft Excel (.xlsx)";
const PDF: &str = "PDF document (.pdf)";
const HTML: &str = "Web page (.html)";
const CSV: &str = "Comma-separated values (.csv)";
/// Row, command, name ending, what the row says it holds.
const ROWS: [(&str, &str, &str, &str); 4] = [
    (EXCEL, "file.saveAs", "xlsx", "All sheets"),
    (PDF, "file.exportPdf", "pdf", "This sheet"),
    (HTML, "file.exportHtml", "html", "This sheet"),
    (CSV, "file.exportCsv", "csv", "This sheet"),
];

/// The web page's services: no save picker, a browser download. Two sheets, "Sales" open.
fn app(got: &Got) -> SheetApp {
    let got = got.clone();
    let download = move |name: &str, bytes: &[u8]| got.borrow_mut().push((name.to_string(), bytes.to_vec()));
    let mut app = SheetApp::new(Session::new(), Services { download: Some(Box::new(download)), ..Default::default() });
    let s = &mut app.session;
    s.execute("file.new", json!({})).unwrap();
    s.execute("home.insertSheet", json!({})).unwrap();
    s.execute("sheet.activate", json!({"sheet": 1})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "othersheet"})).unwrap();
    // Long enough that a PDF holding this sheet too needs more pages.
    s.execute("cell.set", json!({"cell": "A300", "input": "othersheet"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    for (cell, input) in [
        ("A1", "Name"),
        ("B1", "Price"),
        ("A2", "Smith, Ann"),
        ("B2", "1234.5"),
        ("A3", "the \"big\" one"),
        ("B3", "=B2*2"),
        ("A4", "two\nlines"),
        ("A5", "Zoë 東京 Łódź"),
        ("B5", "0.25"),
    ] {
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    s.execute("home.numberFormat", json!({"range": "B2:B3", "code": "#,##0.00"})).unwrap();
    s.execute("home.numberFormat", json!({"range": "B5", "code": "0%"})).unwrap();
    s.active_mut().unwrap().title = "Budget".into();
    app.fonts_ready = true;
    app
}

fn page(got: &Got) -> Page {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, (app, shell): &mut (SheetApp, Shell)| shell.ui(app, ui), (app(got), Shell::default()));
    h.run_steps(4);
    h
}

/// Opens File › Download with real clicks.
fn open_download(h: &mut Page) {
    h.get_by_label("File").click();
    h.run_steps(4);
    h.get_by_label_contains("Download").click();
    h.run_steps(4);
}

/// The one file handed to the browser, checked against the row's name ending and content.
fn check(got: &Got, row: &str, ext: &str, how: &str) {
    let files = got.borrow();
    assert_eq!(files.len(), 1, "{how}, {row}: exactly one file");
    let (name, bytes) = &files[0];
    assert_eq!(name, &format!("Budget.{ext}"), "{how}");
    let text = String::from_utf8_lossy(bytes);
    match ext {
        "csv" => assert_eq!(
            text,
            "\u{feff}Name,Price\r\n\"Smith, Ann\",\"1,234.50\"\r\n\"the \"\"big\"\" one\",\"2,469.00\"\r\n\"two\nlines\",\r\nZoë 東京 Łódź,25%\r\n",
            "{how}"
        ),
        "html" => {
            for want in ["<table", "Smith, Ann", "1,234.50", "2,469.00", "Zoë 東京 Łódź", "25%"] {
                assert!(text.contains(want), "{how}: the page has {want}");
            }
            assert!(!text.contains("othersheet"), "{how}: the open sheet only");
        }
        "pdf" => assert!(bytes.starts_with(b"%PDF-") && bytes.len() > 500, "{how}: a PDF of {} bytes", bytes.len()),
        _ => {
            let (wb, _) = gridcraft_engine::io::open_bytes(name, bytes).unwrap();
            assert_eq!(wb.sheets.len(), 2, "{how}: every sheet");
            let csv = gridcraft_engine::io::save_bytes(&wb, "back.csv").unwrap();
            assert!(String::from_utf8(csv).unwrap().contains("Zoë 東京 Łódź,25%"), "{how}: the cells read back");
        }
    }
}

#[test]
fn each_download_row_gives_its_file_at_the_first_click() {
    for (row, _, ext, _) in ROWS {
        let got = Got::default();
        let mut h = page(&got);
        open_download(&mut h);
        h.get_by_label_contains(row).click();
        h.run_steps(3);
        assert_eq!(h.state().0.message, None, "{row}: no message box");
        check(&got, row, ext, "menu");
    }
}

#[test]
fn search_the_menus_and_the_test_hook_download_too() {
    for (row, id, ext, _) in ROWS {
        let ctx = egui::Context::default();
        let got = Got::default();
        let mut a = app(&got);
        let found = entries().into_iter().find(|e| e.path == format!("File › Download › {row}")).unwrap();
        run_found(&mut a, &ctx, &found);
        assert_eq!(a.message, None, "{row}: no message box");
        check(&got, row, ext, "search");
        got.borrow_mut().clear();
        run_entry(&mut a, &ctx, id);
        check(&got, row, ext, "hook");
    }
}

/// Downloading reads the spreadsheet and changes nothing in it, whichever sheet is open.
#[test]
fn a_download_leaves_the_spreadsheet_as_it_was() {
    let got = Got::default();
    let mut h = page(&got);
    let cells = |h: &Page| gridcraft_engine::io::save_bytes(&h.state().0.session.active().unwrap().wb, "x.json").unwrap();
    let (before, steps) = (cells(&h), h.state().0.session.active().unwrap().undo.len());
    let ctx = h.ctx.clone();
    for (row, id, ..) in ROWS {
        run_entry(&mut h.state_mut().0, &ctx, id);
        h.run_steps(2);
        assert!(cells(&h) == before, "{row} changed the spreadsheet");
        assert_eq!(h.state().0.session.active().unwrap().undo.len(), steps, "{row} added an undo step");
    }
    // Positive control: the same read sees a change.
    h.state_mut().0.session.execute("cell.set", json!({"cell": "C1", "input": "x"})).unwrap();
    assert!(cells(&h) != before);
}

/// Text still being typed in a cell is in the file, as in the Excel download.
#[test]
fn a_cell_still_being_typed_is_in_the_file() {
    let ctx = egui::Context::default();
    for id in ["file.exportCsv", "file.exportHtml"] {
        let got = Got::default();
        let mut a = app(&got);
        a.session.execute("selection.set", json!({"range": "D1"})).unwrap();
        a.begin_edit(Some("typing".into()), false);
        run_entry(&mut a, &ctx, id);
        assert_eq!(a.message, None, "{id}");
        assert!(String::from_utf8_lossy(&got.borrow()[0].1).contains("typing"), "{id}");
    }
}

/// Asked for by name with a file path (a macro's or the hook's call), the command still writes there.
#[test]
fn a_named_path_is_written_not_downloaded() {
    let dir = std::env::temp_dir().join(format!("s408a-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("out.csv");
    let got = Got::default();
    run_entry_with(&mut app(&got), &egui::Context::default(), "file.exportCsv", json!({"path": path}));
    let written = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(written.starts_with("Name,Price\r\n"), "{written:?}");
    assert!(got.borrow().is_empty(), "nothing went to the browser");
}

/// The PDF is of the open sheet:the long second sheet adds no page unless it is asked for.
#[test]
fn the_pdf_holds_the_open_sheet_only() {
    let mut a = app(&Got::default());
    let mut pages = |p| a.session.execute("file.exportPdf", p).unwrap()["pages"].as_u64().unwrap();
    assert_eq!(pages(json!({})), 1);
    assert!(pages(json!({"sheets": "all"})) > 1, "the other sheet is long");
}

#[test]
fn each_download_row_says_what_is_in_the_file() {
    let got = Got::default();
    let mut h = page(&got);
    open_download(&mut h);
    let screen = h.ctx.content_rect();
    let mut widths = Vec::new();
    for (row, _, _, holds) in ROWS {
        let n = h.get_by_label_contains(row);
        let label = n.accesskit_node().label().unwrap_or_default().to_string();
        assert!(label.contains(holds), "{row} says {holds:?}: {label:?}");
        let r = n.rect();
        assert!(screen.contains_rect(r), "{row} is on screen: {r:?}");
        widths.push(r.width().round());
        // One line: the row is a single row high, and the label and the note leave a gap between
        // them inside the row's side padding (wrapping, clipping or overlap would close it).
        assert!(r.height() <= 32.5, "{row} is one line high: {r:?}");
        let painter = h.ctx.layer_painter(egui::LayerId::background());
        let words = painter.layout_no_wrap(row.to_string(), egui::FontId::proportional(crate::house::BODY), egui::Color32::WHITE);
        let note = painter.layout_no_wrap(holds.to_string(), egui::FontId::proportional(13.0), egui::Color32::WHITE);
        let gap = r.width() - 2.0 * 16.0 - words.size().x - note.size().x;
        eprintln!("download row gap {row}: {gap:.1} px");
        assert!(gap >= 8.0, "{row}: label and note stand apart on one line, gap {gap:.1} px in a {} px row", r.width());
    }
    assert!(widths.iter().all(|w| *w == widths[0]), "rows line up, none pushed wider by its words: {widths:?}");
}

/// Today's behaviour, kept on purpose: a CSV holds text as shown, so text that starts like a
/// formula is written as it is, with nothing put in front of it.
#[test]
fn text_that_looks_like_a_formula_is_written_as_shown() {
    let got = Got::default();
    let mut a = app(&got);
    a.session.execute("file.new", json!({})).unwrap();
    for (cell, input) in [("A1", "'=1+1"), ("A2", "'+44 20"), ("A3", "'-x"), ("A4", "'@name"), ("A5", "=1+1")] {
        a.session.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    run_entry(&mut a, &egui::Context::default(), "file.exportCsv");
    assert_eq!(String::from_utf8_lossy(&got.borrow()[0].1), "\u{feff}=1+1\r\n+44 20\r\n-x\r\n@name\r\n2\r\n");
}

/// The one file a row gives, from the menu's command.
fn file(app: &mut SheetApp, got: &Got, id: &str) -> (String, Vec<u8>) {
    got.borrow_mut().clear();
    run_entry(app, &egui::Context::default(), id);
    assert_eq!(app.message, None, "{id}: no message box");
    assert_eq!(got.borrow().len(), 1, "{id}: one file");
    got.borrow()[0].clone()
}

/// Card 412: a hidden row or column is not in the web page, in a sheet with and without a chart;
/// the CSV holds them, as before.
#[test]
fn a_web_page_leaves_out_hidden_rows_and_columns() {
    for chart in [false, true] {
        let got = Got::default();
        let mut a = app(&got);
        let s = &mut a.session;
        s.execute("cell.set", json!({"cell": "C1", "input": "Note"})).unwrap();
        s.execute("home.mergeCells", json!({"range": "B7:D7"})).unwrap();
        s.execute("cell.set", json!({"cell": "B7", "input": "across"})).unwrap();
        if chart {
            s.execute("insert.chart", json!({"range": "B2:B5", "type": "column", "at": "F2"})).unwrap();
        }
        let page = |a: &mut SheetApp| String::from_utf8(file(a, &got, "file.exportHtml").1).unwrap();
        let before = page(&mut a);
        assert_eq!(before.contains("<svg"), chart);
        for shown in ["Smith, Ann", ">Price<", "the &quot;big&quot; one", ">Note<", "colspan=\"3\">across"] {
            assert!(before.contains(shown), "chart {chart}: {shown} shows before: {before}");
        }
        a.session.execute("home.hideColumns", json!({"cols": "C:C"})).unwrap();
        a.session.execute("home.hideRows", json!({"rows": "3:3"})).unwrap();
        let after = page(&mut a);
        for hidden in [">Note<", "the &quot;big&quot; one"] {
            assert!(!after.contains(hidden), "chart {chart}: {hidden} is hidden: {after}");
        }
        for shown in ["Smith, Ann", ">Price<", "colspan=\"2\">across"] {
            assert!(after.contains(shown), "chart {chart}: {shown} still shows: {after}");
        }
        let csv = String::from_utf8(file(&mut a, &got, "file.exportCsv").1).unwrap();
        assert!(csv.contains("Name,Price,Note") && csv.contains("\"the \"\"big\"\" one\""), "{csv}");
    }
}

#[test]
fn a_line_break_in_a_cell_is_one_in_the_web_page_and_text_stays_text() {
    let got = Got::default();
    let mut a = app(&got);
    a.session.execute("cell.set", json!({"cell": "D1", "input": "<script>alert(1)</script>"})).unwrap();
    let html = String::from_utf8(file(&mut a, &got, "file.exportHtml").1).unwrap();
    assert!(html.contains(">two<br>lines</td>"), "{html}");
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;") && !html.contains("<script"), "{html}");
}

/// Excel needs the mark at the start to read accented letters; our own Open takes it off again.
#[test]
fn a_csv_starts_with_a_byte_order_mark_that_open_takes_off() {
    let got = Got::default();
    let mut a = app(&got);
    let (name, bytes) = file(&mut a, &got, "file.exportCsv");
    assert!(bytes.starts_with(b"\xEF\xBB\xBFName,"));
    a.session.execute("file.open", json!({"name": name, "base64": gridcraft_engine::io::base64_encode(&bytes)})).unwrap();
    let cell = |a: &SheetApp, at: &str| a.session.active().unwrap().wb.sheet(0).unwrap().value(gridcraft_engine::core::CellRef::parse(at).unwrap());
    assert_eq!(cell(&a, "A1"), gridcraft_engine::core::Value::text("Name"));
    assert_eq!(cell(&a, "A5"), gridcraft_engine::core::Value::text("Zoë 東京 Łódź"));

    a.session.execute("file.new", json!({})).unwrap();
    let (name, empty) = file(&mut a, &got, "file.exportCsv");
    assert_eq!(empty, b"\xEF\xBB\xBF", "an empty sheet");
    a.session.execute("file.open", json!({"name": name, "base64": gridcraft_engine::io::base64_encode(&empty)})).unwrap();
    assert_eq!(cell(&a, "A1"), gridcraft_engine::core::Value::Empty);
}

/// Card 411: only a real file ending is taken off the name, in all four rows.
#[test]
fn a_dot_in_the_name_stays_in_the_file_name() {
    let got = Got::default();
    let mut a = app(&got);
    for (title, stem) in [
        ("Budget 2.5", "Budget 2.5"),
        ("v1.2.final", "v1.2.final"),
        ("Report.xlsx", "Report"),
        ("Report.xlsx.xlsx", "Report.xlsx"),
        (".hidden", ".hidden"),
        ("a.b.csv", "a.b"),
        ("Budget", "Budget"),
        ("Żółć 東京 2.5", "Żółć 東京 2.5"),
    ] {
        a.session.active_mut().unwrap().title = title.into();
        for (_, id, ext, _) in ROWS {
            assert_eq!(file(&mut a, &got, id).0, format!("{stem}.{ext}"), "{title:?}");
        }
    }
}

/// The engine has its own list of endings: it must know every spreadsheet ending the shared
/// table has, or such a name would keep it ("Report.ods.csv").
#[test]
fn every_spreadsheet_ending_of_ours_is_taken_off() {
    let got = Got::default();
    let mut a = app(&got);
    let ours = starbase_templates::kinds::TABLE.iter().filter(|(_, k)| *k == starbase_templates::kinds::FileKind::Sheet);
    let mut seen = 0;
    for (end, _) in ours {
        a.session.active_mut().unwrap().title = format!("Budget 2.5{end}");
        assert_eq!(file(&mut a, &got, "file.exportCsv").0, "Budget 2.5.csv", "{end}");
        seen += 1;
    }
    assert!(seen >= 5, "{seen} endings");
}
