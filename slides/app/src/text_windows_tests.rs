//! Card 631: Format > Font and Format > Line and paragraph spacing show what the text has, so OK changes only what
//! was changed in them. Opened by their rows, used by pointer and keys.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{Event, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use crate::help_menu_tests::{Deck, press, slides, steps};
use crate::menus_tests::{open_menu, row};
use crate::shell_tests::harness_on_server;

fn run(h: &mut Deck, id: &str, p: Value) -> Value {
    let v = h.state_mut().0.app.run(id, p).unwrap();
    steps(h, 3);
    v
}

/// A centred, indented title of 44 pt, bold, red, in its own font, with all its words picked as `how` says.
fn title(how: &str) -> Deck {
    let mut h = harness_on_server(false);
    h.set_size(egui::vec2(1400.0, 900.0));
    steps(&mut h, 8);
    let id = run(&mut h, "insert.textBox", json!({"rect": [40, 40, 800, 120]}))["id"].clone();
    run(&mut h, "text.edit", json!({"id": id}));
    run(&mut h, "text.insert", json!({"text": "Quarterly review"}));
    run(&mut h, "text.move", json!({"to": "start", "extend": true}));
    run(&mut h, "format.fontDialog", json!({"family": "Liberation Serif", "size": 44, "bold": true, "color": "#C00000", "spacing": 3}));
    run(&mut h, "format.paragraphDialog", json!({"align": "center", "indentLeft": 36, "spaceBefore": 12, "lineSpacing": 1.2}));
    if how == "box" {
        run(&mut h, "text.exit", json!({}));
        run(&mut h, "edit.select", json!({"ids": [id]}));
    }
    h
}

/// The title's words and its paragraph: font, size, bold, italic, colour, spacing; alignment, indent, space before, line spacing.
fn looks(h: &Deck) -> [String; 2] {
    let d = h.state().0.app.session.active().unwrap();
    let p = &d.doc.slides[d.selection.slide].shapes.last().unwrap().text.as_ref().unwrap().paragraphs[0];
    let (r, p) = (&p.runs[0].props, &p.props);
    [
        format!("{:?} {:?} {:?} {} {:?} {:?}", r.font, r.size, r.bold, r.italic == Some(true), r.fill, r.spacing),
        format!("{:?} {:?} {:?} {:?}", p.align, p.margin_left, p.space_before, p.line_spacing),
    ]
}

fn undos(h: &Deck) -> usize {
    h.state().0.app.session.active().unwrap().history.undo.len()
}

fn window(h: &Deck) -> Option<String> {
    h.state().0.app.dialog.as_ref().map(|d| d.id.clone())
}

fn open(h: &mut Deck, name: &str) {
    open_menu(h, &["Format"]);
    row(h, name).click();
    steps(h, 4);
}

fn button(h: &mut Deck, name: &str) {
    h.get_by_role_and_label(Role::Button, name).click();
    steps(h, 4);
}

fn type_into(h: &mut Deck, name: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, name).click();
    steps(h, 3);
    press(h, "Ctrl+A");
    h.input_mut().events.push(Event::Text(text.into()));
    steps(h, 3);
}

#[test]
fn text_windows_font_changes_only_what_was_changed() {
    for how in ["words", "box"] {
        let mut h = title(how);
        let (before, n) = (looks(&h), undos(&h));
        open(&mut h, "Font…");
        assert_eq!(window(&h).as_deref(), Some("font"), "{how}");
        // A click by pointer doesn't reach this tick box in the test window (the engine's own test says the same).
        h.get_by_role_and_label(Role::CheckBox, "Italic").click_accesskit();
        steps(&mut h, 3);
        button(&mut h, "OK");
        assert_eq!(window(&h), None, "{how}: {:?}", h.state().0.app.status);
        assert_eq!(looks(&h), [before[0].replace(" false ", " true "), before[1].clone()], "{how}");
        assert_eq!(undos(&h), n + 1, "{how}: one step");
        run(&mut h, "edit.undo", json!({}));
        assert_eq!(looks(&h), before, "{how}: Undo");
    }
}

#[test]
fn text_windows_line_spacing_changes_only_what_was_changed() {
    for how in ["words", "box"] {
        let mut h = title(how);
        let (before, n) = (looks(&h), undos(&h));
        open(&mut h, "Line and paragraph spacing");
        assert_eq!(window(&h).as_deref(), Some("paragraph"), "{how}");
        type_into(&mut h, "At", "1.5");
        button(&mut h, "OK");
        assert_eq!(window(&h), None, "{how}: {:?}", h.state().0.app.status);
        assert_eq!(looks(&h), [before[0].clone(), before[1].replace("Pct(1.2)", "Pct(1.5)")], "{how}");
        assert_ne!(looks(&h), before, "{how}: control");
        assert_eq!(undos(&h), n + 1, "{how}: one step");
        run(&mut h, "edit.undo", json!({}));
        assert_eq!(looks(&h), before, "{how}: Undo");
    }
}

#[test]
fn text_windows_cancel_changes_nothing() {
    for name in ["Font…", "Line and paragraph spacing"] {
        let mut h = title("words");
        let (before, n) = (slides(&h), undos(&h));
        open(&mut h, name);
        assert!(window(&h).is_some(), "control: {name} is open");
        button(&mut h, "Cancel");
        assert_eq!((window(&h), slides(&h), undos(&h)), (None, before, n), "{name}");
    }
}

#[test]
fn text_windows_are_grey_without_text_or_a_box() {
    for name in ["Font…", "Line and paragraph spacing"] {
        let mut h = title("box");
        open_menu(&mut h, &["Format"]);
        assert!(!row(&h, name).accesskit_node().is_disabled(), "control: {name} with the box picked");
        press(&mut h, "Escape");
        run(&mut h, "edit.select", json!({"ids": []}));
        open_menu(&mut h, &["Format"]);
        assert!(row(&h, name).accesskit_node().is_disabled(), "{name} with nothing picked");
    }
}

/// A row that asks for a window by name gets it empty. That is right only for a window that puts in something new or
/// that reads the slide itself: these do (looked through one by one), but List options reads only whether the list is
/// numbered. The two above have their own command.
#[test]
fn text_windows_are_never_asked_for_empty() {
    const LOOKED_THROUGH: [&str; 11] =
        ["slideSize", "headerFooter", "table", "chartData", "smartart", "symbol", "hyperlink", "comment", "bullets", "sizePosition", "altText"];
    let bad: Vec<_> = crate::menus_tests::now()
        .into_iter()
        .filter(|[_, id, ..]| id == "app.dialog")
        .filter(|[_, _, p, _]| !LOOKED_THROUGH.contains(&serde_json::from_str::<Value>(p).unwrap()["id"].as_str().unwrap()))
        .map(|[row, ..]| row)
        .collect();
    assert_eq!(bad, Vec::<String>::new());
}
