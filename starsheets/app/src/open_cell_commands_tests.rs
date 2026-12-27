//! Card 674: what is typed in a cell without Enter stays in that cell, whatever command comes next: a menu, the
//! toolbar, a right-click, a header, "+", or a key that shares its frame with a letter.

use super::*;
use starsheets_sync::{self as sync, queue::Queue};

const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// B1:B5 hold d, c, b, a and nothing; `text` is typed in `at` without Enter.
fn typing(at: &str, text: &str) -> Sheets {
    let mut h = page();
    h.state_mut().app.ui.sheets_keys = true; // as web.rs
    for (i, v) in ["d", "c", "b", "a"].into_iter().enumerate() {
        put(&mut h, &format!("B{}", i + 1), v);
    }
    select(&mut h, at);
    type_text(&mut h, text);
    h.run_steps(2);
    assert_eq!(open(&h).as_deref(), (!text.is_empty()).then_some(text), "control: the cell is open");
    h
}

fn open(h: &Sheets) -> Option<String> {
    h.state().app.editor.as_ref().map(|e| e.text.clone())
}

/// Every cell of the sheet in view that holds something: "B1=d B2=c".
fn book(h: &Sheets) -> String {
    let d = h.state().app.session.active().unwrap();
    let mut all = vec![];
    for r in 0..14 {
        for c in 0..6 {
            let at = CellRef::new(r, c);
            let text = d.wb.active().unwrap().input_text(at);
            if !text.is_empty() {
                all.push(format!("{}={text}", at.a1()));
            }
        }
    }
    all.join(" ")
}

/// What a menu row does.
fn choose(h: &mut Sheets, id: &str, params: serde_json::Value) {
    let ctx = h.ctx.clone();
    crate::shell::run_entry_with(&mut h.state_mut().app, &ctx, id, params);
    h.run_steps(3);
}

fn place(h: &Sheets, at: &str) -> egui::Pos2 {
    crate::linkcard::cell_rect(&h.state().app, CellRef::parse(at).unwrap()).unwrap().center()
}

/// The header of the row of `at`.
fn row_header(h: &Sheets, at: &str) -> egui::Pos2 {
    egui::pos2(h.state().app.grid.cells_rect.unwrap().left() - 12.0, place(h, at).y)
}

fn column_header(h: &Sheets, at: &str) -> egui::Pos2 {
    egui::pos2(place(h, at).x, h.state().app.grid.cells_rect.unwrap().top() - 8.0)
}

fn right_click(h: &mut Sheets, at: egui::Pos2) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        h.step();
    }
    h.run_steps(3);
}

fn click_label(h: &mut Sheets, label: &str) {
    let at = h.query_all_by_label_contains(label).map(|n| n.rect().center()).last().unwrap_or_else(|| panic!("{label} is on the screen"));
    click(h, at);
    h.run_steps(3);
}

fn click_spot(h: &mut Sheets, name: &str) {
    let at = spot(h, name).unwrap_or_else(|| panic!("{name} is on the screen")).center();
    click(h, at);
    h.run_steps(3);
}

/// This tab and another person's, both with the file open (as `Room` in open_cell_moves_tests.rs).
struct Two {
    mine: Queue,
    other: (gridcraft_engine::Session, Queue),
}

fn joined(h: &mut Sheets) -> Two {
    let app = &mut h.state_mut().app;
    let file = sync::workbook_json(&app.session.active().unwrap().wb);
    let join = |s: &mut gridcraft_engine::Session| {
        let mut q = Queue::default();
        q.welcome(s, 1, std::sync::Arc::new(sync::workbook_from_json(&file, None).unwrap()), &Default::default());
        s.sync_log = Some(vec![]);
        q
    };
    let mut other = gridcraft_engine::Session::new();
    other.execute("file.new", json!({})).unwrap();
    let q = join(&mut other);
    let mine = join(&mut app.session);
    h.run_steps(2);
    Two { mine, other: (other, q) }
}

/// The other person's command arrives here, as live.rs takes it in.
fn by_somebody_else(h: &mut Sheets, two: &mut Two, id: &str, params: serde_json::Value) {
    let (other, q) = &mut two.other;
    other.execute(id, params).unwrap();
    let step = other.sync_log.replace(vec![]).unwrap().remove(0);
    let sent = q.step(other, (step, 1), true).send.remove(0);
    let sync::ToServer::Change { change, .. } = sent else { panic!("{sent:?}") };
    let app = &mut h.state_mut().app;
    let shown = app.session.active().unwrap().wb.clone();
    let heard = two.mine.applied(&mut app.session, 2, false, 0, &change);
    crate::opencell::arrived(app, Some(&shown), Some(&change), &heard);
    app.after_engine();
    h.run_steps(2);
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

// ---- 1: commands that move, remove or sort cells ----

#[test]
fn a_menu_command_moves_the_typed_text_with_its_row() {
    for (id, params, after) in [
        ("home.insertRows", json!({}), "B1=d B2=c B3=b B4=a B6=typed"),
        ("panel:moveRowUp", json!({}), "B1=d B2=c B3=b B4=typed B5=a"),
        ("panel:moveRowDown", json!({}), "B1=d B2=c B3=b B4=a B6=typed"),
        ("panel:sortSheet", json!({"desc": false}), "B1=a B2=b B3=c B4=d B5=typed"),
        ("panel:insertBelow", json!({}), "B1=d B2=c B3=b B4=a B5=typed"),
    ] {
        let mut h = typing("B5", "typed");
        choose(&mut h, id, params);
        assert_eq!((book(&h).as_str(), open(&h)), (after, None), "{id}");
    }
}

/// The row that is being typed in is deleted: the words go with it, and come back with Undo.
#[test]
fn deleting_the_row_being_typed_in_can_be_undone() {
    let mut h = typing("B3", "typed");
    choose(&mut h, "home.deleteRows", json!({}));
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B2=c B3=a", None));
    choose(&mut h, "edit.undo", json!({}));
    assert_eq!(book(&h), "B1=d B2=c B3=typed B4=a");
}

#[test]
fn a_header_menu_while_typing_keeps_the_text_in_its_row() {
    for (row, after) in [("Delete row", "B1=c B2=b B3=a B4=typed"), ("row above", "B2=d B3=c B4=b B5=a B6=typed")] {
        let mut h = typing("B5", "typed");
        let at = row_header(&h, "B1");
        right_click(&mut h, at);
        click_label(&mut h, row);
        assert_eq!((book(&h).as_str(), open(&h)), (after, None), "{row}");
    }
    let mut h = typing("B5", "typed");
    let at = column_header(&h, "A1");
    right_click(&mut h, at);
    click_label(&mut h, "Delete column");
    assert_eq!((book(&h).as_str(), open(&h)), ("A1=d A2=c A3=b A4=a A5=typed", None));
}

#[test]
fn a_cell_menu_while_typing_keeps_the_text_in_its_row() {
    let mut h = typing("B5", "typed");
    let at = place(&h, "B2");
    right_click(&mut h, at);
    click_label(&mut h, "row above");
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B3=c B4=b B5=a B6=typed", None));
}

/// One frame as the web page and the desktop program give it: the app sees the raw input first.
fn hosts_frame(h: &mut Sheets) {
    let (ctx, mut raw) = (h.ctx.clone(), std::mem::take(h.input_mut()));
    h.state_mut().app.raw_input_hook(&ctx, &mut raw);
    *h.input_mut() = raw;
    h.step();
}

/// `text` and a click there reach a busy page together: in one frame, or the release a frame later.
fn type_and_click(h: &mut Sheets, text: &str, at: egui::Pos2, button: egui::PointerButton, quick: bool) {
    h.input_mut().events.push(Event::PointerMoved(at));
    h.input_mut().events.extend(text.chars().map(|c| Event::Text(c.to_string())));
    h.input_mut().events.push(Event::PointerButton { pos: at, button, pressed: true, modifiers: Modifiers::NONE });
    if !quick {
        hosts_frame(h);
    }
    h.input_mut().events.push(Event::PointerButton { pos: at, button, pressed: false, modifiers: Modifiers::NONE });
    for _ in 0..5 {
        hosts_frame(h);
    }
}

/// Letters that reach the page together with a click belong to the cell that was open, also when the whole click
/// comes in that one frame.
#[test]
fn letters_in_the_frame_of_a_click_stay_in_their_cell() {
    use egui::PointerButton::{Primary, Secondary};
    let mut wrong = vec![];
    for (what, button) in [
        ("cell", Secondary),
        ("cell", Primary),
        ("row", Secondary),
        ("row", Primary),
        ("column", Secondary),
        ("column", Primary),
        ("toolbar:filter_alt", Primary),
    ] {
        for quick in [false, true] {
            let mut h = typing("B5", "ty");
            put(&mut h, "C2", "old");
            h.run_steps(2);
            let at = match what {
                "cell" => place(&h, "C2"),
                "row" => row_header(&h, "B2"),
                "column" => column_header(&h, "C2"),
                spot_name => spot(&h, spot_name).unwrap().center(),
            };
            type_and_click(&mut h, "pe", at, button, quick);
            let got = (book(&h), open(&h));
            if got != ("B1=d B2=c C2=old B3=b B4=a B5=type".into(), None) {
                wrong.push(format!("{what} {button:?}, quick {quick}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join(" | "));
}

/// The worst of it: the letters began an edit in the cell clicked on, and the menu's command entered them over its value.
#[test]
fn a_quick_right_click_and_its_menu_replace_nothing() {
    let mut h = typing("B5", "ty");
    put(&mut h, "C2", "old");
    h.run_steps(2);
    let at = place(&h, "C2");
    type_and_click(&mut h, "pe", at, egui::PointerButton::Secondary, true);
    click_label(&mut h, "row above");
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B3=c C3=old B4=b B5=a B6=type", None));
}

#[test]
fn a_quick_click_on_plus_takes_no_letters_along() {
    let mut h = typing("B5", "ty");
    let at = spot(&h, "tabs:add").unwrap().center();
    type_and_click(&mut h, "pe", at, egui::PointerButton::Primary, true);
    assert_eq!((book(&h).as_str(), open(&h)), ("", None), "the new sheet is empty");
    h.state_mut().app.run("sheet.activate", json!({"sheet": 0})).unwrap();
    h.run_steps(2);
    assert_eq!(book(&h), "B1=d B2=c B3=b B4=a B5=type");
}

/// A word typed and clicked away from in one frame, with no cell open before it; and Enter in between.
#[test]
fn a_whole_word_and_a_click_in_one_frame() {
    let mut h = typing("B5", "");
    let at = place(&h, "C2");
    type_and_click(&mut h, "word", at, egui::PointerButton::Primary, true);
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B2=c B3=b B4=a B5=word", None));
    let mut h = typing("B5", "ty");
    h.input_mut().events.push(Event::Text("pe".into()));
    h.input_mut().events.push(key(Key::Enter, Modifiers::NONE));
    type_and_click(&mut h, "next", at, egui::PointerButton::Primary, true);
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B2=c B3=b B4=a B5=type B6=next", None));
}

/// Choosing a cell for a formula in the frame of its last letters.
#[test]
fn a_quick_click_still_points_at_a_cell() {
    let mut h = typing("C5", "=B1");
    let at = place(&h, "B2");
    type_and_click(&mut h, "&", at, egui::PointerButton::Primary, true);
    assert_eq!(open(&h).as_deref(), Some("=B1&B2"));
}

/// In a cell of plain text a "=" begins no formula: any command enters it.
#[test]
fn plain_text_that_looks_like_a_formula_is_entered() {
    let mut h = typing("B5", "");
    h.state_mut().app.run("home.numberFormat", json!({"code": "@"})).unwrap();
    type_text(&mut h, "=====");
    choose(&mut h, "home.insertRows", json!({}));
    assert_eq!(h.state().app.message, None);
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B2=c B3=b B4=a B6======", None));
}

#[test]
fn a_header_click_enters_the_open_cell() {
    let mut h = typing("B5", "typed");
    let at = row_header(&h, "B2");
    click(&mut h, at);
    h.run_steps(2);
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B2=c B3=b B4=a B5=typed", None));
}

/// Half a formula can't be entered: a message says so, it stays open, and nothing else happens.
#[test]
fn half_a_formula_stays_open_and_the_command_waits() {
    for id in ["home.insertRows", "home.deleteRows", "panel:sortSheet", "panel:moveRowUp", "home.insertSheet", "edit.copy", "home.hideRows"] {
        let mut h = typing("B5", "=A1*");
        choose(&mut h, id, json!({}));
        let sheets = h.state().app.session.active().unwrap().wb.sheets.len();
        assert_eq!((book(&h).as_str(), open(&h).as_deref(), sheets), ("B1=d B2=c B3=b B4=a", Some("=A1*"), 1), "{id}");
        assert!(h.query_all_by_label("Close").count() > 0, "{id}: a box says why");
    }
}

/// Closed brackets wait for no reference: a header or its menu can't point into this formula, so the press does nothing.
#[test]
fn half_a_formula_keeps_its_cell_at_a_header_menu() {
    let mut h = typing("B5", "=ABS(1,2)");
    let at = row_header(&h, "B1");
    right_click(&mut h, at);
    assert_eq!((book(&h).as_str(), open(&h).as_deref()), ("B1=d B2=c B3=b B4=a", Some("=ABS(1,2)")));
}

/// Bold and zoom belong to the cell, not to its text: typing goes on.
#[test]
fn formatting_leaves_the_cell_open() {
    for id in ["home.bold", "view.gridlines", "home.numberFormat"] {
        let mut h = typing("B5", "ab");
        choose(&mut h, id, if id == "home.numberFormat" { json!({"format": "0.00"}) } else { json!({}) });
        assert_eq!(open(&h).as_deref(), Some("ab"), "{id}");
        type_text(&mut h, "c");
        press(&mut h, Key::Enter);
        assert_eq!(cell(&h, "B5"), "abc", "{id}");
    }
}

// ---- 2: SUM ----

#[test]
fn a_function_goes_into_the_open_formula() {
    for (typed, after) in [("=A1+", "=A1+SUM("), ("=", "=SUM(")] {
        let mut h = typing("C5", typed);
        click_spot(&mut h, "toolbar:Functions");
        click_label(&mut h, "SUM");
        assert_eq!(open(&h).as_deref(), Some(after));
        type_text(&mut h, "B1");
        press(&mut h, Key::Enter);
        assert_eq!(cell(&h, "C5"), format!("{after}B1)"));
    }
}

/// SUM with words or a number open: they are entered, the function goes nowhere, and a box says what to do.
#[test]
fn a_function_never_replaces_what_was_typed() {
    for id in ["formulas.autoSum", "formulas.insertFunction"] {
        let mut h = page();
        put(&mut h, "C2", "below");
        select(&mut h, "C1");
        type_text(&mut h, "42");
        choose(&mut h, id, json!({}));
        assert_eq!((book(&h).as_str(), open(&h)), ("C1=42 C2=below", None), "{id}");
        assert!(h.query_by_label_contains("Choose an empty cell").is_some(), "{id}: it says so");
        assert!(h.state().app.dialog.is_none(), "{id}");
    }
}

// ---- 4: "Heads up!" ----

fn warned() -> Sheets {
    let mut h = typing("B5", "");
    let name = json!({"name": "_sc_protect1", "refersTo": "=Sheet1!$C$1:$C$9", "comment": "{\"d\":\"Totals\",\"warn\":true}", "force": true});
    h.state_mut().app.session.execute("formulas.defineName", name).unwrap();
    select(&mut h, "C5");
    h
}

#[test]
fn heads_up_keeps_every_letter() {
    let mut h = warned();
    type_text(&mut h, "125");
    h.run_steps(3);
    assert!(h.query_by_label("Heads up!").is_some(), "control: it asks");
    click_label(&mut h, "Edit anyway");
    assert_eq!(open(&h).as_deref(), Some("125"));
    type_text(&mut h, "6");
    press(&mut h, Key::Enter);
    assert_eq!(cell(&h, "C5"), "1256");
}

/// A letter in the frame of the answer, and in the one after it, come after the ones before.
#[test]
fn heads_up_keeps_the_letters_around_the_answer() {
    let mut h = warned();
    type_text(&mut h, "12");
    h.run_steps(3);
    let at = h.query_all_by_label_contains("Edit anyway").map(|n| n.rect().center()).last().unwrap();
    let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([Event::PointerMoved(at), Event::Text("3".into()), button(true)]);
    h.step();
    h.input_mut().events.extend([Event::Text("4".into()), button(false)]);
    h.step();
    h.input_mut().events.push(Event::Text("5".into()));
    h.run_steps(3);
    assert_eq!(open(&h).as_deref(), Some("12345"));
}

/// Somebody else moves the row, or deletes it, while it asks: the letters land in no other row, and a box keeps them,
/// as with every open cell (card 528).
#[test]
fn heads_up_writes_in_no_other_row() {
    for (id, params) in [("home.insertRows", json!({"row": 1, "count": 1})), ("home.deleteRows", json!({"row": 5, "count": 1}))] {
        let mut h = warned();
        put(&mut h, "D5", "mark");
        let mut two = joined(&mut h);
        select(&mut h, "C5");
        type_text(&mut h, "125");
        h.run_steps(3);
        assert!(h.query_by_label("Heads up!").is_some(), "control: it asks");
        by_somebody_else(&mut h, &mut two, id, params);
        click_label(&mut h, "Edit anyway");
        press(&mut h, Key::Enter);
        h.run_steps(3);
        assert!(!book(&h).contains("125"), "{id}: {}", book(&h));
        assert!(h.query_by_label_contains("125").is_some(), "{id}: a box shows what was typed");
    }
}

#[test]
fn heads_up_cancel_leaves_the_cell_as_it_was() {
    let mut h = warned();
    put(&mut h, "C5", "old");
    type_text(&mut h, "125");
    h.run_steps(3);
    click_label(&mut h, "Cancel");
    assert_eq!((cell(&h, "C5").as_str(), open(&h)), ("old", None));
    type_text(&mut h, "x");
    h.run_steps(3);
    click_label(&mut h, "Edit anyway");
    assert_eq!(open(&h).as_deref(), Some("x"), "nothing of the cancelled one");
}

// ---- 5: Undo ----

/// Undo and Redo with an open cell are Ctrl+Z and Ctrl+Y in its box. The sheet's own steps wait until it is closed.
#[test]
fn undo_and_redo_stay_in_the_open_cell() {
    for button in [true, false] {
        let mut h = typing("B5", "");
        for c in ["a", "b", "c"] {
            type_text(&mut h, c);
        }
        let mut go = |h: &mut Sheets, what: &str| match button {
            true => click_spot(h, &format!("toolbar:{what}")),
            false => choose(h, &format!("edit.{what}"), json!({})),
        };
        go(&mut h, "undo");
        let less = open(&h).expect("the cell stays open");
        assert!(less.len() < 3 && "abc".starts_with(&less), "{less}");
        go(&mut h, "redo");
        assert_eq!(open(&h).as_deref(), Some("abc"));
        for _ in 0..6 {
            go(&mut h, "undo");
        }
        assert_eq!(book(&h), "B1=d B2=c B3=b B4=a", "the entries before it stay");
        press(&mut h, Key::Escape);
        h.run_steps(2);
        go(&mut h, "undo");
        assert_eq!(book(&h), "B1=d B2=c B3=b", "with the cell closed it is the sheet's again");
    }
}

/// Opened with F2 and nothing typed: there is nothing to take back, and an older entry isn't taken instead.
#[test]
fn undo_with_nothing_typed_takes_nothing_back() {
    let mut h = typing("B4", "");
    press(&mut h, Key::F2);
    h.run_steps(2);
    assert_eq!(open(&h).as_deref(), Some("a"), "control: it is open");
    choose(&mut h, "edit.undo", json!({}));
    assert_eq!((book(&h).as_str(), open(&h).as_deref()), ("B1=d B2=c B3=b B4=a", Some("a")));
}

// ---- 6: "+" ----

#[test]
fn a_new_sheet_enters_the_open_cell_first() {
    for how in ["+", "menu"] {
        let mut h = typing("B5", "typed");
        match how {
            "+" => click_spot(&mut h, "tabs:add"),
            _ => choose(&mut h, "home.insertSheet", json!({})),
        }
        assert_eq!((book(&h).as_str(), open(&h)), ("", None), "{how}: the new sheet is empty");
        type_text(&mut h, "new");
        press(&mut h, Key::Enter);
        assert_eq!(book(&h), "A1=new", "{how}: typing goes to the new sheet");
        h.state_mut().app.run("sheet.activate", json!({"sheet": 0})).unwrap();
        h.run_steps(2);
        assert_eq!(book(&h), "B1=d B2=c B3=b B4=a B5=typed", "{how}");
    }
}

// ---- keys and letters of one frame, in the order they were pressed ----

#[test]
fn a_letter_after_a_move_in_the_same_frame_starts_the_word() {
    for (moves, together, after) in [
        (key(Key::Home, CTRL), true, "A1=x7y"),
        (key(Key::Home, CTRL), false, "A1=x7y"),
        (key(Key::ArrowDown, Modifiers::NONE), true, "D10=x7y"),
        (key(Key::ArrowDown, Modifiers::NONE), false, "D10=x7y"),
    ] {
        let mut h = page();
        h.state_mut().app.ui.sheets_keys = true;
        select(&mut h, "D9");
        h.input_mut().events.push(moves);
        if !together {
            h.run_steps(2);
        }
        h.input_mut().events.push(Event::Text("x".into()));
        h.run_steps(1);
        type_text(&mut h, "7y");
        press(&mut h, Key::Enter);
        assert_eq!(book(&h), after, "in one frame: {together}");
    }
}

// ---- the rule itself ----

/// Our own entries that enter the cell being typed in.
const ENTERS: &[&str] = &[
    "panel:alternatingColours",
    "panel:chart",
    "panel:comment",
    "panel:copy",
    "panel:customcurrency",
    "panel:customdate",
    "panel:customnumber",
    "panel:dropdown",
    "panel:filterViewNew",
    "panel:filterViewSave",
    "panel:imageInCell",
    "panel:imageOverCells",
    "panel:insertBelow",
    "panel:insertRight",
    "panel:moveColumnLeft",
    "panel:moveColumnRight",
    "panel:moveRowDown",
    "panel:moveRowUp",
    "panel:note",
    "panel:protect",
    "panel:randomise",
    "panel:smartFill",
    "panel:sortSheet",
    "panel:sparkline",
    "panel:trimWhitespace",
    "panel:unhideSheets",
    "ui:dataValidation",
    "ui:manageRules",
    "ui:nameManager",
];

/// Every entry of the menus and the toolbar says what it does with a cell being typed in. The engine enters it for a
/// command it doesn't know; our own entries stand in one of two lists, so a new one is thought about.
#[test]
fn every_entry_says_what_it_does_with_the_open_cell() {
    for id in crate::shell::entry_ids() {
        if id.starts_with("panel:") || id.starts_with("ui:") {
            let lists = [ENTERS, crate::shell::KEEPS_OPEN_CELL].iter().filter(|l| l.contains(&id)).count();
            assert_eq!(lists, 1, "{id}: say whether it enters the cell being typed in or keeps it open");
        }
    }
}

#[test]
fn our_entries_that_keep_the_cell_open_move_no_cells() {
    for id in crate::shell::KEEPS_OPEN_CELL {
        let mut h = typing("B5", "ab");
        choose(&mut h, id, json!({}));
        assert_eq!((book(&h).as_str(), open(&h).as_deref()), ("B1=d B2=c B3=b B4=a", Some("ab")), "{id}");
    }
}

/// A chart, a note or a rule is made for what the cells hold: what is being typed is one of them. Half a formula: the
/// panel stays away.
#[test]
fn our_entries_that_need_the_cells_enter_the_text_first() {
    for id in ENTERS {
        let mut h = typing("B5", "typed");
        choose(&mut h, id, json!({}));
        assert!(open(&h).is_none() && book(&h).contains("=typed"), "{id}: {:?}, {}", open(&h), book(&h));
        let mut h = typing("B5", "=ABS(1,2)");
        choose(&mut h, id, json!({}));
        assert_eq!((book(&h).as_str(), open(&h).as_deref()), ("B1=d B2=c B3=b B4=a", Some("=ABS(1,2)")), "{id}");
    }
}
