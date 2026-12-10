//! Card 321: a wrapped cell's row grows to two lines only when its text does not fit the column
//! as the grid draws it. The row is measured with the front end's own text measure, the one the
//! grid draws with, so the two can't drift apart (Calibri is drawn narrower than Roboto).

use egui::vec2;
use egui_kittest::Harness;
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

const TEXT: &str = "KLEVV CRAS C925 / C925G";

fn harness() -> Harness<'static, SheetApp> {
    let mut session = Session::new();
    session.new_workbook();
    let app = SheetApp::new(session, Services::default());
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut SheetApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    h
}

fn run(h: &mut Harness<'static, SheetApp>, cmd: &str, p: serde_json::Value) {
    h.state_mut().session.execute(cmd, p).unwrap();
    h.run_steps(2);
}

/// Width the grid draws TEXT at in A1's font, laid out directly by egui (not through the engine).
fn drawn_width(h: &Harness<'static, SheetApp>) -> f32 {
    let wb = &h.state().session.active().unwrap().wb;
    let font = wb.styles.get(wb.active().unwrap().style_id(CellRef::new(0, 0))).font.clone();
    let id = egui::FontId::new(font.size * 96.0 / 72.0, gridcraft_ui_egui::theme::cell_family(&font.name, font.bold, font.italic));
    h.ctx.fonts_mut(|f| f.layout_no_wrap(TEXT.to_string(), id, egui::Color32::BLACK)).size().x
}

fn row_height_with_column(h: &mut Harness<'static, SheetApp>, width: f32) -> f32 {
    run(h, "home.columnWidth", json!({"cols": "A:A", "width": width}));
    // A fresh write each time, so the row is fitted again at this width.
    run(h, "range.setValues", json!({"range": "A1", "values": [["x"]]}));
    run(h, "range.setValues", json!({"range": "A1", "values": [[TEXT]]}));
    h.state().session.active().unwrap().wb.active().unwrap().row_height(0)
}

fn check(font: &str, size: u32, zoom: u32) {
    let mut h = harness();
    run(&mut h, "view.zoom", json!({"percent": zoom}));
    run(&mut h, "home.fontName", json!({"range": "A1", "name": font}));
    run(&mut h, "home.fontSize", json!({"range": "A1", "size": size}));
    run(&mut h, "home.wrapText", json!({"range": "A1", "on": true}));
    let drawn = drawn_width(&h);
    let one = h.state().session.active().unwrap().wb.active().unwrap().row_height(1);
    let fit = row_height_with_column(&mut h, (drawn + 6.0).ceil() + 4.0);
    assert_eq!(fit, one, "{font} {size} at {zoom}%: text {drawn} px fits with 4 px to spare, the row must stay one line");
    let narrow = row_height_with_column(&mut h, (drawn + 6.0).floor() - 4.0);
    assert!(
        narrow > one + 10.0,
        "{font} {size} at {zoom}%: 4 px too narrow ({drawn} px text), the row must be two lines (got {narrow}, one line {one})"
    );
}

#[test]
fn calibri_11_row_fits_the_drawn_text() {
    check("Calibri", 11, 100);
}

#[test]
fn roboto_10_row_fits_the_drawn_text() {
    check("Roboto", 10, 100);
}

#[test]
fn calibri_11_row_fits_the_drawn_text_at_zoom_125() {
    check("Calibri", 11, 125);
}

#[test]
fn roboto_10_row_fits_the_drawn_text_at_zoom_125() {
    check("Roboto", 10, 125);
}

// Faces the kittest build draws differently from Roboto (a narrower serif, a wider monospace):
// the engine's own Roboto table can't pass these, only the grid's own measure can.
#[test]
fn serif_11_row_fits_the_drawn_text() {
    check("Times New Roman", 11, 100);
}

#[test]
fn monospace_10_row_fits_the_drawn_text() {
    check("Courier New", 10, 100);
}

#[test]
fn serif_11_row_fits_the_drawn_text_at_zoom_125() {
    check("Times New Roman", 11, 125);
}
