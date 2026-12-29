//! Card 645: the Find bar over the slides. What was found is never changed by a key after the strip has
//! closed, Replace changes the match that is shown, and the page is afterwards as it was.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use std::sync::Arc;

use deckcraft_model::{Shape, ShapeKind, TextBody};
use deckcraft_ui_egui::ViewMode;
use egui::Event;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_design::menus;

use crate::help_menu_tests::Deck;
use crate::shell_tests::{State, harness_on_server};
use crate::spelling::WordsHeld;

/// As `help_menu_tests::steps`, with the Ctrl+H of a box, as web.rs.
fn steps(h: &mut Deck, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        let ctx = h.ctx.clone();
        crate::emacs_keys::strip(&ctx, &mut raw);
        let State { app, shell } = &mut h.state_mut().0;
        shell.help_keys(app, &ctx, &mut raw.events);
        app.raw_input_hook(&ctx, &mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn keys(name: &str) -> Vec<Event> {
    match name.strip_prefix('"') {
        Some(t) => vec![Event::Text(t.into())],
        None => menus::press(name).unwrap_or_else(|| panic!("no such key: {name}")),
    }
}

/// Keys one after the other; `"cat` is typed.
fn press(h: &mut Deck, all: &[&str]) {
    for k in all {
        h.input_mut().events.extend(keys(k));
        steps(h, 3);
    }
}

/// The same, all in one frame.
fn at_once(h: &mut Deck, all: &[&str]) {
    h.input_mut().events.extend(all.iter().flat_map(|k| keys(k)));
    steps(h, 6);
}

fn run(h: &mut Deck, id: &str, p: serde_json::Value) {
    h.state_mut().0.app.run(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
}

/// Somebody else's change: the presentation is another one, with no step of ours.
fn change(h: &mut Deck, f: impl FnOnce(&mut deckcraft_model::Presentation)) {
    f(Arc::make_mut(&mut h.state_mut().0.app.session.active_mut().unwrap().doc));
}

/// Slide 1: a box "cat and dog". Slide 2: a box "a cat"; in its notes two more. Slide 3: a table with "Cat" in a
/// cell and a group with "category". The first slide is on the screen, its box selected.
fn cats() -> Deck {
    let mut h = harness_on_server(false);
    run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [80, 60, 300, 80], "text": "cat and dog"}));
    run(&mut h, "slide.new", json!({}));
    run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [80, 60, 300, 80], "text": "a cat"}));
    run(&mut h, "slide.notes", json!({"text": "The cat sleeps\nand one cat more"}));
    run(&mut h, "slide.new", json!({}));
    run(&mut h, "insert.table", json!({"rows": 2, "cols": 2, "rect": [60, 60, 400, 120]}));
    let two: Vec<u32> = [100, 300]
        .into_iter()
        .map(|x| {
            run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [x, 250, 150, 80], "text": "category"}));
            let d = h.state().0.app.session.active().unwrap();
            d.selection.shapes[0].0
        })
        .collect();
    run(&mut h, "edit.select", json!({"ids": two}));
    run(&mut h, "arrange.group", json!({}));
    change(&mut h, |doc| {
        let slide = Arc::make_mut(&mut doc.slides[2]);
        let t = slide.shapes.iter_mut().find_map(|s| if let ShapeKind::Table(t) = &mut s.kind { Some(t) } else { None }).unwrap();
        t.rows[0].cells[1].text = TextBody::from_text("Cat");
        let ShapeKind::Group { children, .. } = &mut slide.shapes.last_mut().unwrap().kind else { panic!("a group") };
        children[1].text = Some(TextBody::from_text("bird"));
    });
    run(&mut h, "slide.go", json!({"index": 0}));
    let first = h.state().0.app.session.active().unwrap().doc.slides[0].shapes.last().unwrap().id.0;
    run(&mut h, "edit.select", json!({"ids": [first]}));
    steps(&mut h, 4);
    h
}

fn count(h: &Deck) -> String {
    let s = &h.state().0;
    s.shell.find.state(&s.app)["count"].as_str().unwrap().to_string()
}

fn said(h: &Deck) -> String {
    let s = &h.state().0;
    s.shell.find.state(&s.app)["said"].as_str().unwrap().to_string()
}

fn open(h: &Deck) -> bool {
    h.state().0.shell.find.is_open()
}

fn slide(h: &Deck) -> usize {
    h.state().0.app.session.active().unwrap().selection.slide
}

/// All there is to change: every slide with its boxes, texts and notes.
fn all(h: &Deck) -> String {
    let d = h.state().0.app.session.active().unwrap();
    format!("{:?}", d.doc.slides.iter().map(|s| (&s.shapes, s.notes.text())).collect::<Vec<_>>())
}

fn texts(h: &Deck) -> Vec<String> {
    fn walk(s: &Shape, out: &mut Vec<String>) {
        out.extend(s.text.as_ref().map(TextBody::text).filter(|t| !t.is_empty()));
        if let ShapeKind::Table(t) = &s.kind {
            out.extend(t.rows.iter().flat_map(|r| &r.cells).map(|c| c.text.text()).filter(|t| !t.is_empty()));
        }
        s.children().iter().for_each(|c| walk(c, out));
    }
    let mut out = vec![];
    for s in &h.state().0.app.session.active().unwrap().doc.slides {
        s.shapes.iter().for_each(|x| walk(x, &mut out));
        out.extend(Some(s.notes.text()).filter(|t| !t.is_empty()));
    }
    out
}

/// The rect of the shown mark: on the slide, and in the notes.
fn marks(h: &Deck) -> (Option<egui::Rect>, Option<egui::Rect>) {
    let m = &h.state().0.app.find_marks;
    let of = |v: &[(usize, egui::Rect)]| v.iter().find(|(i, _)| m.shown == Some(*i)).map(|(_, r)| *r);
    (of(&m.on_slide), of(&m.in_notes))
}

fn steps_done(h: &Deck) -> usize {
    h.state().0.app.session.active().unwrap().history.undo.len()
}

#[test]
fn it_steps_through_the_boxes_the_notes_the_cells_and_the_groups() {
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat"]);
    assert!(open(&h) && h.state().0.app.dialog.is_none());
    assert_eq!((count(&h).as_str(), slide(&h)), ("1 of 6", 0));
    assert!(marks(&h).0.is_some());
    let mut seen = vec![];
    for _ in 0..6 {
        press(&mut h, &["Enter"]);
        let (on, notes) = marks(&h);
        assert!(on.is_some() != notes.is_some(), "marked once, {}", count(&h));
        let r = on.or(notes).unwrap();
        let page = h.state().0.app.canvas_rect.unwrap();
        assert!(on.is_none() || page.contains_rect(r), "{r:?} on the page {page:?}");
        seen.push((count(&h), slide(&h)));
    }
    let want = [("2 of 6", 1), ("3 of 6, in the notes", 1), ("4 of 6, in the notes", 1), ("5 of 6", 2), ("6 of 6", 2), ("1 of 6", 0)];
    assert_eq!(seen, want.map(|(c, s)| (c.to_string(), s)));
    press(&mut h, &["Shift+F3"]);
    assert_eq!(count(&h), "6 of 6");
}

/// The mark is on the words: nothing else on the slide is where it is.
#[test]
fn the_mark_covers_the_words_and_leaves_with_the_bar() {
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat"]);
    let cat = marks(&h).0.unwrap();
    press(&mut h, &["Ctrl+F", "\"dog"]);
    let dog = marks(&h).0.unwrap();
    assert!(cat.right() < dog.left() && (cat.center().y - dog.center().y).abs() < 2.0, "got cat {cat:?} dog {dog:?}");
    let s = h.state().0.app.slide_rect.unwrap();
    let box_ = egui::Rect::from_min_size(
        s.min + egui::vec2(80.0, 60.0) * h.state().0.app.canvas_scale,
        egui::vec2(300.0, 80.0) * h.state().0.app.canvas_scale,
    );
    assert!(box_.contains_rect(cat) && box_.contains_rect(dog), "{box_:?} {cat:?} {dog:?}");
    press(&mut h, &["Escape"]);
    assert_eq!(marks(&h), (None, None));
}

/// James's rule for this card: nothing found is lost by a key after the bar has closed.
#[test]
fn no_key_after_closing_changes_the_box() {
    let after = ["Delete", "Backspace", "Enter", "Shift+Enter", "\"x", "Ctrl+X", "Tab"];
    for (n, what) in ["a box", "a box with notes", "the notes", "the notes", "a cell", "a group"].into_iter().enumerate() {
        for key in after {
            for together in [false, true] {
                let mut h = cats();
                press(&mut h, &["Ctrl+F", "\"cat"]);
                (0..n).for_each(|_| press(&mut h, &["Enter"]));
                assert!(count(&h).starts_with(&format!("{} of 6", n + 1)), "control");
                let before = all(&h);
                if together {
                    at_once(&mut h, &["Escape", key])
                } else {
                    press(&mut h, &["Escape", key])
                }
                assert!(!open(&h), "got open: {what}, {key}, in one frame: {together}");
                assert_eq!(all(&h), before, "{what}, {key}, in one frame: {together}");
            }
        }
    }
    // The page has its keys again once something was clicked or picked.
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat", "Escape", "Tab", "Delete"]);
    let mut again = cats();
    press(&mut again, &["Ctrl+F", "\"cat", "Escape", "Page Down", "Enter"]);
    assert_eq!(again.state().0.app.session.active().unwrap().doc.slides.len(), 4, "control: Enter makes a slide again");
}

/// With one slide an arrow key moves nothing, but it is a key for the page: Enter is the page's again.
#[test]
fn an_arrow_key_gives_enter_back_to_a_single_slide() {
    let after = [(None, 1), (Some("ArrowDown"), 2), (Some("ArrowUp"), 2), (Some("ArrowLeft"), 2), (Some("ArrowRight"), 2)];
    for (key, slides) in after {
        let mut h = harness_on_server(false);
        run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [80, 60, 300, 80], "text": "a cat"}));
        press(&mut h, &["Ctrl+F", "\"cat"]);
        assert_eq!(count(&h), "1 of 1", "control");
        press(&mut h, &["Escape"]);
        key.into_iter().for_each(|k| press(&mut h, &[k]));
        press(&mut h, &["Enter"]);
        assert_eq!(h.state().0.app.session.active().unwrap().doc.slides.len(), slides, "{key:?}");
    }
}

/// Enter is a dialog's OK, also right after a search.
#[test]
fn enter_after_closing_is_still_a_dialogs() {
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat", "Escape"]);
    run(&mut h, "app.dialog", json!({"id": "slideSize"}));
    steps(&mut h, 4);
    assert!(h.state().0.app.dialog.is_some(), "control: Page setup is open");
    press(&mut h, &["Enter"]);
    assert!(h.state().0.app.dialog.is_none(), "Enter pressed OK");
    let before = all(&h);
    press(&mut h, &["Enter"]);
    assert_eq!(all(&h), before, "and the next one still makes no slide");
}

/// With the bar still open and the keyboard on the page.
#[test]
fn nor_with_the_bar_open() {
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat"]);
    let before = all(&h);
    let id = h.ctx.memory(|m| m.focused()).unwrap();
    h.ctx.memory_mut(|m| m.surrender_focus(id));
    steps(&mut h, 2);
    press(&mut h, &["Delete", "Enter", "\"x"]);
    assert_eq!(all(&h), before);
    press(&mut h, &["F3"]);
    assert_eq!(count(&h), "2 of 6");
}

#[test]
fn f3_opens_the_bar_with_the_last_words_and_steps() {
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat", "Escape", "F3"]);
    assert!(open(&h));
    assert_eq!(count(&h), "2 of 6");
    press(&mut h, &["Escape"]);
    at_once(&mut h, &["Ctrl+F", "\"dog", "Enter"]);
    assert_eq!(count(&h), "1 of 1");
}

#[test]
fn replace_changes_the_match_that_is_shown_and_no_other() {
    let mut h = cats();
    press(&mut h, &["Ctrl+H", "\"cat", "Tab", "\"cats"]);
    press(&mut h, &["Shift+Tab", "Enter"]);
    assert_eq!(count(&h), "2 of 6");
    let undo = steps_done(&h);
    h.get_by_label("Replace").click();
    steps(&mut h, 4);
    assert_eq!(texts(&h)[..2], ["cat and dog", "a cats"]);
    assert_eq!((count(&h).as_str(), steps_done(&h)), ("3 of 6, in the notes", undo + 1), "the next, not the new words");
    for _ in 0..2 {
        h.get_by_label("Replace").click();
        steps(&mut h, 4);
    }
    assert_eq!(texts(&h)[2], "The cats sleeps\nand one cats more");
    h.get_by_label("Replace").click();
    steps(&mut h, 4);
    assert_eq!(texts(&h)[3], "cats", "in the cell");
    press(&mut h, &["Ctrl+Z"]);
    assert_eq!(texts(&h)[3], "Cat", "Ctrl+Z in the bar is the page's");
    let before = all(&h);
    press(&mut h, &["Escape", "Delete"]);
    assert_eq!(all(&h), before, "the Undo selected nothing again");
}

#[test]
fn replace_all_is_one_undo_and_says_how_many() {
    let mut h = cats();
    let (before, undo) = (all(&h), steps_done(&h));
    press(&mut h, &["Ctrl+H", "\"cat", "Tab", "\"cow"]);
    h.get_by_label("Replace all").click();
    steps(&mut h, 4);
    assert_eq!((said(&h).as_str(), count(&h).as_str(), steps_done(&h)), ("6 replaced.", "0 of 0", undo + 1));
    assert_eq!(texts(&h), ["cow and dog", "a cow", "The cow sleeps\nand one cow more", "cow", "cowegory", "bird"]);
    press(&mut h, &["Ctrl+Z"]);
    assert_eq!((all(&h), said(&h).as_str()), (before.clone(), ""));
    press(&mut h, &["Escape", "Delete"]);
    assert_eq!(all(&h), before);
    // With nothing to put in their place.
    press(&mut h, &["Ctrl+H", "\"cat", "Tab", "Ctrl+A", "Delete"]);
    h.get_by_label("Replace all").click();
    steps(&mut h, 4);
    assert_eq!((said(&h).as_str(), texts(&h)[0].as_str()), ("6 removed.", " and dog"));
    h.get_by_label("Replace all").click();
    steps(&mut h, 4);
    assert_eq!(said(&h), "No results for \"cat\".");
}

#[test]
fn match_case_and_whole_words() {
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat"]);
    h.get_by_label("Options").click();
    steps(&mut h, 4);
    h.get_by_label("Match case").click();
    steps(&mut h, 4);
    assert!(count(&h).ends_with("of 5") || count(&h) == "5 found", "{}", count(&h));
    h.get_by_label("Whole words").click();
    steps(&mut h, 4);
    assert!(count(&h).ends_with("of 4") || count(&h) == "4 found", "{}", count(&h));
}

/// An Undo in the bar brings no old selection back: Delete after it would remove the box that was selected
/// before the search.
#[test]
fn an_undo_in_the_bar_selects_nothing() {
    let mut h = cats();
    let id = h.state().0.app.session.active().unwrap().selection.shapes[0];
    let sel = deckcraft_engine::TextSel { shape: id, anchor: (0, 0), caret: (0, 3), ..Default::default() };
    h.state_mut().0.app.session.select(|_, s| s.text = Some(sel)).unwrap();
    steps(&mut h, 2);
    let before = all(&h);
    press(&mut h, &["Ctrl+H"]);
    assert_eq!(count(&h), "6 found", "control: nothing was stepped to, the box is still selected");
    h.get_by_label("Replace all").click();
    steps(&mut h, 4);
    assert_ne!(all(&h), before, "control: replaced");
    press(&mut h, &["Ctrl+Z", "Escape", "Delete", "\"x"]);
    assert_eq!(all(&h), before);
}

/// Somebody changes the words: their mark is gone at once, not when the count is made again.
#[test]
fn no_mark_stays_on_words_that_changed() {
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat"]);
    assert_eq!(h.state().0.app.find_marks.marks.len(), 1, "control");
    change(&mut h, |d| Arc::make_mut(&mut d.slides[0]).shapes.last_mut().unwrap().text = Some(TextBody::from_text("a long dog")));
    steps(&mut h, 1);
    assert_eq!(count(&h), "6 found", "control: not counted again yet");
    assert_eq!((h.state().0.app.find_marks.marks.len(), marks(&h)), (0, (None, None)));
}

/// The bar is in the shared typeface, as in Sheets, not in the one of Slides' own controls.
#[test]
fn the_bar_is_in_the_house_face() {
    let mut h = cats();
    press(&mut h, &["Ctrl+H", "\"cat"]);
    h.get_by_label("Options").click();
    steps(&mut h, 4);
    let drawn = crate::menus_tests::painted(&h);
    for text in ["cat", "1 of 6", "Replace with", "Replace", "Replace all", "Match case", "Whole words"] {
        let faces: Vec<_> = drawn.iter().flat_map(|(_, runs)| runs).filter(|(t, _)| t == text).map(|(_, f)| f.clone()).collect();
        assert_eq!(faces, [crate::menus_tests::house()], "{text}");
    }
}

/// Words in a hidden object, or in a hidden group, are searched and replaced too: the bar says so, because the
/// slide shows nothing there.
#[test]
fn a_match_in_a_hidden_object_is_named() {
    let mut h = cats();
    change(&mut h, |d| {
        Arc::make_mut(&mut d.slides[0]).shapes.last_mut().unwrap().hidden = true;
        Arc::make_mut(&mut d.slides[2]).shapes.last_mut().unwrap().hidden = true;
    });
    steps(&mut h, 2);
    press(&mut h, &["Ctrl+H", "\"cat"]);
    assert_eq!(count(&h), "1 of 6, in a hidden object");
    press(&mut h, &["Enter"]);
    assert_eq!(count(&h), "2 of 6", "control: this one is seen");
    press(&mut h, &["Shift+F3", "Shift+F3"]);
    assert_eq!(count(&h), "6 of 6, in a hidden object", "in the hidden group");
    press(&mut h, &["Tab", "\"cow"]);
    h.get_by_label("Replace all").click();
    steps(&mut h, 4);
    assert_eq!(said(&h), "6 replaced, 2 in hidden objects.");
}

/// A cell under a merged one, as an imported file can have it, shows nothing either.
#[test]
fn a_match_under_a_merged_cell_is_named() {
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat"]);
    (0..4).for_each(|_| press(&mut h, &["Enter"]));
    assert_eq!(count(&h), "5 of 6", "control");
    change(&mut h, |d| {
        for s in &mut Arc::make_mut(&mut d.slides[2]).shapes {
            if let ShapeKind::Table(t) = &mut s.kind {
                t.rows.iter_mut().flat_map(|r| &mut r.cells).filter(|c| c.text.text() == "Cat").for_each(|c| c.v_merge = true);
            }
        }
    });
    steps(&mut h, 40);
    assert_eq!(count(&h), "5 of 6, in a hidden object");
}

/// Somebody else edits, moves or deletes what is shown: Replace changes nothing nobody has seen.
#[test]
fn a_match_that_changed_or_is_gone_is_not_replaced() {
    type Change = fn(&mut deckcraft_model::Presentation);
    let changes: [(&str, Change); 3] = [
        ("other words", |d| Arc::make_mut(&mut d.slides[1]).shapes.last_mut().unwrap().text = Some(TextBody::from_text("one cat"))),
        ("the box is gone", |d| drop(Arc::make_mut(&mut d.slides[1]).shapes.pop())),
        ("the slide is gone", |d| drop(d.slides.remove(1))),
    ];
    for (what, f) in changes {
        let mut h = cats();
        press(&mut h, &["Ctrl+H", "\"cat", "Tab", "\"cow", "Shift+Tab", "Enter"]);
        assert_eq!(count(&h), "2 of 6");
        change(&mut h, f);
        let before = all(&h);
        h.get_by_label("Replace").click();
        steps(&mut h, 4);
        assert_eq!(all(&h), before, "{what}: it only shows one");
        assert!(count(&h).contains(" of "), "{what}: {}", count(&h));
        press(&mut h, &["Escape", "Delete", "Enter"]);
        assert_eq!(all(&h), before, "{what}: and no key changes it");
    }
}

/// Whole words: "cat" became "cats", which still has the old letters in the old place. Replace before the
/// count is made again changes nothing, and shows no error of the engine.
#[test]
fn a_word_that_grew_is_not_replaced_before_the_next_count() {
    let mut h = cats();
    press(&mut h, &["Ctrl+H", "\"cat"]);
    h.get_by_label("Options").click();
    steps(&mut h, 4);
    h.get_by_label("Whole words").click();
    steps(&mut h, 4);
    press(&mut h, &["Escape", "Ctrl+H", "Tab", "\"cow", "Shift+Tab", "Enter"]);
    let was = count(&h);
    assert!(was.contains(" of 5"), "control: whole words only: {was}");
    // The mouse is on Replace already; it goes down in the frame in which the word grows and up in the
    // next, as in a browser. A click by name takes three, longer than the pause.
    let at = h.get_by_label("Replace").rect().center();
    h.input_mut().events.push(Event::PointerMoved(at));
    steps(&mut h, 2);
    let slide = slide(&h);
    change(&mut h, |d| {
        Arc::make_mut(&mut d.slides[slide]).shapes.last_mut().unwrap().text = Some(TextBody::from_text(["cats and dog", "a cats"][slide]))
    });
    let before = all(&h);
    for pressed in [true, false] {
        let button = egui::PointerButton::Primary;
        h.input_mut().events.push(Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::default() });
        steps(&mut h, 1);
    }
    assert_eq!((all(&h), said(&h).as_str()), (before.clone(), ""));
    steps(&mut h, 4);
    assert_eq!(all(&h), before);
    assert!(count(&h).contains(" of 4"), "it was pressed, or counted since, and shows another: {}", count(&h));

    // Control: the same click replaces a word that is still what it was.
    for pressed in [true, false] {
        let button = egui::PointerButton::Primary;
        h.input_mut().events.push(Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::default() });
        steps(&mut h, 1);
    }
    steps(&mut h, 1);
    assert_ne!(all(&h), before, "control: this is a click");
}

/// The bar is open on the notes "qzwrld house cat", its box has the keyboard. The unknown word stands first:
/// `menu_with` presses Escape after a word without the row, and that takes the keyboard from the notes.
fn beside_the_dictionary() -> (WordsHeld, Deck) {
    use crate::word_menu_tests::english;
    let words = english();
    let mut h = cats();
    crate::spelling::add_for_tests(&words, "Qzslide");
    run(&mut h, "slide.notes", json!({"text": "qzwrld house cat"}));
    press(&mut h, &["Ctrl+F", "\"cat"]);
    if !h.state().0.app.ui.notes {
        h.state_mut().0.app.ui.notes = true;
        steps(&mut h, 4);
    }
    (words, h)
}

fn find_words(h: &Deck) -> String {
    let s = &h.state().0;
    s.shell.find.state(&s.app)["find"].as_str().unwrap().to_string()
}

fn notes(h: &Deck) -> String {
    h.state().0.app.session.active().unwrap().doc.slides[0].notes_text()
}

/// Into the notes with the mouse, as in a browser: down in one frame, up in a later one.
fn click_notes(h: &mut Deck) {
    let at = h.query_all_by_role(egui::accesskit::Role::MultilineTextInput).next().unwrap().rect().left_top() + egui::vec2(20.0, 9.0);
    h.input_mut().events.push(Event::PointerMoved(at));
    for pressed in [true, false] {
        let button = egui::PointerButton::Primary;
        h.input_mut().events.push(Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::default() });
        steps(h, 2);
    }
}

/// The right-click menu on a word while the bar is open: Escape closes the menu and not the bar too, "My
/// dictionary" has its own keys, and after it the keyboard is in the text again. All as without the bar.
#[test]
fn the_word_menu_and_the_dictionary_beside_the_open_bar() {
    use crate::word_menu_tests::{OPEN, click, esc, has, menu_with};
    for bar in [false, true] {
        let (_words, mut h) = beside_the_dictionary();
        if !bar {
            press(&mut h, &["Escape"]);
            h.state_mut().0.app.ui.notes = true;
            steps(&mut h, 4);
        }
        let before = all(&h);
        click_notes(&mut h);
        assert!(menu_with(&mut h, OPEN));
        esc(&mut h);
        assert_eq!((has(&h, OPEN), open(&h)), (false, bar), "the menu only");
        // egui's Escape takes the keyboard from the notes too, with the bar and without.
        click_notes(&mut h);
        assert!(menu_with(&mut h, OPEN));
        click(&mut h, OPEN);
        assert!(crate::spelling::dictionary_open());
        press(&mut h, &["\"qzs", "Ctrl+F", "F3"]);
        assert_eq!(crate::spelling::state()["window"]["find"], "qzs");
        press(&mut h, &["Escape", "Escape"]);
        assert_eq!((crate::spelling::dictionary_open(), open(&h)), (false, bar), "the window only");
        assert_eq!((find_words(&h).as_str(), all(&h)), ("cat", before));
        press(&mut h, &["\"Z"]);
        assert_eq!(find_words(&h), "cat");
        press(&mut h, &["Ctrl+F", "\"house"]);
        assert_eq!(find_words(&h), "house");
        // The notes keep a draft until the keyboard leaves them, so they are read only now.
        assert_eq!(notes(&h).matches('Z').count(), 1, "bar {bar}: typed in the notes: {}", notes(&h));
        press(&mut h, &["Escape"]);
        assert!(!open(&h));
    }
}

/// The message after "Add to dictionary" is clicked while the bar has the keyboard: the bar keeps it, as a text
/// does, and has it again after "My dictionary". Otherwise the next Enter would add a slide.
#[test]
fn a_click_on_the_message_leaves_the_keyboard_in_the_bar() {
    use crate::word_menu_tests::{click, menu_with};
    let (_words, mut h) = beside_the_dictionary();
    assert!(menu_with(&mut h, "Add to dictionary"));
    click(&mut h, "Add to dictionary");
    press(&mut h, &["Ctrl+F", "\"ca"]);
    click(&mut h, "My dictionary");
    assert!(crate::spelling::dictionary_open());
    press(&mut h, &["Escape", "Escape"]);
    assert!(!crate::spelling::dictionary_open() && open(&h));
    let before = all(&h);
    press(&mut h, &["\"t"]);
    assert_eq!((find_words(&h).as_str(), all(&h) == before), ("cat", true), "typed on in the bar");
    let was = count(&h);
    press(&mut h, &["Enter"]);
    assert!(count(&h) != was && all(&h) == before, "the next match, no new slide: {}", count(&h));
    assert!(menu_with(&mut h, crate::word_menu_tests::REMOVE_ADDED));
    click(&mut h, crate::word_menu_tests::REMOVE_ADDED);
    press(&mut h, &["Ctrl+F", "\"ca"]);
    click(&mut h, "Undo");
    press(&mut h, &["\"t"]);
    assert_eq!((find_words(&h).as_str(), all(&h) == before), ("cat", true), "after Undo too");
}

/// A deck with many slides: the letters wait for a pause, so that typing doesn't stand still.
#[test]
fn many_slides_wait_for_a_pause_in_typing() {
    let many = || {
        let mut h = cats();
        change(&mut h, |d| {
            for i in 0..100 {
                let mut s = (*d.slides[0]).clone();
                s.id.0 += 10_000 + i;
                d.slides.push(Arc::new(s));
            }
        });
        steps(&mut h, 2);
        press(&mut h, &["Ctrl+H"]);
        h
    };
    let letters = |h: &mut Deck, word: &str| {
        for c in word.chars() {
            h.input_mut().events.push(Event::Text(c.into()));
            steps(h, 1);
            assert_eq!((count(h).as_str(), h.state().0.app.find_marks.marks.len()), ("", 0), "at {c}");
        }
    };
    let mut h = many();
    letters(&mut h, "cat");
    steps(&mut h, 40);
    assert_eq!((count(&h).as_str(), marks(&h).0.is_some()), ("1 of 106", true), "after the pause");
    letters(&mut h, "e");
    steps(&mut h, 40);
    assert_eq!(count(&h), "1 of 1", "other words, from the match that was shown");

    // Enter doesn't wait, and goes where it goes in a small deck.
    let (mut fast, mut small) = (many(), cats());
    letters(&mut fast, "cat");
    fast.input_mut().events.extend(keys("Enter"));
    steps(&mut fast, 2);
    press(&mut small, &["Ctrl+H", "\"cat", "Enter"]);
    assert_eq!((count(&fast).as_str(), slide(&fast)), ("2 of 106", slide(&small)));

    // Replace right after the letters shows a match first.
    // The last letter comes with the click: a click here takes more frames than the pause is long.
    let mut h = many();
    letters(&mut h, "ca");
    let before = all(&h);
    h.input_mut().events.push(Event::Text("t".into()));
    h.get_by_label("Replace").click();
    steps(&mut h, 4);
    assert_eq!((all(&h), count(&h).ends_with(" of 106")), (before, true), "{}", count(&h));

    // Closed while they wait: the next time starts afresh.
    let mut h = many();
    letters(&mut h, "cat");
    press(&mut h, &["Escape"]);
    steps(&mut h, 40);
    assert!(!open(&h) && h.state().0.app.find_marks.marks.is_empty());
    press(&mut h, &["F3"]);
    assert!(count(&h).ends_with(" of 106"), "{}", count(&h));
}

/// The person went to another slide: Replace shows a match first.
#[test]
fn replace_after_going_elsewhere_only_shows() {
    let mut h = cats();
    press(&mut h, &["Ctrl+H", "\"cat", "Tab", "\"cow"]);
    run(&mut h, "slide.go", json!({"index": 2}));
    steps(&mut h, 3);
    assert_eq!(count(&h), "6 found");
    let before = all(&h);
    h.get_by_label("Replace").click();
    steps(&mut h, 4);
    assert_eq!((all(&h), count(&h).as_str()), (before, "5 of 6"));
}

#[test]
fn a_viewer_finds_and_replaces_nothing() {
    let mut h = cats();
    h.state_mut().1.view_only = true;
    steps(&mut h, 2);
    let before = all(&h);
    press(&mut h, &["Ctrl+H", "\"cat", "Enter"]);
    assert_eq!(count(&h), "2 of 6");
    assert!(h.query_by_label("Replace all").is_none() && h.query_by_label("Replace").is_none());
    let (s, d) = h.state_mut();
    let refused = s.shell.command(&mut s.app, Some(&*d), "text.replace", json!({"text": "cat", "with": "cow"}));
    assert!(refused.is_err());
    assert_eq!(all(&h), before);
}

/// A slide on "Fit" has its size back, and the notes are closed again when the bar had opened them.
#[test]
fn the_page_is_as_it_was_afterwards() {
    for notes in [false, true] {
        let mut h = cats();
        h.state_mut().0.app.ui.notes = notes;
        steps(&mut h, 4);
        let size = |h: &Deck| (h.state().0.app.slide_rect, h.state().0.app.ui.notes);
        let before = size(&h);
        press(&mut h, &["Ctrl+H", "\"cat", "Enter", "Enter"]);
        assert_eq!(count(&h), "3 of 6, in the notes");
        assert!(h.state().0.app.ui.notes && marks(&h).1.is_some());
        assert_ne!(size(&h), before, "control: the bar takes room");
        press(&mut h, &["Escape"]);
        steps(&mut h, 3);
        assert_eq!(size(&h), before, "notes open: {notes}");
    }
}

/// Zoomed in, the match is scrolled to; so is one far down in long notes.
#[test]
fn the_match_is_scrolled_into_view() {
    let mut h = cats();
    change(&mut h, |d| {
        let s = Arc::make_mut(&mut d.slides[1]);
        s.notes = TextBody::from_text(&format!("{}zebra", "line\n".repeat(80)));
        s.shapes.last_mut().unwrap().xfrm.as_mut().unwrap().y = 420.0;
        s.shapes.last_mut().unwrap().text = Some(TextBody::from_text("a mouse"));
    });
    h.state_mut().0.app.ui.zoom = Some(3.0);
    steps(&mut h, 3);
    press(&mut h, &["Ctrl+F", "\"mouse"]);
    steps(&mut h, 3);
    let (r, page) = (marks(&h).0.unwrap(), h.state().0.app.canvas_rect.unwrap());
    assert!(page.contains_rect(r), "{r:?} in {page:?}");
    press(&mut h, &["Ctrl+F", "\"zebra"]);
    steps(&mut h, 20);
    let (r, page) = (marks(&h).1.unwrap(), h.state().0.app.canvas_rect.unwrap());
    let screen = h.ctx.content_rect();
    assert!(r.top() > page.bottom() - 2.0 && r.bottom() < screen.bottom(), "{r:?} under {page:?} in {screen:?}");
}

#[test]
fn it_closes_for_a_show_the_history_the_file_view_and_another_file() {
    type Go = fn(&mut Deck);
    let away: [(&str, Go); 4] = [
        ("a show", |h| run(h, "show.fromStart", json!({}))),
        ("the history", |h| h.state().1.panel.set(true)),
        ("not there yet", |h| h.state().1.opening.set(true)),
        ("another file", |h| {
            *h.state().1.file.borrow_mut() = "f2".into();
            run(h, "file.new", json!({}));
        }),
    ];
    for (what, go) in away {
        let mut h = cats();
        press(&mut h, &["Ctrl+F", "\"cat"]);
        assert!(open(&h));
        go(&mut h);
        steps(&mut h, 3);
        assert!(!open(&h), "{what}");
        assert_eq!(marks(&h), (None, None), "{what}");
        if what != "another file" {
            press(&mut h, &["Ctrl+F"]);
            assert!(!open(&h) && h.state().0.app.dialog.is_none(), "{what}: nor does it open there");
        }
    }
    // The same file read again: the words stay, nothing is shown yet.
    let mut h = cats();
    press(&mut h, &["Ctrl+F", "\"cat"]);
    run(&mut h, "file.new", json!({}));
    run(&mut h, "shape.insert", json!({"preset": "rect", "rect": [80, 60, 300, 80], "text": "cat"}));
    steps(&mut h, 4);
    assert!(open(&h));
    assert_eq!(count(&h), "1 found");
}

/// Every way to Find opens the bar, never DeckCraft's window.
#[test]
fn the_menu_and_the_commands_open_the_bar() {
    let ways: [(&str, fn(&mut Deck)); 3] = [
        ("menu", |h| {
            h.get_by_label("Edit").click();
            steps(h, 3);
            h.get_by_label_contains(menus::FIND_REPLACE.name).click();
        }),
        ("DeckCraft's command", |h| run(h, "app.replace", json!({}))),
        ("by name", |h| {
            let (s, d) = h.state_mut();
            s.shell.command(&mut s.app, Some(&*d), "app.replace", json!({})).unwrap();
        }),
    ];
    for (what, go) in ways {
        let mut h = cats();
        go(&mut h);
        steps(&mut h, 5);
        assert!(open(&h) && h.state().0.app.dialog.is_none(), "{what}");
        assert!(h.query_by_label("Replace all").is_some(), "{what}");
        press(&mut h, &["\"dog"]);
        assert_eq!(count(&h), "1 of 1", "{what}: the box has the keyboard");
    }
}

#[test]
fn it_starts_with_the_selected_words() {
    let mut h = cats();
    let id = h.state().0.app.session.active().unwrap().selection.shapes[0];
    let sel = deckcraft_engine::TextSel { shape: id, anchor: (0, 11), caret: (0, 8), ..Default::default() };
    h.state_mut().0.app.session.select(|_, s| s.text = Some(sel)).unwrap();
    steps(&mut h, 2);
    press(&mut h, &["Ctrl+F"]);
    assert_eq!(h.state().0.shell.find.state(&h.state().0.app)["find"], "dog");
    assert_eq!(count(&h), "1 found");
    let before = all(&h);
    press(&mut h, &["Enter"]);
    assert_eq!(count(&h), "1 of 1");
    press(&mut h, &["Escape", "\"x", "Delete"]);
    assert_eq!(all(&h), before, "the box isn't being typed in any more");
}

#[test]
fn a_match_is_shown_from_every_view() {
    for view in ["view.sorter", "view.slideMaster"] {
        let mut h = cats();
        run(&mut h, view, json!({}));
        steps(&mut h, 3);
        press(&mut h, &["Ctrl+F", "\"cat", "Enter"]);
        assert!(count(&h).contains(" of 6"), "{view}: {}", count(&h));
        assert_eq!(h.state().0.app.ui.view, ViewMode::Normal, "{view}");
        assert!(marks(&h).0.is_some() || marks(&h).1.is_some(), "{view}");
    }
}

/// F3 without Ctrl is ours too; the browser's own find box took the keyboard.
#[test]
fn the_browser_leaves_f3_alone() {
    assert!(crate::menu_keys::ours("F3", "F3", false, false, false) && crate::menu_keys::ours("F3", "F3", false, false, true));
    assert!(!crate::menu_keys::ours("F3", "F3", true, false, false) && !crate::menu_keys::ours("F3", "F3", false, true, false));
    assert!(!crate::menu_keys::ours("f", "KeyF", false, false, false));
}
