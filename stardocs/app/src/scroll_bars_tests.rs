//! Docs' scroll bars show whenever something doesn't fit, wherever the pointer is: File > Print
//! showed its bar only with the mouse over the settings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::json;

use crate::shell_tests::{Win, steps, window};

/// The upright bars' handles in the last frame.
fn handles(h: &Harness<'static, Win>) -> Vec<egui::Rect> {
    let want = starbase_design::ui::scroll_handle(&h.ctx.global_style().visuals);
    let width = starbase_design::ui::scroll_style().bar_width;
    let found = h.output().shapes.iter().filter_map(|c| match &c.shape {
        egui::Shape::Rect(r) if r.fill == want && (r.rect.width() - width).abs() < 0.1 && r.rect.height() >= 24.0 => Some(r.rect),
        _ => None,
    });
    found.collect()
}

fn print_page(height: f32) -> Harness<'static, Win> {
    let mut h = window(1200.0);
    h.set_size(egui::vec2(1200.0, height));
    h.state_mut().app.run("file.print", json!({})).unwrap();
    steps(&mut h, 4);
    // Over the preview, far from the settings.
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(1100.0, height / 2.0)));
    steps(&mut h, 4);
    assert!(h.state().app.ui.backstage, "the Print page is open");
    h
}

#[test]
fn the_print_settings_show_their_bar_with_the_pointer_elsewhere() {
    let h = print_page(600.0);
    let bars = handles(&h);
    assert_eq!(bars.len(), 1, "one bar, the settings': {bars:?}");
    let button = h.get(By::new().label("Save these pages as PDF…")).rect();
    assert!(button.right() <= bars[0].left(), "the bar covers no control: {button:?} {bars:?}");
}

#[test]
fn the_print_settings_have_no_bar_when_they_fit() {
    assert_eq!(handles(&print_page(1800.0)), []);
}
