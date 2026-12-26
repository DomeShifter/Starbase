//! The pointer check itself (card 559): it sees each fault it is there for and nothing else.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{CursorIcon, Sense, vec2};
use egui_kittest::Harness;

use super::pointer_check::{not_arrow, pointer_check};

/// What the check says of `ui`: the controls it looked at, or its complaint.
fn check(ui: impl FnMut(&mut egui::Ui) + 'static, copyable: &'static [&'static str]) -> Result<Vec<String>, String> {
    let mut h = Harness::builder().with_size(vec2(400.0, 300.0)).build_ui(ui);
    h.run_steps(2);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pointer_check(&mut h, egui::Rect::EVERYTHING, copyable)))
        .map_err(|e| e.downcast_ref::<String>().cloned().unwrap_or_default())
}

#[test]
fn pointer_check_passes_arrows_fields_and_links() {
    let mut words = String::new();
    let seen = check(
        move |ui| {
            let _ = ui.button("Save");
            let _ = ui.link("Read more");
            let name = ui.add(egui::Label::new("Name").selectable(false));
            ui.text_edit_singleline(&mut words).labelled_by(name.id);
        },
        &[],
    )
    .unwrap();
    assert_eq!(seen, ["Save", "Read more", "Name"], "the last is the field: plain words take no click");
}

#[test]
fn pointer_check_names_every_wrong_pointer_at_once() {
    let said = check(
        |ui| {
            let _ = ui.button("Cancel").on_hover_cursor(CursorIcon::Text);
            let _ = ui.button("Send").on_hover_cursor(CursorIcon::PointingHand);
            ui.add(egui::Label::new("A title").selectable(true));
        },
        &[],
    )
    .unwrap_err();
    for part in ["text cursor over Button \"Cancel\"", "hand over Button \"Send\"", "text cursor over Label \"A title\""] {
        assert!(said.contains(part), "{part} is missing from: {said}");
    }
}

#[test]
fn pointer_check_allows_words_meant_to_be_copied() {
    let seen = check(|ui| drop(ui.add(egui::Label::new("ABC-123").selectable(true))), &["ABC-123"]).unwrap();
    assert_eq!(seen, ["ABC-123"]);
}

/// Card 559 itself: a click-only button over a page that takes drags. egui counts both as under
/// the pointer, and the page, which sets its pointer last, wins.
#[test]
fn pointer_check_sees_a_page_shining_through_a_button() {
    let said = check(
        |ui| {
            let page = ui.interact(ui.max_rect(), ui.scope_id().with("page"), Sense::click_and_drag());
            let _ = ui.button("Comment");
            if page.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
        },
        &[],
    )
    .unwrap_err();
    assert!(said.contains("text cursor over Button \"Comment\""), "{said}");
}

#[test]
fn pointer_check_leaves_out_what_is_off_or_covered() {
    let seen = check(
        |ui| {
            ui.add_enabled(false, egui::Button::new("Off"));
            let under = ui.button("Under");
            let _ = ui.button("Free");
            egui::Area::new(egui::Id::unique("cover")).fixed_pos(under.rect.min - vec2(2.0, 2.0)).show(ui.ctx(), |ui| {
                ui.allocate_exact_size(under.rect.size() + vec2(4.0, 4.0), Sense::click_and_drag());
            });
        },
        &[],
    )
    .unwrap();
    assert_eq!(seen, ["Free"]);
}

/// Looking at nothing is a failure, not a pass, and it says what it could not look at.
#[test]
fn pointer_check_never_passes_blind() {
    let said = check(|ui| drop(ui.add(egui::Label::new("Only words").selectable(false))), &[]).unwrap_err();
    assert!(said.contains("looked at nothing"), "{said}");
    let said = check(
        |ui| {
            let under = ui.button("Under");
            egui::Area::new(egui::Id::unique("cover")).fixed_pos(under.rect.min - vec2(2.0, 2.0)).show(ui.ctx(), |ui| {
                ui.allocate_exact_size(under.rect.size() + vec2(4.0, 4.0), Sense::click_and_drag());
            });
        },
        &[],
    )
    .unwrap_err();
    assert!(said.contains("under something else: [\"Under\"]") && said.contains("without a name: ["), "{said}");
    let mut h = Harness::builder().with_size(vec2(400.0, 300.0)).build_ui(|ui| drop(ui.button("Save")));
    let blind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| not_arrow(&mut h, egui::Rect::NOTHING, &[], 9.0)));
    assert!(blind.is_err(), "an area with no point in it");
}
