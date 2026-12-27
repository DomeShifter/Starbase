//! Card 645: Shift+F3 is the Find bar's now, so the capitals have their rows, the ones of Docs:
//! Format › Text › Capitalisation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use crate::help_menu_tests::{Deck, press, steps};
use crate::menus_tests::{open_menu, row};
use crate::shell_tests::harness_on_server;

const PATH: [&str; 3] = ["Format", "Text", "Capitalisation"];
const ROWS: [&str; 3] = ["lowercase", "UPPERCASE", "Title Case"];

fn run(h: &mut Deck, id: &str, p: serde_json::Value) {
    h.state_mut().0.app.run(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
}

/// A box "One tWo" with a second line "tHree four", selected.
fn deck(viewer: bool) -> Deck {
    let mut h = harness_on_server(viewer);
    run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [80, 60, 300, 80], "text": "One tWo\ntHree four"}));
    steps(&mut h, 2);
    h
}

fn words(h: &Deck) -> String {
    let d = h.state().0.app.session.active().unwrap();
    d.doc.slides[0].shapes.last().unwrap().text.as_ref().unwrap().text()
}

/// The words from `anchor` to `caret` (paragraph, place) are selected, or the caret stands there.
fn pick(h: &mut Deck, anchor: (usize, usize), caret: (usize, usize)) {
    let shape = h.state().0.app.session.active().unwrap().doc.slides[0].shapes.last().unwrap().id;
    let sel = deckcraft_engine::TextSel { shape, anchor, caret, ..Default::default() };
    h.state_mut().0.app.session.select(|_, s| s.text = Some(sel)).unwrap();
    steps(h, 2);
}

fn undos(h: &Deck) -> usize {
    h.state().0.app.session.active().unwrap().history.undo.len()
}

fn on(h: &mut Deck) -> Vec<bool> {
    open_menu(h, &PATH);
    let on = ROWS.iter().map(|r| !row(h, r).accesskit_node().is_disabled()).collect();
    for _ in 0..3 {
        press(h, "Escape");
    }
    on
}

#[test]
fn each_row_changes_the_selected_words_in_one_undo_step() {
    for (name, want) in [("lowercase", "One two\nthree four"), ("UPPERCASE", "One TWO\nTHREE four"), ("Title Case", "One Two\nThree four")] {
        // Backwards too: the words were picked from right to left.
        for (from, to) in [((0, 4), (1, 5)), ((1, 5), (0, 4))] {
            let mut h = deck(false);
            pick(&mut h, from, to);
            let (before, had) = (words(&h), undos(&h));
            open_menu(&mut h, &PATH);
            row(&h, name).click();
            steps(&mut h, 4);
            assert_eq!((words(&h).as_str(), undos(&h)), (want, had + 1), "{name}");
            press(&mut h, "Ctrl+Z");
            assert_eq!(words(&h), before, "{name}, undone");
        }
    }
}

/// As the other rows of Format › Text, and as Shift+F3 did.
#[test]
fn a_selected_box_changes_whole() {
    let mut h = deck(false);
    assert_eq!(on(&mut deck(false)), [true; 3]);
    open_menu(&mut h, &PATH);
    row(&h, "UPPERCASE").click();
    steps(&mut h, 4);
    assert_eq!(words(&h), "ONE TWO\nTHREE FOUR");
}

#[test]
fn the_rows_are_grey_without_selected_words() {
    let mut h = deck(false);
    pick(&mut h, (0, 5), (0, 5));
    assert_eq!(on(&mut h), [false; 3], "only a caret in a word");
    pick(&mut h, (0, 4), (0, 7));
    assert_eq!(on(&mut h), [true; 3], "control: a word");
    h.state_mut()
        .0
        .app
        .session
        .select(|_, s| {
            s.text = None;
            s.shapes.clear();
        })
        .unwrap();
    steps(&mut h, 2);
    assert_eq!(on(&mut h), [false; 3], "nothing is selected");
    run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [80, 200, 300, 80]}));
    steps(&mut h, 2);
    assert_eq!(on(&mut h), [false; 3], "a box without words");
}

/// A grey row says why, as other grey buttons do.
#[test]
fn a_grey_row_says_why() {
    for (viewer, why) in [(false, "Select some text first"), (true, "You can view this presentation but not change it")] {
        let mut h = deck(viewer);
        pick(&mut h, (0, 4), if viewer { (0, 7) } else { (0, 4) });
        assert!(h.query_by_label(why).is_none());
        open_menu(&mut h, &PATH);
        assert!(row(&h, "UPPERCASE").accesskit_node().is_disabled(), "viewer: {viewer}");
        row(&h, "UPPERCASE").hover();
        for _ in 0..60 {
            steps(&mut h, 1);
        }
        assert!(h.query_by_label(why).is_some(), "viewer: {viewer}");
        let before = words(&h);
        row(&h, "UPPERCASE").click();
        steps(&mut h, 4);
        assert_eq!(words(&h), before);
    }
}

#[test]
fn the_menu_search_finds_them() {
    for (typed, want) in [("uppercase", "One TWO\ntHree four"), ("capital low", "One two\ntHree four")] {
        let mut h = deck(false);
        pick(&mut h, (0, 4), (0, 7));
        press(&mut h, "Alt+/");
        h.input_mut().events.push(egui::Event::Text(typed.into()));
        steps(&mut h, 4);
        press(&mut h, "Enter");
        assert_eq!(words(&h), want, "{typed}");
    }
}
