//! The number field with minus and plus (card 619).

use super::Look;
use super::step_box::{StepBox, step_box, step_parse, step_text};
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

/// The present value, everything handed over, and the undo asked for.
#[derive(Default)]
struct Seen {
    value: Option<f64>,
    chosen: Vec<f64>,
    undo: Option<bool>,
}

fn window(value: Option<f64>) -> Harness<'static, Seen> {
    Harness::new_ui_state(
        |ui, s: &mut Seen| {
            let b = StepBox {
                name: "Value",
                steps: ["Less", "More"],
                value: s.value,
                min: 0.5,
                max: 10.0,
                step: 0.05,
                note: "note",
                refused: "0.5 to 10 only",
            };
            let out = step_box(ui, &Look::LIGHT, egui::Id::unique("t"), &b);
            if let Some(v) = out.chosen {
                s.chosen.push(v);
                s.value = Some(v);
            }
            s.undo = out.undo.or(s.undo);
        },
        Seen { value, ..Default::default() },
    )
}

fn enter(h: &mut Harness<'static, Seen>, text: &str) {
    h.get_by_label("Value").focus();
    h.run();
    h.input_mut().events.push(Event::Text(text.into()));
    h.run();
    h.key_press(Key::Enter);
    h.run();
}

fn field(h: &Harness<'static, Seen>) -> String {
    h.get_by_label("Value").value().unwrap_or_default()
}

#[test]
fn numbers_are_read_and_written_with_two_decimals() {
    for (typed, v) in [("1.35", Some(1.35)), ("1,35", Some(1.35)), (" 2 ", Some(2.0)), ("1.234", Some(1.23)), ("0.5", Some(0.5)), ("10", Some(10.0))]
    {
        assert_eq!(step_parse(typed, 0.5, 10.0), v, "{typed}");
    }
    for typed in ["", "abc", "0.49", "10.01", "1.2.3", "-1", "1e1", "NaN", "inf", "."] {
        assert_eq!(step_parse(typed, 0.5, 10.0), None, "{typed}");
    }
    assert_eq!([1.0, 1.5, 259.0 / 240.0, 10.0].map(step_text), ["1", "1.5", "1.08", "10"]);
}

#[test]
fn enter_hands_the_number_over_and_keeps_the_keyboard() {
    let mut h = window(Some(1.15));
    enter(&mut h, "1,35");
    assert_eq!(h.state().chosen, [1.35]);
    assert!(h.get_by_label("Value").is_focused(), "another value can be typed at once");
    enter(&mut h, "1.35");
    assert_eq!(h.state().chosen, [1.35], "the present value again changes nothing");
}

#[test]
fn a_text_that_cannot_be_used_changes_nothing_and_says_the_limits() {
    let mut h = window(Some(1.15));
    enter(&mut h, "99");
    assert!(h.state().chosen.is_empty());
    assert!(h.query_by_label("0.5 to 10 only").is_some());
    assert_eq!(field(&h), "99", "what was typed can be mended");
    enter(&mut h, "x");
    assert!(h.state().chosen.is_empty());
}

#[test]
fn minus_and_plus_take_small_steps_and_stop_at_the_limits() {
    let mut h = window(Some(1.15));
    for name in ["More", "More", "Less"] {
        h.get_by_label(name).click();
        h.run();
    }
    assert_eq!(h.state().chosen, [1.2, 1.25, 1.2]);
    assert!(window(Some(10.0)).get_by_label("More").accesskit_node().is_disabled());
    assert!(window(Some(0.5)).get_by_label("Less").accesskit_node().is_disabled());
}

#[test]
fn no_value_is_an_empty_field_that_steps_from_what_is_typed() {
    let mut h = window(None);
    h.run();
    assert_eq!(field(&h), "");
    assert!(h.get_by_label("More").accesskit_node().is_disabled());
    h.get_by_label("Value").focus();
    h.run();
    h.input_mut().events.push(Event::Text("1.4".into()));
    h.run();
    h.get_by_label("More").click();
    h.run();
    assert_eq!(h.state().chosen, [1.45]);
}

#[test]
fn ctrl_z_belongs_to_the_app_until_something_is_typed() {
    let mut h = window(Some(1.15));
    h.get_by_label("Value").focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(h.state_mut().undo.take(), Some(false));
    h.input_mut().events.push(Event::Text("3".into()));
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(h.state().undo, None, "the typing itself is undone first");
}
