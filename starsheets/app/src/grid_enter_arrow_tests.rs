//! Card 396 slice 2: the question left open by slice 1. A fast typist can send Enter and an arrow
//! key in the same frame while a cell is being typed into. Does the typed text survive?
use egui::vec2;
use gridcraft_engine::core::CellRef;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

fn harness() -> egui_kittest::Harness<'static, SheetApp> {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), Services::default());
    app.session.execute("file.new", json!({})).unwrap();
    app.fonts_ready = true;
    app.session.execute("selection.set", json!({"cell": "B2"})).unwrap();
    let mut h =
        egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).allow_missing_glyphs().with_accessibility_check(false).build_ui_state(
            |ui, app: &mut SheetApp| {
                app.ui(ui);
            },
            app,
        );
    egui_extras::install_image_loaders(&h.ctx);
    starbase_design::fonts::install_shared_faces(&h.ctx);
    h.run_steps(4);
    h
}

fn key(k: egui::Key) -> egui::Event {
    egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

fn text_at(h: &egui_kittest::Harness<'_, SheetApp>, cell: &str) -> Option<String> {
    let d = h.state().session.active()?;
    d.wb.active()?.value(CellRef::parse(cell).unwrap()).as_text().map(str::to_string)
}

/// Types "hello" into B2, then sends the given keys together in ONE frame.
fn typed_then(keys: &[egui::Key]) -> egui_kittest::Harness<'static, SheetApp> {
    let mut h = harness();
    h.state_mut().begin_edit(Some("hello".to_string()), false);
    h.run_steps(3);
    assert!(h.state().editor.is_some(), "the cell is being typed into (positive control)");
    assert_eq!(h.state().editor.as_ref().map(|e| e.text.as_str()), Some("hello"));
    h.input_mut().events.extend(keys.iter().copied().map(key));
    h.run_steps(4);
    h
}

#[test]
fn enter_then_arrow_in_one_frame_keeps_the_typed_text() {
    let h = typed_then(&[egui::Key::Enter, egui::Key::ArrowRight]);
    assert!(h.state().editor.is_none(), "the edit was ended");
    assert_eq!(text_at(&h, "B2").as_deref(), Some("hello"), "typed text must not be lost");
}

#[test]
fn arrow_then_enter_in_one_frame_keeps_the_typed_text() {
    let h = typed_then(&[egui::Key::ArrowDown, egui::Key::Enter]);
    assert!(h.state().editor.is_none(), "the edit was ended");
    assert_eq!(text_at(&h, "B2").as_deref(), Some("hello"), "typed text must not be lost");
}

#[test]
fn enter_alone_keeps_the_typed_text_as_the_control() {
    let h = typed_then(&[egui::Key::Enter]);
    assert!(h.state().editor.is_none());
    assert_eq!(text_at(&h, "B2").as_deref(), Some("hello"));
}
