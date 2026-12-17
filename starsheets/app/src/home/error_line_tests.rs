//! Card 324: the red error line under Drive's bar says "Dismiss", never "OK", and Dismiss clears it.

use egui::vec2;
use egui_kittest::kittest::Queryable;

use super::*;

#[test]
fn the_error_line_says_dismiss_and_clears() {
    let mut home = Home { accounts: true, space: "me".into(), ..Default::default() };
    home.error = Some("Move items from a shared drive separately from your other files".into());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.main_ui(ui);
            })
        },
        home,
    );
    h.run();
    assert!(h.query_by_label("OK").is_none(), "no OK button on the error line");
    h.get_by_label("Dismiss").click();
    h.run();
    assert!(h.state().error.is_none(), "Dismiss clears the error");
}
