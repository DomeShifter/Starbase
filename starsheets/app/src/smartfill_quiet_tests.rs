//! Card 493: the Smart Fill card comes by itself only for a real pattern (two real entries, not
//! counting a heading, and not just the cell above again), and a column nobody accepts it in goes
//! quiet. The whole page is drawn, and the cards are counted as a person fills a column downwards.

use std::sync::Arc;

use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, Value as Cell};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::{Value, json};
use starsheets_sync::{self as sync, Change};

use crate::shell::Shell;

type Sheets = Harness<'static, (SheetApp, Shell)>;

const NAMES: [&str; 10] = [
    "Ada Lovelace",
    "Alan Turing",
    "Grace Hopper",
    "Edsger Dijkstra",
    "Mary Shelley",
    "Tim Berners",
    "Linus Pauling",
    "Rosa Parks",
    "Marie Curie",
    "Carl Sagan",
];
const FIRST: [&str; 10] = ["Ada", "Alan", "Grace", "Edsger", "Mary", "Tim", "Linus", "Rosa", "Marie", "Carl"];

/// The page with `left` in column A, and B1 selected.
fn beside(left: &[&str]) -> Sheets {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1", "values": left.iter().map(|v| json!([v])).collect::<Vec<_>>()})).unwrap();
    s.execute("selection.set", json!({"range": "B1"})).unwrap();
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .allow_missing_glyphs()
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, (app, shell): &mut (SheetApp, Shell)| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                shell.ui(app, ui);
                app.ui(ui);
                crate::house::show_toast(&ctx);
            },
            (SheetApp::new(s, Services::default()), Shell::default()),
        );
    h.run_steps(4);
    h
}

fn run(h: &mut Sheets, cmd: &str, params: Value) {
    h.state_mut().0.session.execute(cmd, params).unwrap();
}

fn card(h: &Sheets) -> bool {
    h.query_by_label("Accept").is_some()
}

/// Selects `at` and says whether the card is there.
fn card_on(h: &mut Sheets, at: &str) -> bool {
    run(h, "selection.set", json!({"range": at}));
    h.run_steps(3);
    card(h)
}

/// `at` has a pattern to offer, and no card.
fn quiet_on(h: &mut Sheets, at: &str) -> bool {
    let shown = card_on(h, at);
    assert!(crate::smartfill::suggestion(&h.state().0).is_some(), "{at} has a pattern to offer");
    !shown
}

/// Types `values` down `col` from row `from`: the rows whose empty cell had the card.
fn typed(h: &mut Sheets, col: &str, from: usize, values: &[&str]) -> Vec<usize> {
    let mut cards = Vec::new();
    for (row, v) in (from..).zip(values) {
        let at = format!("{col}{row}");
        if card_on(h, &at) {
            cards.push(row);
        }
        run(h, "cell.set", json!({"cell": at, "input": v}));
    }
    h.run_steps(2);
    cards
}

fn text(h: &Sheets, at: &str) -> String {
    h.state().0.session.active().unwrap().wb.active().unwrap().input_text(CellRef::parse(at).unwrap())
}

fn press(h: &mut Sheets, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
        h.step();
    }
    h.run_steps(2);
}

fn smart_fill_key(h: &mut Sheets) {
    press(h, Key::Y, Modifiers::COMMAND | Modifiers::ALT);
}

fn click(h: &mut Sheets, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// Two first names typed under each other beside the names: the card is on B3.
fn two_names() -> Sheets {
    let mut h = beside(&NAMES);
    assert!(typed(&mut h, "B", 1, &FIRST[..2]).is_empty());
    assert!(card_on(&mut h, "B3"), "two entries that fit bring the card");
    h
}

/// Another person's paste or import, as the live server sends it.
fn someone_else(h: &mut Sheets, cmds: &[(&str, Value)]) {
    let s = &mut h.state_mut().0.session;
    let before = s.active().unwrap().wb.clone();
    let mut theirs = Session::new();
    theirs.new_workbook();
    theirs.active_mut().unwrap().wb = before.clone();
    for (cmd, p) in cmds {
        theirs.execute(cmd, p.clone()).unwrap();
    }
    let patch = sync::make_patch(&before, &theirs.active().unwrap().wb);
    sync::apply(s, &Change::State { patch }).unwrap();
    h.run_steps(2);
}

// ---- rule 1: two real entries, not counting a heading ----

#[test]
fn one_entry_under_a_heading_is_no_pattern() {
    let mut h = beside(&["Game", "Star Alpha", "Moon Miner", "Paper Harbour", "Tiny Orchard"]);
    assert_eq!(typed(&mut h, "B", 1, &["Goal", "requires mining", "dig for ore", "build a port", "grow fruit"]), [0; 0]);
    assert_eq!(typed(&mut h, "C", 1, &["Note", "play again", "too short", "with friends", "lovely music"]), [0; 0]);
}

/// The block of data starts further down the sheet: its own first row is the heading.
#[test]
fn one_entry_under_a_heading_further_down_is_no_pattern() {
    let mut h = beside(&["Shelf", "", "Player", "Ada Lovelace", "Alan Turing", "Grace Hopper"]);
    assert_eq!(typed(&mut h, "B", 3, &["First name", "Ada", "Alan"]), [0; 0]);
    assert!(card_on(&mut h, "B6"), "two real entries under it");
}

#[test]
fn two_entries_under_a_heading_bring_the_card() {
    let mut left = vec!["Player"];
    left.extend(NAMES);
    let mut h = beside(&left);
    assert_eq!(typed(&mut h, "B", 1, &["First name", "Ada", "Alan"]), [0; 0]);
    assert!(card_on(&mut h, "B4"));
    click(&mut h, "Accept");
    assert_eq!((text(&h, "B4").as_str(), text(&h, "B11").as_str()), ("Grace", "Carl"));
}

/// Without a heading the first row is an entry like the others, also when the pattern counts words from the end.
#[test]
fn two_entries_without_a_heading_bring_the_card() {
    let left = ["Ada Lovelace", "Alan Mathison Turing", "Grace Brewster Hopper", "Edsger Dijkstra"];
    let mut h = beside(&left);
    assert_eq!(typed(&mut h, "B", 1, &["Lovelace", "Turing"]), [0; 0]);
    assert!(card_on(&mut h, "B3"));
}

/// With three entries the pattern stands, also where the last two alone could be read another way.
#[test]
fn three_entries_need_no_second_look() {
    let mut h = beside(&["Ada Lovelace", "Bo Bo", "Cy Lee", "Grace Hopper"]);
    typed(&mut h, "B", 1, &["Lovelace", "Bo", "Lee"]);
    assert!(card_on(&mut h, "B4"));
}

/// The second real entry stands below the cell.
#[test]
fn an_entry_further_down_counts() {
    let mut h = beside(&["Player", "Ada Lovelace", "Alan Turing", "Grace Hopper", "Edsger Dijkstra"]);
    typed(&mut h, "B", 1, &["First name", "Ada"]);
    assert!(!card_on(&mut h, "B3"), "one real entry");
    run(&mut h, "cell.set", json!({"cell": "B5", "input": "Edsger"}));
    assert!(card_on(&mut h, "B3"), "two real entries");
}

/// Numbers and dates are compared as they show, not read again.
#[test]
fn an_entry_that_shows_as_a_date_counts() {
    let mut h = beside(&["ref 2024-01-15", "ref 2023-12-03", "ref 2022-07-09"]);
    assert_eq!(typed(&mut h, "B", 1, &["2024-01-15", "2023-12-03"]), [0; 0]);
    assert!(card_on(&mut h, "B3"));
}

// ---- rule 2: not the cell above again ----

#[test]
fn the_same_word_every_row_brings_no_card() {
    let mut h = beside(&NAMES);
    assert_eq!(typed(&mut h, "B", 1, &["Yes"; 10]), [0; 0]);
    let mut h = beside(&NAMES);
    assert_eq!(typed(&mut h, "B", 1, &["No", "Yes", "Yes", "Yes", "Yes"]), [0; 0], "under a heading");
    let mut h = beside(&NAMES);
    let sevens = typed(&mut h, "B", 1, &["7"; 5]);
    assert_eq!(sevens, [0; 0], "numbers, compared as they show");
    assert_eq!(h.state().0.session.active().unwrap().wb.active().unwrap().value(CellRef::new(0, 1)), Cell::number(7.0));
}

/// One other value among them is worth a card.
#[test]
fn a_repeat_with_something_new_brings_the_card() {
    let mut h = beside(&["Ada Lovelace", "Ada Byron", "Ada King", "Grace Hopper"]);
    typed(&mut h, "B", 1, &["Ada", "Ada"]);
    assert!(card_on(&mut h, "B3"));
    assert!(h.query_by_label("Grace").is_some());
}

// ---- rule 3: quiet after two cells, or one no ----

#[test]
fn first_names_typed_by_hand_bring_two_cards() {
    let mut h = beside(&NAMES);
    assert_eq!(typed(&mut h, "B", 1, &FIRST), [3, 4]);
}

/// A misspelt name stops the pattern; put right, it is the same column that had its two cards.
#[test]
fn a_typing_mistake_put_right_brings_no_third_card() {
    let mut h = beside(&NAMES);
    assert_eq!(typed(&mut h, "B", 1, &["Ada", "Alan", "Grace", "Edsgr"]), [3, 4]);
    run(&mut h, "cell.set", json!({"cell": "B4", "input": "Edsger"}));
    assert_eq!(typed(&mut h, "B", 5, &FIRST[4..]), [0; 0]);
}

#[test]
fn the_same_cell_twice_is_one() {
    let mut h = two_names();
    for _ in 0..3 {
        assert!(!card_on(&mut h, "D9"));
        assert!(card_on(&mut h, "B3"));
    }
    typed(&mut h, "B", 3, &["Grace"]);
    assert!(card_on(&mut h, "B4"));
    h.run_steps(10);
    assert!(card(&h), "it stays while the person is on the second cell");
    assert!(!card_on(&mut h, "D9"));
    assert!(quiet_on(&mut h, "B4"), "and is quiet once they have left it");
}

#[test]
fn another_column_has_its_own_count() {
    let mut h = beside(&NAMES);
    assert_eq!(typed(&mut h, "B", 1, &FIRST), [3, 4]);
    let upper = FIRST.map(str::to_uppercase);
    assert_eq!(typed(&mut h, "C", 1, &upper.each_ref().map(String::as_str)), [3, 4]);
}

#[test]
fn one_no_is_enough() {
    for by_mouse in [true, false] {
        let mut h = two_names();
        if by_mouse {
            click(&mut h, "×");
        } else {
            press(&mut h, Key::Escape, Modifiers::NONE);
        }
        assert!(!card(&h));
        assert_eq!(typed(&mut h, "B", 3, &FIRST[2..]), [0; 0]);
    }
}

/// Accept (the button, or the key on a card that is showing) starts the column anew.
#[test]
fn accept_clears_it() {
    for by_mouse in [true, false] {
        let mut h = beside(&NAMES[..6]);
        assert_eq!(typed(&mut h, "B", 1, &FIRST[..4]), [3, 4]);
        assert!(quiet_on(&mut h, "B5"), "quiet");
        smart_fill_key(&mut h);
        assert!(card(&h), "asked for");
        if by_mouse {
            click(&mut h, "Accept");
        } else {
            smart_fill_key(&mut h);
        }
        assert_eq!((text(&h, "B5").as_str(), text(&h, "B6").as_str()), ("Mary", "Tim"));
        run(&mut h, "range.setValues", json!({"range": "A7", "values": [["Linus Pauling"], ["Rosa Parks"]]}));
        assert!(card_on(&mut h, "B7"), "by itself again");
    }
}

/// The count belongs to the sheet by its name: another sheet in front of it moves nothing, and
/// what someone else changes wipes nothing.
#[test]
fn quiet_stays_with_its_sheet_whatever_others_change() {
    let mut h = beside(&NAMES);
    assert_eq!(typed(&mut h, "B", 1, &FIRST[..4]), [3, 4]);
    assert!(quiet_on(&mut h, "B5"));
    someone_else(&mut h, &[("range.setValues", json!({"range": "A5", "values": [["Katherine Johnson"]]}))]);
    assert!(quiet_on(&mut h, "B5"), "their paste");
    let before = h.state().0.session.active().unwrap().wb.clone();
    sync::restore_workbook(&mut h.state_mut().0.session, &before);
    assert!(quiet_on(&mut h, "B5"), "the server's workbook put in place of this one");

    // A sheet with the same contents, put in front of it.
    let book = Arc::make_mut(&mut h.state_mut().0.session.active_mut().unwrap().wb);
    let mut copy = (*book.sheets[0]).clone();
    (copy.name, copy.uid) = ("Two".into(), gridcraft_engine::model::SheetUid::fresh());
    book.sheets.insert(0, Arc::new(copy));
    for (sheet, shown) in [(1, false), (0, true), (1, false)] {
        h.state_mut().0.session.active_mut().unwrap().wb.set_active_sheet(sheet);
        assert_eq!(card_on(&mut h, "B5"), shown, "sheet {sheet}, straight from the same cell of the other one");
    }
}

/// Another file open beside it has its own count, and coming back finds this one's.
#[test]
fn quiet_stays_with_its_file() {
    let mut h = two_names();
    click(&mut h, "×");
    let s = &mut h.state_mut().0.session;
    let copy = s.active().unwrap().wb.clone();
    s.new_workbook();
    s.active_mut().unwrap().wb = copy;
    assert!(card_on(&mut h, "B3"), "another file");
    h.state_mut().0.session.set_active(0);
    assert!(quiet_on(&mut h, "B3"), "back in the first");
}

// ---- rule 4: Ctrl+Alt+Y shows everything ----

#[test]
fn the_key_shows_what_does_not_come_by_itself() {
    // One example under a heading.
    let mut h = beside(&["Player", "Ada Lovelace", "Alan Turing"]);
    typed(&mut h, "B", 1, &["First name", "Ada"]);
    assert!(!card_on(&mut h, "B3"));
    smart_fill_key(&mut h);
    assert!(card(&h), "one example");
    // The cell above again.
    let mut h = beside(&NAMES);
    typed(&mut h, "B", 1, &["Yes"; 3]);
    assert!(!card_on(&mut h, "B4"));
    smart_fill_key(&mut h);
    assert!(card(&h), "a repeat");
    smart_fill_key(&mut h);
    assert_eq!(text(&h, "B10"), "Yes");
    // A quiet column; a card that was asked for counts for nothing.
    let mut h = beside(&NAMES);
    typed(&mut h, "B", 1, &FIRST[..4]);
    for (row, name) in (5..8).zip(&FIRST[4..]) {
        let at = format!("B{row}");
        assert!(quiet_on(&mut h, &at));
        smart_fill_key(&mut h);
        assert!(card(&h), "asked for on {at}");
        run(&mut h, "cell.set", json!({"cell": at, "input": name}));
    }
    let mut h = beside(&NAMES);
    typed(&mut h, "B", 1, &FIRST[..1]);
    for at in ["B2", "B3", "B4"] {
        assert!(!card_on(&mut h, at));
        smart_fill_key(&mut h);
        assert!(card(&h));
    }
    assert_eq!(typed(&mut h, "B", 2, &FIRST[1..]), [3, 4], "the cards that were asked for did not count");
}
