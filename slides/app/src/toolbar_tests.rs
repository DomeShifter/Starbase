//! Card 646: the toolbar in the order the apps share. Real pointer and keys, found by name.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use std::cell::RefCell;
use std::rc::Rc;

use egui::{
    Event, Modifiers, PointerButton, Pos2, Rect,
    accesskit::{Role, Toggled},
    vec2,
};
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::{Value, json};

use crate::help_menu_tests::{Deck, press, slides, steps};
use crate::shell_tests::harness_on_server;

fn deck(width: f32) -> Deck {
    let mut h = harness_on_server(false);
    h.set_size(vec2(width, 900.0));
    steps(&mut h, 8);
    h
}

fn run(h: &mut Deck, id: &str, p: Value) -> Value {
    let v = h.state_mut().0.app.run(id, p).unwrap();
    steps(h, 3);
    v
}

/// A text box with `text`, the caret in it and nothing marked; its id.
fn text_box(h: &mut Deck, rect: [u32; 4], text: &str) -> u64 {
    let id = run(h, "insert.textBox", json!({"rect": rect}))["id"].as_u64().unwrap();
    run(h, "text.edit", json!({"id": id}));
    run(h, "text.insert", json!({"text": text}));
    id
}

fn click_at(h: &mut Deck, pos: Pos2) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 2);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        steps(h, 2);
    }
    steps(h, 4);
}

/// Where the control called `name` stands (its keys may follow in brackets), and whether it is lit.
fn find(h: &Deck, name: &str) -> Option<(Rect, bool)> {
    let keys = format!("{name} (");
    h.query_all_by_label_contains(name)
        .find(|n| n.accesskit_node().label().is_some_and(|l| l == name || l.starts_with(&keys)))
        .map(|n| (n.rect(), n.accesskit_node().toggled() == Some(Toggled::True)))
}

fn click(h: &mut Deck, name: &str) {
    let at = find(h, name).unwrap_or_else(|| panic!("no \"{name}\" on the screen")).0.center();
    click_at(h, at);
}

fn lit(h: &Deck, names: &[&'static str]) -> Vec<&'static str> {
    names.iter().copied().filter(|n| find(h, n).unwrap_or_else(|| panic!("no \"{n}\" on the screen")).1).collect()
}

const ALIGNED: [&str; 4] = ["Left align", "Centre align", "Right align", "Justified"];
const LISTS: [&str; 2] = ["Bulleted list", "Numbered list"];

fn type_size(h: &mut Deck, size: &str) {
    click(h, "Font size");
    h.input_mut().events.push(Event::Text(size.into()));
    steps(h, 3);
}

#[test]
fn a_size_typed_and_then_a_click_on_other_text_changes_nothing() {
    let mut h = deck(1400.0);
    text_box(&mut h, [40, 250, 880, 200], "The other text");
    text_box(&mut h, [40, 40, 400, 60], "First");
    type_size(&mut h, "44");
    let before = format!("{:?}", h.state().0.app.session.active().unwrap().doc.slides);
    let (r, scale) = (h.state().0.app.slide_rect.unwrap(), h.state().0.app.canvas_scale);
    // First the list under the box closes, then the click reaches the text.
    for _ in 0..2 {
        click_at(&mut h, r.min + vec2(80.0, 275.0) * scale);
    }
    assert_eq!(format!("{:?}", h.state().0.app.session.active().unwrap().doc.slides), before, "a size nobody confirmed");
}

#[test]
fn enter_applies_a_typed_size_and_escape_drops_it() {
    let mut h = deck(1400.0);
    let id = text_box(&mut h, [40, 40, 400, 60], "First");
    run(&mut h, "text.edit", json!({"id": id}));
    let size = |h: &mut Deck| run(h, "format.state", json!({}))["size"].as_f64();
    run(&mut h, "text.move", json!({"to": "start", "extend": true}));
    type_size(&mut h, "44");
    press(&mut h, "Escape");
    assert_ne!(size(&mut h), Some(44.0));
    type_size(&mut h, "33");
    press(&mut h, "Enter");
    assert_eq!(size(&mut h), Some(33.0));
}

#[test]
fn alignment_and_lists_light_up_as_the_caret_stands() {
    let mut h = deck(1400.0);
    text_box(&mut h, [40, 40, 400, 60], "First");
    for (id, want) in [("alignCenter", "Centre align"), ("alignRight", "Right align"), ("justify", "Justified"), ("alignLeft", "Left align")] {
        run(&mut h, &format!("format.{id}"), json!({}));
        assert_eq!(lit(&h, &ALIGNED), [want]);
    }
    for (id, want) in [("bullets", "Bulleted list"), ("numbering", "Numbered list")] {
        run(&mut h, &format!("format.{id}"), json!({}));
        assert_eq!(lit(&h, &LISTS), [want]);
    }
    // Another box: its own state, and the first one's again after a step back to it.
    text_box(&mut h, [40, 250, 400, 60], "Second");
    assert_eq!((lit(&h, &ALIGNED), lit(&h, &LISTS)), (vec!["Left align"], vec![]), "no alignment set lights Left");
}

#[test]
fn a_title_that_its_layout_centres_lights_centre_and_nothing_selected_lights_nothing() {
    let mut h = deck(1400.0);
    assert_eq!(lit(&h, &ALIGNED), Vec::<&str>::new(), "nothing is selected");
    let id = h.state().0.app.session.active().unwrap().doc.slides[0].shapes[0].id.0;
    run(&mut h, "text.edit", json!({"id": id}));
    run(&mut h, "text.insert", json!({"text": "Title"}));
    assert_eq!(lit(&h, &ALIGNED), ["Centre align"]);
}

#[test]
fn a_selection_over_two_paragraphs_follows_the_caret() {
    let mut h = deck(1400.0);
    text_box(&mut h, [40, 40, 400, 120], "One\nTwo");
    run(&mut h, "format.alignCenter", json!({}));
    assert_eq!(lit(&h, &ALIGNED), ["Centre align"]);
    run(&mut h, "text.move", json!({"to": "start", "extend": true}));
    assert_eq!(lit(&h, &ALIGNED), ["Left align"], "the caret is in the first paragraph now");
}

#[test]
fn the_zoom_list_sets_a_size_and_fit_also_for_a_viewer() {
    for view_only in [false, true] {
        let mut h = harness_on_server(view_only);
        steps(&mut h, 4);
        run(&mut h, "view.zoom", json!({"percent": 150}));
        let want = h.state().0.app.ui.zoom;
        run(&mut h, "view.fit", json!({}));
        click(&mut h, "Zoom");
        assert!(find(&h, "Fit").unwrap().1, "Fit is ticked");
        click(&mut h, "150%");
        assert!(want.is_some() && h.state().0.app.ui.zoom == want, "viewer {view_only}");
        click(&mut h, "Zoom");
        assert!(find(&h, "150%").unwrap().1);
        click(&mut h, "Fit");
        assert_eq!(h.state().0.app.ui.zoom, None);
    }
}

#[test]
fn print_works_for_a_viewer_and_the_other_buttons_rest() {
    let mut h = harness_on_server(true);
    let got: Rc<RefCell<Vec<String>>> = Rc::default();
    let keep = got.clone();
    h.state_mut().0.app.services.download = Some(Box::new(move |name: &str, _: &[u8]| keep.borrow_mut().push(name.into())));
    steps(&mut h, 4);
    click(&mut h, "Print");
    assert_eq!(*got.borrow(), ["Quarterly plan.pdf"]);
    let before = slides(&h);
    for name in ["New slide", "Undo", "Paint format", "Text box", "Font size", "Bold", "Strikethrough", "Insert link", "Justified"] {
        let n = h.query_all_by_label_contains(name).find(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with(name))).unwrap();
        assert!(n.accesskit_node().is_disabled(), "{name}");
    }
    click(&mut h, "New slide");
    assert_eq!(slides(&h), before);
}

#[test]
fn paint_format_carries_a_look_over_and_lets_go() {
    let mut h = deck(1400.0);
    text_box(&mut h, [40, 40, 400, 60], "First");
    for armed in [true, false] {
        click(&mut h, "Paint format");
        assert_eq!(h.state().0.app.session.painter.is_some(), armed);
        assert_eq!(find(&h, "Paint format").unwrap().1, armed, "it is lit while it waits");
    }
}

#[test]
fn strikethrough_and_justified_and_the_link_window() {
    let mut h = deck(1400.0);
    text_box(&mut h, [40, 40, 400, 60], "First");
    run(&mut h, "text.move", json!({"to": "start", "extend": true}));
    click(&mut h, "Strikethrough");
    click(&mut h, "Justified");
    let f = run(&mut h, "format.state", json!({}));
    assert_eq!((&f["align"], find(&h, "Strikethrough").unwrap().1), (&json!("just"), true), "{f}");
    click(&mut h, "Insert link");
    assert!(h.state().0.app.dialog.is_some(), "the link window is open");
}

/// What stood in the bar at these widths before card 646, by the words of its buttons.
const ALWAYS: [&str; 21] = [
    "New slide",
    "Undo",
    "Redo",
    "Select",
    "Text box",
    "Insert image",
    "Shape",
    "Insert table",
    "Add comment",
    "Font family",
    "Decrease font size",
    "Increase font size",
    "Bold",
    "Italic",
    "Underline",
    "Left align",
    "Centre align",
    "Right align",
    "Bulleted list",
    "Numbered list",
    "Clear formatting",
];
const FROM_1280: [&str; 5] = ["Text colour", "Highlight colour", "Fill colour", "Border colour", "Border weight"];

#[test]
fn nothing_that_was_in_the_bar_goes_into_the_more_menu() {
    for width in [1200.0, 1280.0, 1440.0, 1920.0] {
        let h = deck(width);
        let mut want = ALWAYS.to_vec();
        want.extend(["Decrease indent", "Increase indent", "Font size", "Print", "Paint format", "Zoom"]);
        if width >= 1280.0 {
            want.extend(FROM_1280);
        }
        if width >= 1440.0 {
            want.extend(["Strikethrough", "Justified", "Insert link"]);
        }
        if width >= 1920.0 {
            want.extend(["Layout", "Theme", "Transition"]);
        }
        let gone: Vec<&str> = want.into_iter().filter(|n| find(&h, n).is_none()).collect();
        assert!(gone.is_empty(), "{width}: {gone:?}");
    }
}

/// A shape with a fill, chosen, in a window so narrow that the colours are in the "..." menu.
fn narrow() -> (Deck, u64) {
    let mut h = deck(900.0);
    let id = run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [100, 100, 400, 300]}))["id"].as_u64().unwrap();
    assert!(find(&h, "Fill colour").is_none(), "not in the bar at this width");
    (h, id)
}

fn shape(h: &Deck, id: u64) -> String {
    let d = h.state().0.app.session.active().unwrap();
    let s = d.doc.slides[0].shapes.iter().find(|s| u64::from(s.id.0) == id).unwrap();
    format!("{:?} | {:?}", s.fill, s.line)
}

#[test]
fn a_list_opened_inside_the_more_menu_stays_open_and_works() {
    for (row, choice) in [("Fill colour", "No Fill"), ("Border colour", "No Outline"), ("Border weight", "6 pt")] {
        let (mut h, id) = narrow();
        let before = shape(&h, id);
        click(&mut h, "More");
        click(&mut h, row);
        assert!(find(&h, choice).is_some() && find(&h, row).is_some(), "{row}: its list and the menu are both open");
        click(&mut h, choice);
        assert_ne!(shape(&h, id), before, "{row} › {choice}");
        assert!(find(&h, row).is_none(), "a choice closes the menu");
    }
}

#[test]
fn a_colour_typed_inside_the_more_menu_is_used() {
    let (mut h, id) = narrow();
    click(&mut h, "More");
    click(&mut h, "Fill colour");
    // The box for a colour's number stands just above the Eyedropper.
    let below = find(&h, "Eyedropper").unwrap().0;
    let mut boxes =
        h.query_all(By::new().role(Role::TextInput)).map(|n| n.rect()).filter(|r| r.bottom() <= below.top() && r.top() > below.top() - 40.0);
    let at = boxes.next_back().unwrap().center();
    drop(boxes);
    click_at(&mut h, at);
    assert!(find(&h, "Eyedropper").is_some(), "a click in the box leaves the list open");
    h.input_mut().events.push(Event::Text("12AB34".into()));
    steps(&mut h, 2);
    press(&mut h, "Enter");
    let got = shape(&h, id).to_uppercase();
    assert!(got.contains("12AB34") || got.contains("R: 18"), "{got}");
}

#[test]
fn the_eyedropper_asked_for_inside_the_more_menu_gives_its_colour_to_that_button() {
    for width in [900.0, 1400.0] {
        let mut h = deck(width);
        run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [500, 100, 300, 300]}));
        run(&mut h, "shape.fill", json!({"color": "FF0000"}));
        let id = run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [100, 100, 300, 300]}))["id"].as_u64().unwrap();
        if find(&h, "Fill colour").is_none() {
            click(&mut h, "More");
        }
        click(&mut h, "Fill colour");
        click(&mut h, "Eyedropper");
        assert!(h.state().0.app.eyedropper.is_some(), "{width}: it waits for a click");
        let before = shape(&h, id);
        let (r, scale) = (h.state().0.app.slide_rect.unwrap(), h.state().0.app.canvas_scale);
        click_at(&mut h, r.min + vec2(650.0, 250.0) * scale);
        assert_ne!(shape(&h, id), before, "{width}: the red of the other shape");
        assert!(find(&h, "Eyedropper").is_none(), "{width}: no menu is left open");
    }
}

#[test]
fn a_key_and_a_click_in_one_frame_both_count_once() {
    let mut h = deck(1400.0);
    text_box(&mut h, [40, 40, 400, 60], "First");
    run(&mut h, "text.move", json!({"to": "start", "extend": true}));
    let pos = find(&h, "Centre align").unwrap().0.center();
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(&mut h, 2);
    h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    steps(&mut h, 1);
    h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.input_mut().events.extend(starbase_design::menus::press("Ctrl+B").unwrap());
    steps(&mut h, 4);
    let f = run(&mut h, "format.state", json!({}));
    assert_eq!((&f["align"], &f["bold"]), (&json!("ctr"), &json!(true)), "{f}");
}
