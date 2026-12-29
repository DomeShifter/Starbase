//! Card 360 (S2): a real click on a suggestion's removed or added text opens one card in the
//! margin for the whole suggestion; the tick accepts it and the cross rejects it; people who may
//! not change the document see the card without the buttons. Driven through the whole window
//! (kittest), with real pointer events, so the hit-test is what is tested.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::{Value, json};

use crate::shell_tests::{Win, body_text, run, steps, type_text, window};

/// "Keep old words" with "old" typed over by "new" in Suggesting mode, the caret out of the way
/// at the end, and a frame or two drawn.
fn replaced() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep old words");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 8}}));
    type_text(&mut h, "new");
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}}));
    steps(&mut h, 3);
    h
}

/// The open card as the test hook reports it (null when closed): author, line, buttons.
fn card(h: &mut Harness<'static, Win>) -> Value {
    let c = h.state().app.canvas.suggestion.as_ref().map(|c| json!({ "author": c.author, "line": c.line, "buttons": c.buttons }));
    c.unwrap_or(Value::Null)
}

fn suggestions(h: &mut Harness<'static, Win>) -> Value {
    h.state_mut().app.run("review.trackedSuggestions", json!({})).unwrap()
}

/// The screen point just right of the caret when it sits at `off` in the first paragraph.
fn point_after(h: &mut Harness<'static, Win>, off: usize) -> egui::Pos2 {
    run(h, "select.range", json!({"anchor": {"block": 0, "off": off}, "focus": {"block": 0, "off": off}}));
    steps(h, 2);
    let (p, height) = wordcraft_ui_egui::canvas::caret_screen(&mut h.state_mut().app).expect("the caret is on a page");
    egui::pos2(p.x + 2.0, p.y + height / 2.0)
}

/// A real pointer click: move, press, release.
fn click_at(h: &mut Harness<'static, Win>, pos: egui::Pos2) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        steps(h, 1);
    }
    steps(h, 3);
}

/// Where the removed word "old" and the added word "new" start in the paragraph.
fn offsets(h: &mut Harness<'static, Win>) -> (usize, usize) {
    let text = body_text(h);
    (text.find("old").unwrap(), text.find("new").unwrap())
}

/// A click in the middle of the removed (or added) word.
fn click_word(h: &mut Harness<'static, Win>, start: usize) {
    let p = point_after(h, start + 1);
    click_at(h, p);
}

const LINE: &str = "Replace: old with new";

#[test]
fn click_on_removed_or_added_text_shows_the_same_replace_card() {
    let mut h = replaced();
    assert_eq!(suggestions(&mut h).as_array().map(Vec::len), Some(1), "one suggestion");
    assert!(card(&mut h).is_null(), "no card before a click");
    let (old, new) = offsets(&mut h);
    for start in [old, new] {
        let plain = point_after(&mut h, 2);
        click_at(&mut h, plain);
        assert!(card(&mut h).is_null());
        click_word(&mut h, start);
        let c = card(&mut h);
        assert_eq!(c["line"], LINE, "a click at {start}: {c}");
        assert_eq!(c["buttons"], true);
        assert!(h.query_all(By::new().label(LINE)).next().is_some(), "the card's line is on the page as one label");
        for label in ["Accept", "Reject"] {
            assert!(h.query_all(By::new().label(label)).next().is_some(), "the card has {label}");
        }
    }
}

#[test]
fn tick_accepts_the_whole_suggestion_and_one_undo_brings_it_back() {
    let mut h = replaced();
    let (old, _) = offsets(&mut h);
    click_word(&mut h, old);
    assert_eq!(card(&mut h)["line"], LINE);
    h.get(By::new().label("Accept")).click();
    steps(&mut h, 3);
    assert_eq!(body_text(&mut h), "Keep new words", "the new text stays, the removed text goes");
    assert_eq!(suggestions(&mut h).as_array().map(Vec::len), Some(0));
    assert!(card(&mut h).is_null(), "the card closes");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(suggestions(&mut h).as_array().map(Vec::len), Some(1), "one Undo brings the whole suggestion back");
}

#[test]
fn cross_rejects_the_whole_suggestion_and_the_original_stays() {
    let mut h = replaced();
    let (_, new) = offsets(&mut h);
    click_word(&mut h, new);
    h.get(By::new().label("Reject")).click();
    steps(&mut h, 3);
    assert_eq!(body_text(&mut h), "Keep old words", "the suggestion disappears, the original stays");
    assert_eq!(suggestions(&mut h).as_array().map(Vec::len), Some(0));
    assert!(card(&mut h).is_null());
}

#[test]
fn no_card_while_typing_or_moving_the_caret() {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep old words");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 8}}));
    type_text(&mut h, "new");
    assert!(card(&mut h).is_null(), "typing over a selection opens no card");
    type_text(&mut h, "er");
    assert!(card(&mut h).is_null(), "more typing opens none either");
    // The caret walks through the suggestion with the keys: still none.
    for _ in 0..6 {
        run(&mut h, "caret.left", json!({}));
        assert!(card(&mut h).is_null(), "caret movement opens no card");
    }
    assert_eq!(suggestions(&mut h).as_array().map(Vec::len), Some(1));
}

#[test]
fn the_card_closes_when_the_caret_moves_or_another_click_lands() {
    let mut h = replaced();
    let (old, _) = offsets(&mut h);
    click_word(&mut h, old);
    assert!(!card(&mut h).is_null());
    run(&mut h, "caret.right", json!({}));
    assert!(card(&mut h).is_null(), "the caret moved");
    click_word(&mut h, old);
    assert!(!card(&mut h).is_null());
    let plain = point_after(&mut h, 2);
    click_at(&mut h, plain);
    assert!(card(&mut h).is_null(), "a click on plain text closes it");
    click_word(&mut h, old);
    type_text(&mut h, "x");
    assert!(card(&mut h).is_null(), "typing closes it");
}

/// Who may settle a suggestion: the editor (including the person whose suggestion it is) sees the
/// tick and the cross; a viewer, a commenter, a public link (viewing) and a protected document see
/// the card without them.
#[test]
fn only_people_who_may_edit_get_the_buttons() {
    type Setup = fn(&mut Harness<'static, Win>);
    let roles: [(&str, bool, Setup); 6] = [
        ("owner or editor (own suggestion)", true, |_| {}),
        ("viewer", false, |h| run(h, "view.viewing", json!({"value": true}))),
        ("public link", false, |h| run(h, "view.viewing", json!({"value": true}))),
        ("commenter", false, |h| run(h, "view.commenting", json!({"value": true}))),
        ("tracked-changes protection", false, |h| h.state_mut().app.session.doc.settings.protection = Some("trackedChanges".into())),
        ("read-only protection", false, |h| h.state_mut().app.session.doc.settings.protection = Some("readOnly".into())),
    ];
    for (who, buttons, setup) in roles {
        let mut h = replaced();
        let (old, _) = offsets(&mut h);
        setup(&mut h);
        steps(&mut h, 2);
        let before = body_text(&mut h);
        click_word(&mut h, old);
        let c = card(&mut h);
        assert_eq!(c["line"], LINE, "{who} still sees the card: {c}");
        assert_eq!(c["buttons"], buttons, "{who}");
        for label in ["Accept", "Reject"] {
            assert_eq!(h.query_all(By::new().label(label)).next().is_some(), buttons, "{who}: {label}");
        }
        assert_eq!(body_text(&mut h), before, "{who}: nothing changed");
    }
}

#[test]
fn an_added_or_removed_only_suggestion_says_add_or_delete() {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep words");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 4}, "focus": {"block": 0, "off": 4}}));
    type_text(&mut h, " good");
    let at = body_text(&mut h).find("good").unwrap();
    click_word(&mut h, at);
    assert_eq!(card(&mut h)["line"], "Add:  good", "an added text");
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}}));
    let at = body_text(&mut h).find("words").unwrap();
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": at}, "focus": {"block": 0, "off": at + 5}}));
    run(&mut h, "text.delete", json!({}));
    let at = body_text(&mut h).find("words").unwrap();
    click_word(&mut h, at);
    assert_eq!(card(&mut h)["line"], "Delete: words", "a removed text");
}

/// Round 2 (review #1137): Space or Enter on the focused page is a keyboard "click" for egui; it must
/// not open the card, even with the caret inside a suggestion.
#[test]
fn space_and_enter_inside_a_suggestion_open_no_card() {
    let mut h = replaced();
    let (old, _) = offsets(&mut h);
    // The caret inside the removed word, the page focused by a click on plain text first.
    let plain = point_after(&mut h, 2);
    click_at(&mut h, plain);
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": old + 1}, "focus": {"block": 0, "off": old + 1}}));
    // The pointer rests over the word (as a real user's does while typing) and the page has the keyboard.
    let over = point_after(&mut h, old + 1);
    h.input_mut().events.push(Event::PointerMoved(over));
    steps(&mut h, 2);
    assert!(h.state().app.canvas.focused, "the page has the keyboard focus, so Space and Enter are keyboard clicks for egui");
    for (key, text) in [(egui::Key::Space, Some(" ")), (egui::Key::Enter, None)] {
        let before = body_text(&mut h);
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
        if let Some(t) = text {
            h.input_mut().events.push(Event::Text(t.into()));
        }
        steps(&mut h, 1);
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
        steps(&mut h, 3);
        // Positive control: the key reached the page (it typed a space / split the paragraph).
        assert_ne!(body_text(&mut h), before, "{key:?} reached the page");
        assert!(card(&mut h).is_null(), "{key:?} opened the card");
    }
}

/// Round 2 (review #1137): with the host's comments hidden, an open suggestion card brings no comment
/// icons or cards with it. The control: shown comments do have their card.
#[test]
fn an_open_suggestion_card_respects_hidden_comments() {
    let mut h = replaced();
    run(&mut h, "select.text", json!({"text": "Keep"}));
    run(&mut h, "review.newComment", json!({"text": "about keep"}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}}));
    steps(&mut h, 3);
    let comment_ids = |h: &Harness<'static, Win>| h.state().app.canvas.balloon_rects.iter().filter(|(id, _)| *id != u32::MAX).count();
    // Offsets from the suggestion itself: the comment's marks sit in the paragraph text.
    let old = suggestions(&mut h)[0]["start"]["off"].as_u64().unwrap() as usize + 3;
    click_word(&mut h, old);
    let (txt, sg) = (body_text(&mut h), suggestions(&mut h));
    let dbg = format!(
        "old={old} text={txt:?} sel={:?} sugg={sg} rects={:?} card={:?}",
        h.state().app.session.sel,
        h.state().app.canvas.balloon_rects,
        h.state().app.canvas.suggestion
    );
    assert!(!card(&mut h).is_null(), "{dbg}");
    assert!(comment_ids(&h) > 0, "control: shown comments have their card beside the suggestion's");
    h.state_mut().app.set_comments_beside(wordcraft_ui_egui::CommentsBeside::Hidden);
    steps(&mut h, 3);
    click_word(&mut h, old);
    assert!(!card(&mut h).is_null(), "the suggestion card still opens");
    assert_eq!(comment_ids(&h), 0, "hidden comments draw no card or icon");
}

/// A 2 by 2 table below "Keep", with a word in each cell, then Suggesting on.
fn a_table() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep");
    run(&mut h, "text.newParagraph", json!({}));
    run(&mut h, "insert.table", json!({"rows": 2, "cols": 2}));
    for (i, word) in ["Fern", "three", "Moss", "seven"].into_iter().enumerate() {
        in_cell(&mut h, i / 2, i % 2);
        type_text(&mut h, word);
    }
    run(&mut h, "review.trackChanges", json!({"value": true}));
    h
}

/// The caret to the start of a cell of that table.
fn in_cell(h: &mut Harness<'static, Win>, row: usize, col: usize) {
    let at = json!({"story": "body", "path": [1, row, col, 0], "off": 0});
    run(h, "select.range", json!({"anchor": at, "focus": at}));
    steps(h, 2);
}

/// A real click just right of the start of that cell, and the card it opens.
fn click_cell(h: &mut Harness<'static, Win>, row: usize, col: usize) -> Value {
    in_cell(h, row, col);
    let (p, height) = wordcraft_ui_egui::canvas::caret_screen(&mut h.state_mut().app).expect("the caret is on a page");
    click_at(h, egui::pos2(p.x + 2.0, p.y + height / 2.0));
    card(h)
}

fn table_rows(h: &Harness<'static, Win>) -> usize {
    h.state().app.session.doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().find_map(|b| b.as_table()).map_or(0, |t| t.rows.len())
}

/// Card 648: a row that was added or deleted while Suggesting says so on its card, and both
/// buttons do what the card says, in one Undo step.
#[test]
fn a_suggested_row_has_a_card_that_names_it_and_both_buttons_work() {
    let cases = [
        ("table.insertRowBelow", 1, "", "Add row", [3, 2]),
        ("table.insertRowBelow", 1, "Sage", "Add row: Sage", [3, 2]),
        ("table.deleteRow", 0, "", "Delete row: Fern\nthree", [1, 2]),
    ];
    for (command, row, word, line, left) in cases {
        for (button, rows) in ["Accept", "Reject"].into_iter().zip(left) {
            let mut h = a_table();
            in_cell(&mut h, 0, 0);
            run(&mut h, command, json!({}));
            if !word.is_empty() {
                in_cell(&mut h, row, 0);
                type_text(&mut h, word);
            }
            let before = suggestions(&mut h);
            assert_eq!(before.as_array().map(Vec::len), Some(1), "one suggestion: {before}");
            let c = click_cell(&mut h, row, 0);
            assert_eq!(c["line"], line, "{command} {word}: {c}");
            assert_eq!(c["buttons"], true);
            h.get(By::new().label(button)).click();
            steps(&mut h, 3);
            assert_eq!(table_rows(&h), rows, "{line}, {button}");
            assert_eq!(suggestions(&mut h).as_array().map(Vec::len), Some(0), "{line}, {button}");
            assert!(card(&mut h).is_null(), "the card closes");
            run(&mut h, "edit.undo", json!({}));
            assert_eq!(suggestions(&mut h), before, "{line}, {button}: one Undo brings it back");
        }
    }
}
