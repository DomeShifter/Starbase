//! The shared text boxes carry an accessible name (their hint), so screen readers and kittest's
//! accessibility check (left ON here) can tell them apart (card 290).
use super::*;
use crate::half_written::WindowField;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

#[test]
fn every_shared_text_box_is_found_by_its_label_with_the_check_on() {
    let mut text = [String::new(), String::new(), String::new(), String::new()];
    let mut h = Harness::builder().with_size(egui::vec2(500.0, 400.0)).build_ui(move |ui| {
        let look = Look::LIGHT;
        let [a, b, c, d] = &mut text;
        text_field(ui, &look, "a", &mut WindowField(a), "Folder name");
        password_field(ui, &look, "b", &mut WindowField(b), "Secret word");
        text_area(ui, &look, "c", &mut WindowField(c), "Add a note");
        search_field(ui, &look, "d", d, "Search files");
    });
    h.run();
    for name in ["Folder name", "Secret word", "Add a note", "Search files"] {
        h.get_by_label(name).click();
        h.run();
        h.get_by_label(name).type_text("x");
        h.run();
        assert!(h.get_by_label(name).value().is_some(), "{name} has a value");
    }
}

#[test]
fn a_field_drawn_in_place_has_a_name_too() {
    let mut text = String::new();
    let mut h = Harness::builder().with_size(egui::vec2(300.0, 100.0)).build_ui(move |ui| {
        let r = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(200.0, 28.0));
        line_field_at(ui, &Look::LIGHT, r, &mut WindowField(&mut text), egui::Id::unique("tile"), 14.0, "Name this tile");
    });
    h.run();
    h.get_by_label("Name this tile");
}
