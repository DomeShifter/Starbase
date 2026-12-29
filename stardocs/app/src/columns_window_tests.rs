//! Card 631: the window Columns, driven as a person does: the menu, clicks and keys.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use std::io::Read;

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::{Value, json};
use wordcraft_doc::Document;
use wordcraft_doc::section::{Columns, SectionProps};
use wordcraft_engine::io;
use wordcraft_geom::Region;

use crate::columns::is_on;
use crate::shell_tests::{Win, body_text, click, click_target, keys, menu, run, steps, type_text, window};

const CM: f32 = 72.0 / 2.54;
/// Five parts: one column; three widths of their own with a line; two from right to left with a line; twenty;
/// and two that are wider than the text.
const FILE: &[u8] = include_bytes!("testdata/word-columns.docx");

/// A window with `doc` in it, British.
fn with(doc: Document) -> Harness<'static, Win> {
    let mut h = window(1400.0);
    h.state_mut().app.session.system_region = Region::from_tag("en-GB");
    h.state_mut().app.session.set_document(doc);
    steps(&mut h, 4);
    h
}

/// Lines of 17 cm.
fn lines(text: &str) -> Harness<'static, Win> {
    let mut doc = Document::from_text(text);
    let x = &mut doc.last_section;
    (x.page_w, x.page_h, x.margin_left, x.margin_right) = (21.0 * CM, 29.7 * CM, 2.0 * CM, 2.0 * CM);
    with(doc)
}

fn file() -> Harness<'static, Win> {
    with(io::open_bytes("columns.docx", FILE).unwrap())
}

fn open(h: &mut Harness<'static, Win>) {
    menu(h, &["Format", "Columns", "More options…"]);
    assert!(shown(h).is_object(), "the window is open");
}

/// What the window shows, `null` when it is closed.
fn shown(h: &mut Harness<'static, Win>) -> Value {
    h.state_mut().state()["dialogs"]["columns"].clone()
}

fn pick(h: &mut Harness<'static, Win>, list: &str, choice: &str) {
    click_target(h, &format!("columns:{list}"));
    click_target(h, &format!("columns:{list}:{choice}"));
}

fn write(h: &mut Harness<'static, Win>, field: &str, text: &str) {
    click_target(h, &format!("columns:{field}"));
    keys(h, Modifiers::COMMAND, Key::A);
    type_text(h, text);
}

fn save(h: &mut Harness<'static, Win>) {
    click_target(h, "columns:save");
    steps(h, 2);
    let s = shown(h);
    assert!(s.is_null(), "{s}");
}

fn sections(h: &Harness<'static, Win>) -> Vec<SectionProps> {
    h.state().app.session.doc.sections().into_iter().map(|(_, x)| x.clone()).collect()
}

fn cols(h: &Harness<'static, Win>) -> Vec<Columns> {
    sections(h).into_iter().map(|x| x.columns).collect()
}

/// From the start of paragraph `a` to `off` in paragraph `b`.
fn select(h: &mut Harness<'static, Win>, a: u64, b: u64, off: u64) {
    run(h, "select.range", json!({"anchor": {"block": a, "off": 0}, "focus": {"block": b, "off": off}}));
}

/// The `w:cols` elements of the document as it would be saved, and everything else in its main part.
fn saved(h: &Harness<'static, Win>) -> (Vec<String>, String) {
    let file = io::save_bytes("columns.docx", &h.state().app.session.doc).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let (mut found, mut rest) = (Vec::new(), String::new());
    let mut parts = xml.split("<w:cols");
    rest.push_str(parts.next().unwrap());
    for part in parts {
        let own = part.find("</w:cols>").filter(|_| !part[..part.find('>').unwrap()].ends_with('/'));
        let end = own.map_or_else(|| part.find("/>").unwrap() + 2, |at| at + "</w:cols>".len());
        found.push(part[..end].to_string());
        rest.push_str(&part[end..]);
    }
    (found, rest)
}

#[test]
fn columns_window_keeps_what_was_not_touched() {
    for by_menu in [false, true] {
        let mut h = file();
        let before = sections(&h);
        assert_eq!(before.iter().map(|x| x.columns.count).collect::<Vec<_>>(), [1, 3, 2, 20, 2]);
        // The parts with three columns and with two.
        select(&mut h, 2, 5, "Two with a line".len() as u64);
        if by_menu {
            // The selected text is these two parts and nothing of the others, so no page is split.
            menu(&mut h, &["Format", "Columns", "Three"]);
        } else {
            open(&mut h);
            pick(&mut h, "to", "Pages");
            let s = shown(&mut h);
            assert_eq!((&s["count"], &s["line"], &s["save"]), (&Value::Null, &json!(true), &json!(false)), "{s}");
            write(&mut h, "count", "3");
            save(&mut h);
        }
        let after = sections(&h);
        for (i, (old, new)) in before.iter().zip(&after).enumerate() {
            let touched = i == 1 || i == 2;
            let expect = Columns { count: 3, widths: Vec::new(), ..old.columns.clone() };
            assert_eq!(new.columns, if touched { expect } else { old.columns.clone() }, "part {i}, menu {by_menu}");
            assert_eq!(SectionProps { columns: old.columns.clone(), ..new.clone() }, *old, "part {i}");
        }
        assert_ne!(after[1].columns.space, after[2].columns.space, "each its own gap");
    }
}

#[test]
fn columns_window_leaves_twenty_columns() {
    let mut h = file();
    select(&mut h, 6, 6, 0);
    let before = cols(&h);
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["count"], &s["note"], &s["save"]), (&json!(20), &Value::Null, &json!(false)), "{s}");
    click_target(&mut h, "columns:line");
    save(&mut h);
    let mut expect = before;
    expect[3].separator = true;
    assert_eq!(cols(&h), expect);
}

#[test]
fn columns_window_leaves_widths_that_do_not_fit() {
    let mut h = file();
    select(&mut h, 8, 8, 0);
    let before = cols(&h);
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["widths"], &s["more"], &s["note"]), (&json!("Own"), &json!(true), &Value::Null), "{s}");
    click_target(&mut h, "columns:line");
    assert_eq!(shown(&mut h)["note"], Value::Null);
    save(&mut h);
    let mut expect = before;
    expect[4].separator = true;
    assert_eq!(cols(&h), expect);
}

#[test]
fn columns_window_equal_and_back() {
    let mut h = file();
    select(&mut h, 2, 2, 0);
    let before = cols(&h);
    open(&mut h);
    pick(&mut h, "widths", "Equal");
    save(&mut h);
    let mut expect = before.clone();
    expect[1].widths.clear();
    assert_eq!(cols(&h), expect, "as far apart as the first two were, and the line stays");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(cols(&h), before);
    // And from equal ones to widths of one's own.
    let mut h = lines("Text");
    open(&mut h);
    click_target(&mut h, "columns:more");
    click_target(&mut h, "columns:options");
    pick(&mut h, "widths", "Left");
    save(&mut h);
    let w = cols(&h).remove(0).widths;
    assert!((w[1].0 - 2.0 * w[0].0).abs() < 0.1 && (w[0].0 + w[0].1 + w[1].0 - 17.0 * CM).abs() < 0.1, "{w:?}");
}

/// A choice that was taken back is not carried along to the pages of another choice.
#[test]
fn what_was_put_back_does_not_go_to_other_pages() {
    let mut h = file();
    select(&mut h, 4, 4, 0);
    let before = cols(&h);
    open(&mut h);
    click_target(&mut h, "columns:line");
    click_target(&mut h, "columns:line");
    pick(&mut h, "to", "Whole");
    let s = shown(&mut h);
    assert_eq!((&s["line"], &s["save"]), (&Value::Null, &json!(false)), "{s}");
    click_target(&mut h, "columns:cancel");
    assert_eq!(cols(&h), before);
}

/// The grey field says the space there is, and Mixed only where there is more than one.
#[test]
fn the_space_between_columns_of_their_own_widths_shows() {
    let mut h = lines("Text");
    open(&mut h);
    click_target(&mut h, "columns:more");
    click_target(&mut h, "columns:options");
    let space = shown(&mut h)["space"].clone();
    assert!(space.is_number());
    pick(&mut h, "widths", "Left");
    assert_eq!(shown(&mut h)["space"], space);
    pick(&mut h, "widths", "Own");
    write(&mut h, "gap:1", "2");
    assert!((shown(&mut h)["space"].as_f64().unwrap() - f64::from(2.0 * CM)).abs() < 0.1);
    let mut h = file();
    select(&mut h, 2, 2, 0);
    open(&mut h);
    assert_eq!(shown(&mut h)["space"], Value::Null, "25 and 15 points");
}

/// A space that can't be read is about nothing once there is one column.
#[test]
fn a_space_that_cannot_be_read_goes_with_the_other_columns() {
    let mut h = lines("Text");
    open(&mut h);
    write(&mut h, "count", "2");
    save(&mut h);
    open(&mut h);
    let space = shown(&mut h)["space"].clone();
    write(&mut h, "space", "wide");
    let s = shown(&mut h);
    assert!(s["note"].is_string() && s["save"] == json!(false), "{s}");
    write(&mut h, "count", "1");
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["save"]), (&Value::Null, &json!(true)), "{s}");
    // Two again: the space there was, not the words.
    write(&mut h, "count", "3");
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["space"], &s["save"]), (&Value::Null, &space, &json!(true)), "{s}");
    write(&mut h, "count", "1");
    save(&mut h);
    assert_eq!(cols(&h)[0].count, 1);
}

/// While the window is open One is a change of mind and Two brings the line back. Saved as one
/// column the line is gone: it doesn't turn up again with a later second column.
#[test]
fn a_line_saved_away_with_one_column_does_not_come_back() {
    let mut h = lines("Text");
    open(&mut h);
    write(&mut h, "count", "2");
    click_target(&mut h, "columns:line");
    save(&mut h);
    assert!(cols(&h)[0].separator);
    open(&mut h);
    write(&mut h, "count", "1");
    assert_eq!(shown(&mut h)["line"], json!(false));
    write(&mut h, "count", "2");
    assert_eq!(shown(&mut h)["line"], json!(true));
    write(&mut h, "count", "1");
    save(&mut h);
    open(&mut h);
    write(&mut h, "count", "2");
    assert_eq!(shown(&mut h)["line"], json!(false));
    save(&mut h);
    assert_eq!((cols(&h)[0].count, cols(&h)[0].separator), (2, false));
}

/// Pages of more than one size: widths that go to all of them fill the shortest line of text.
#[test]
fn widths_for_the_whole_document_fit_its_narrowest_page() {
    let mut doc = io::open_bytes("columns.docx", FILE).unwrap();
    let narrow = 10.0 * CM;
    let x = &mut doc.last_section;
    x.page_w = narrow + x.margin_left + x.margin_right;
    let mut h = with(doc);
    open(&mut h);
    pick(&mut h, "to", "Whole");
    write(&mut h, "count", "2");
    if !shown(&mut h)["more"].as_bool().unwrap() {
        click_target(&mut h, "columns:options");
    }
    pick(&mut h, "widths", "Left");
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["save"]), (&Value::Null, &json!(true)), "{s}");
    save(&mut h);
    for c in cols(&h) {
        let line: f32 = c.widths[0].0 + c.widths[0].1 + c.widths[1].0;
        assert!((line - narrow).abs() < 0.1, "{c:?}");
    }
}

#[test]
fn columns_window_balances_own_widths() {
    let mut h = lines("Text");
    open(&mut h);
    write(&mut h, "count", "3");
    click_target(&mut h, "columns:options");
    pick(&mut h, "widths", "Own");
    let rows = |h: &mut Harness<'static, Win>| -> Vec<[f32; 2]> { serde_json::from_value(shown(h)["rows"].clone()).unwrap() };
    let sum = |r: &[[f32; 2]]| (r[0][0] + r[0][1] + r[1][0] + r[1][1] + r[2][0]) / CM;
    let first = rows(&mut h);
    assert!((sum(&first) - 17.0).abs() < 0.01, "{first:?}");
    assert_eq!(shown(&mut h)["save"], true, "three instead of one");
    // The next one gives what the first takes.
    write(&mut h, "width:1", "6");
    let r = rows(&mut h);
    assert!((r[0][0] - 6.0 * CM).abs() < 0.1 && (sum(&r) - 17.0).abs() < 0.01 && r[2] == first[2], "{r:?}");
    // The last takes from the one before it.
    write(&mut h, "width:3", "5");
    let r = rows(&mut h);
    assert!((r[2][0] - 5.0 * CM).abs() < 0.1 && (r[0][0] - 6.0 * CM).abs() < 0.1 && (sum(&r) - 17.0).abs() < 0.01, "{r:?}");
    write(&mut h, "gap:1", "2");
    let r = rows(&mut h);
    assert!((r[0][1] - 2.0 * CM).abs() < 0.1 && (sum(&r) - 17.0).abs() < 0.01, "{r:?}");
    // There is no more to take: the number stops, and the other keeps the least.
    let gap = r[1][1];
    write(&mut h, "width:1", "40");
    let r = rows(&mut h);
    assert!((r[1][0] - 18.0).abs() < 0.1 && r[1][1] == gap && (sum(&r) - 17.0).abs() < 0.01, "{r:?}");
    // On the way from "4" to "40" and back nothing was lost.
    write(&mut h, "width:1", "4");
    let r = rows(&mut h);
    assert!((r[0][0] - 4.0 * CM).abs() < 0.1 && (sum(&r) - 17.0).abs() < 0.01, "{r:?}");
    write(&mut h, "width:2", "0.1");
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["save"]), (&json!("Type a width of at least 0.63 cm."), &json!(false)));
    write(&mut h, "width:2", "3");
    save(&mut h);
    let c = cols(&h).remove(0);
    assert!(c.count == 3 && c.widths.len() == 3 && (c.widths[1].0 - 3.0 * CM).abs() < 0.1, "{c:?}");
}

#[test]
fn columns_window_round_trip() {
    let mut h = file();
    let (before, rest) = saved(&h);
    assert_eq!(before.len(), 5);
    assert!(before[1].contains("w:equalWidth=\"0\"") && before[1].contains("w:sep"), "{before:?}");
    // The two from right to left: only their space.
    select(&mut h, 4, 4, 0);
    open(&mut h);
    write(&mut h, "space", "2");
    save(&mut h);
    let (after, rest_after) = saved(&h);
    assert_eq!(rest_after, rest, "nothing but the columns");
    for (i, (old, new)) in before.iter().zip(&after).enumerate() {
        // 2 cm is 1134 twentieths of a point.
        let expect = if i == 2 { old.replace("w:space=\"400\"", "w:space=\"1134\"") } else { old.clone() };
        assert_eq!(*new, expect, "part {i}");
    }
    assert_ne!(before[2], after[2]);
}

#[test]
fn columns_window_selection_is_one_undo() {
    let mut h = lines("One\nTwo\nThree\nFour");
    let before = h.state().app.session.doc.clone();
    select(&mut h, 1, 2, 3);
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["choices"], &s["to"]), (&json!(["Selected text only", "Whole document"]), &json!("Selected")));
    click_target(&mut h, "columns:more");
    click_target(&mut h, "columns:line");
    save(&mut h);
    let c: Vec<_> = cols(&h).iter().map(|c| (c.count, c.separator)).collect();
    assert_eq!(c, [(1, false), (2, true), (1, false)]);
    assert_eq!(body_text(&mut h).replace('\n', ""), "OneTwoThreeFour", "the text stays");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!((h.state().app.session.doc.sections().len(), &h.state().app.session.doc.body), (1, &before.body));
    assert!(!h.state().app.session.can_undo());
}

#[test]
fn cancel_escape_the_cross_and_what_is_there_already_write_nothing() {
    let mut h = file();
    select(&mut h, 4, 4, 0);
    let (before, rev) = (sections(&h), h.state().app.session.rev());
    for way in ["cancel", "close", "escape", "same"] {
        open(&mut h);
        if way == "same" {
            for text in ["5", "2"] {
                write(&mut h, "count", text);
            }
            write(&mut h, "space", "0.71");
            click_target(&mut h, "columns:line");
            click_target(&mut h, "columns:line");
            write(&mut h, "space", "20 pt");
            let s = shown(&mut h);
            assert_eq!(s["save"], false, "{s}");
            keys(&mut h, Modifiers::NONE, Key::Enter);
            assert!(shown(&mut h).is_object(), "a grey Save does nothing");
            click_target(&mut h, "columns:cancel");
        } else {
            click_target(&mut h, "columns:more");
            click_target(&mut h, "columns:line");
            assert_eq!(shown(&mut h)["save"], true);
            if way == "escape" { keys(&mut h, Modifiers::NONE, Key::Escape) } else { click_target(&mut h, &format!("columns:{way}")) }
        }
        steps(&mut h, 2);
        assert!(shown(&mut h).is_null(), "{way}");
        assert_eq!((sections(&h), h.state().app.session.rev()), (before.clone(), rev), "{way}");
        assert!(!h.state().app.session.can_undo(), "{way}: nothing to undo");
    }
}

#[test]
fn it_says_mixed_and_its_first_choice_is_what_the_menu_does() {
    let mut h = file();
    run(&mut h, "select.all", json!({}));
    let before = cols(&h);
    open(&mut h);
    pick(&mut h, "to", "Whole");
    let s = shown(&mut h);
    assert_eq!((&s["count"], &s["space"], &s["line"], &s["widths"]), (&Value::Null, &Value::Null, &Value::Null, &Value::Null), "{s}");
    write(&mut h, "count", "x");
    assert_eq!(shown(&mut h)["note"], "Type a number between 1 and 12.");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["count"], &s["save"]), (&Value::Null, &Value::Null, &json!(false)), "emptied it is Mixed again");
    click_target(&mut h, "columns:line");
    assert_eq!(shown(&mut h)["line"], true);
    save(&mut h);
    for (i, (old, new)) in before.iter().zip(cols(&h)).enumerate() {
        assert_eq!(new, Columns { separator: true, ..old.clone() }, "part {i}");
    }
    // The caret alone: its pages come first, as One, Two and Three.
    select(&mut h, 4, 4, 0);
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((s["choices"][1].as_str(), s["choices"].as_array().unwrap().len()), (Some("Whole document"), 2), "{s}");
    assert!(s["choices"][0].as_str().unwrap().starts_with("Only page"), "{s}");
    click_target(&mut h, "columns:cancel");
    let mut h = lines("Text");
    open(&mut h);
    assert!(crate::shell::targets(&h.ctx).get("columns:to").is_none(), "one part and nothing selected: no question");
    let s = shown(&mut h);
    assert_eq!((&s["more"], &s["line"]), (&json!(false), &json!(false)));
    click_target(&mut h, "columns:line");
    assert_eq!(shown(&mut h)["save"], false, "one column has no line");
}

#[test]
fn columns_too_narrow_for_the_page_are_refused() {
    let mut h = lines("Text");
    open(&mut h);
    write(&mut h, "count", "12");
    write(&mut h, "space", "1.4");
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["save"]), (&json!("The columns don't fit on this page."), &json!(false)), "{s}");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(shown(&mut h).is_object());
    write(&mut h, "space", "20");
    assert_eq!(shown(&mut h)["note"], "Type a space between 0 and 10.58 cm.");
    write(&mut h, "space", "0");
    save(&mut h);
    assert_eq!((cols(&h)[0].count, cols(&h)[0].space), (12, 0.0));
}

/// The last digit and Enter can arrive in one frame, and what follows is for the page.
#[test]
fn a_number_enter_and_a_letter_in_one_frame() {
    let mut h = lines("Text");
    open(&mut h);
    click_target(&mut h, "columns:count");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    let key = |pressed| egui::Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([egui::Event::Text("3".into()), key(true), key(false)]);
    steps(&mut h, 3);
    assert!(shown(&mut h).is_null());
    assert_eq!((cols(&h)[0].count, body_text(&mut h).trim()), (3, "Text"));
    type_text(&mut h, "!");
    assert!(body_text(&mut h).contains('!'), "the page has the keyboard again");
}

#[test]
fn typing_without_a_field_stays_out_of_the_page() {
    let mut h = lines("Text");
    open(&mut h);
    type_text(&mut h, "abc");
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    keys(&mut h, Modifiers::COMMAND, Key::B);
    click_target(&mut h, "columns:cancel");
    steps(&mut h, 3);
    assert_eq!(body_text(&mut h).trim(), "Text");
    assert!(!h.state().app.session.can_undo());
}

#[test]
fn a_document_that_changed_underneath_asks_for_another_look() {
    let mut h = lines("Text");
    open(&mut h);
    click_target(&mut h, "columns:more");
    // Somebody else's change arrives.
    h.state_mut().app.session.run("layout.columns", &json!({"patch": {"separator": true}})).unwrap();
    click_target(&mut h, "columns:save");
    assert_eq!(shown(&mut h)["note"], "The document has changed. Look at the page, then choose again.");
    assert_eq!(cols(&h)[0].count, 1);
    click_target(&mut h, "columns:more");
    save(&mut h);
    assert_eq!((cols(&h)[0].count, cols(&h)[0].separator), (3, true));
    // Another document: these choices were made for the one before.
    open(&mut h);
    h.state_mut().app.session.set_document(Document::from_text("Another"));
    steps(&mut h, 3);
    assert!(shown(&mut h).is_null());
}

/// Pressing Save leaves the field: that must not count as another look.
#[test]
fn a_document_that_changed_while_typing_asks_for_another_look() {
    let mut h = lines("Text");
    open(&mut h);
    write(&mut h, "count", "3");
    h.state_mut().app.session.run("layout.columns", &json!({"patch": {"separator": true}})).unwrap();
    click_target(&mut h, "columns:save");
    assert_eq!(shown(&mut h)["note"], "The document has changed. Look at the page, then choose again.");
    assert_eq!(cols(&h)[0].count, 1);
}

#[test]
fn suggesting_says_it_is_no_suggestion_and_makes_none() {
    let mut h = lines("Text");
    h.state_mut().app.session.doc.settings.track_changes = true;
    open(&mut h);
    click_target(&mut h, "columns:more");
    assert_eq!(shown(&mut h)["note"], "This is not a suggestion. It changes the document at once.");
    save(&mut h);
    run(&mut h, "review.rejectAll", json!({}));
    assert_eq!(cols(&h)[0].count, 2);
}

#[test]
fn viewers_and_commenters_cannot_open_it() {
    for commenting in [false, true] {
        let mut h = lines("Text");
        let view = &mut h.state_mut().app.session.view;
        *(if commenting { &mut view.commenting } else { &mut view.viewing }) = true;
        steps(&mut h, 2);
        click(&mut h, "Format");
        let grey = |n: egui_kittest::Node<'_>| n.accesskit_node().is_disabled();
        assert!(
            h.query_all(By::new().label_contains("Columns")).any(grey) || {
                click(&mut h, "Columns");
                h.query_all(By::new().label("More options…")).any(|n| n.accesskit_node().is_disabled())
            }
        );
        // WordCraft's own way to it.
        h.state_mut().app.run("ui.dialog", json!({"name": "columns"})).ok();
        steps(&mut h, 3);
        assert!(shown(&mut h).is_null() && h.state().app.dialog.is_none());
    }
}

#[test]
fn a_low_window_keeps_both_buttons() {
    for width in [1200.0, 1280.0] {
        let mut h = lines("Text");
        h.set_size(egui::vec2(width, 600.0));
        steps(&mut h, 4);
        open(&mut h);
        write(&mut h, "count", "12");
        write(&mut h, "space", "0.2");
        click_target(&mut h, "columns:options");
        pick(&mut h, "widths", "Own");
        steps(&mut h, 2);
        for name in ["columns:save", "columns:cancel"] {
            let at = crate::shell::targets(&h.ctx)[name].clone();
            assert!(at[1].as_f64().unwrap() < 590.0, "{name}: {at}");
        }
        click_target(&mut h, "columns:save");
        steps(&mut h, 2);
        assert!(shown(&mut h).is_null());
        assert_eq!(cols(&h)[0].count, 12);
        assert!(is_on(&h.state().app, 12), "even ones are written as even ones");
        assert!(cols(&h)[0].widths.is_empty());
    }
}

/// The first click lands on what the pointer is on: nothing moves after the window is seen.
#[test]
fn the_window_stands_still_from_the_first_time_it_is_seen() {
    for mut h in [file(), lines("Text")] {
        h.state_mut().app.run("ui.dialog", json!({"name": "columns"})).unwrap();
        let mut at = Vec::new();
        for _ in 0..12 {
            steps(&mut h, 1);
            let all = crate::shell::targets(&h.ctx);
            if let Some(y) = all.get("columns:save").and_then(|r| r[1].as_f64()) {
                at.push((y, all["columns:more"][1].as_f64().unwrap()));
            }
        }
        // The first frame only measures the window, unseen.
        assert!(at.len() > 6 && at[1..].iter().all(|y| *y == at[1]), "{at:?}");
        assert!(h.state().app.dialog.is_none(), "WordCraft's own is never there");
    }
}

/// The windows of WordCraft's that can still open in Docs. The list may only get shorter: a window of Docs' own
/// takes the place of each (`OwnWindow::takes`).
#[test]
fn only_these_windows_are_still_wordcrafts() {
    const NAMES: &[&str] = &[
        "font",
        "paragraph",
        "tabs",
        "borders",
        "insertTable",
        "pageSetup",
        "link",
        "bookmark",
        "wordCount",
        "zoom",
        "watermark",
        "phonetic",
        "newStyle",
        "modifyStyle",
        "manageStyles",
        "newTableStyle",
        "commands",
        "macros",
        "icons",
        "pasteSpecial",
        "about",
        "insertMergeField",
        "tableProperties",
        "tableCellMargins",
        "defineList",
        "trackChangesOptions",
        "customizeKeyboard",
        "customizeRibbon",
        "noteOptions",
        "templates",
        "organizer",
        "customProperties",
        "dateTime",
        "columns",
        "symbol",
        "field",
        "dropCap",
        "pageNumbers",
        "caption",
        "splitCells",
        "lineNumbers",
        "hyphenation",
    ];
    let mut still = Vec::new();
    for name in NAMES {
        let mut h = lines("Text");
        // Some need a table or a picture; those say so instead.
        h.state_mut().app.run("ui.dialog", json!({"name": name})).ok();
        steps(&mut h, 2);
        if h.state().app.dialog.is_some() {
            still.push(*name);
        }
    }
    assert_eq!(still, STILL_WORDCRAFT);
}

const STILL_WORDCRAFT: &[&str] = &[
    "font",
    "paragraph",
    "tabs",
    "insertTable",
    "bookmark",
    "zoom",
    "watermark",
    "phonetic",
    "newStyle",
    "manageStyles",
    "newTableStyle",
    "commands",
    "macros",
    "icons",
    "pasteSpecial",
    "insertMergeField",
    "defineList",
    "trackChangesOptions",
    "customizeKeyboard",
    "customizeRibbon",
    "noteOptions",
    "templates",
    "organizer",
    "customProperties",
    "dateTime",
    "symbol",
    "field",
    "dropCap",
    "pageNumbers",
    "caption",
    "lineNumbers",
    "hyphenation",
];
