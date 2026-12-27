//! The boxes of the details window (card 628), and what its buttons are; what an app does with it is tested there.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "tests")]

use super::*;
use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

#[test]
fn a_box_holds_one_line_and_255_characters() {
    let mut s = String::new();
    let mut b = OneLine(&mut s);
    assert_eq!(b.insert_text("a\r\nb\nc\td\u{2029}e\u{7}", CharIndex(0)), 9);
    assert_eq!(b.as_str(), "a b c d e");
    assert_eq!(b.insert_text(&"é".repeat(300), CharIndex(1)), DETAIL_MOST - 9);
    assert!(b.as_str().starts_with("aé") && b.as_str().ends_with(" b c d e"));
    assert_eq!(b.insert_text("x", CharIndex(0)), 0);
}

#[test]
fn undo_brings_a_long_text_back_whole() {
    let long = "w".repeat(400);
    let mut s = long.clone();
    let mut b = OneLine(&mut s);
    b.clear();
    b.replace_with(&long);
    assert_eq!(s, long);
}

struct Form {
    form: PickForm,
    title: String,
    author: String,
    editable: bool,
    wait: bool,
    ends: Vec<FormEnd>,
}

fn form(editable: bool, wait: bool, author: &str) -> Harness<'static, Form> {
    let state = Form { form: PickForm::default(), title: "Plan".into(), author: author.into(), editable, wait, ends: Vec::new() };
    let mut h = Harness::builder().with_size(vec2(1200.0, 700.0)).build_ui_state(
        |ui, f: &mut Form| {
            let field = |id, saved, typed, wide, emptied| DetailField {
                id,
                name: id,
                hint: "",
                saved,
                typed,
                editable: f.editable,
                wide,
                emptied,
                overtaken: true,
            };
            let w = DetailsWindow {
                title: "Details",
                line: "",
                opening: 1,
                fields: vec![field("Title", "Plan", &mut f.title, true, ""), field("Author", "Ada", &mut f.author, false, "Still named")],
                note: "",
                numbers: &[("Pages", "2".into())],
                wait: f.wait,
            };
            let out = details_window(ui.ctx(), &Look::LIGHT, &mut f.form, w);
            f.ends.extend(out.end);
        },
        state,
    );
    (0..4).for_each(|_| h.step());
    h
}

#[test]
fn save_needs_a_difference_that_has_been_seen() {
    for (author, wait, on) in [("Ada", false, false), ("Bo", false, true), ("Bo", true, false)] {
        let mut h = form(true, wait, author);
        assert_eq!(!h.get_by_label("Save").accesskit_node().is_disabled(), on, "{author}, {wait}");
        assert_eq!(h.query_by_label(DETAIL_OVERTAKEN).is_some(), author == "Bo", "only where something else is typed");
        h.key_press(Key::Enter);
        (0..3).for_each(|_| h.step());
        assert_eq!(h.state().ends.first(), on.then_some(&FormEnd::Main), "{author}, {wait}");
    }
}

#[test]
fn an_emptied_field_says_so_and_a_text_does_not() {
    assert!(form(true, false, "").query_by_label("Still named").is_some());
    assert!(form(true, false, "Bo").query_by_label("Still named").is_none());
    let h = form(false, false, "");
    assert!(h.query_by_label("Still named").is_none() && h.query_by_label("None").is_some());
    assert!(h.query_by_label("Save").is_none() && h.query_by_label("Close").is_some());
}
