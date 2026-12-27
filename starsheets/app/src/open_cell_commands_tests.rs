//! Card 674: what is typed in a cell without Enter stays in that cell, whatever command comes next: a menu, the
//! toolbar, a right-click, a header, "+", or a key that shares its frame with a letter.

use super::*;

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
    for (row, after) in [("Delete row", "B1=c B2=b B3=a B4=typed"), ("Insert 1 row above", "B2=d B3=c B4=b B5=a B6=typed")] {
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
    click_label(&mut h, "Insert 1 row above");
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B3=c B4=b B5=a B6=typed", None));
}

/// Letters that reach the page in the frame of the press belong to the cell that was open.
#[test]
fn letters_in_the_frame_of_a_press_stay_in_their_cell() {
    for (what, button) in [("cell", egui::PointerButton::Secondary), ("row", egui::PointerButton::Secondary), ("row", egui::PointerButton::Primary), ("cell", egui::PointerButton::Primary)] {
        let mut h = typing("B5", "ty");
        let at = if what == "cell" { place(&h, "C2") } else { row_header(&h, "B2") };
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::Text("p".into()));
        h.input_mut().events.push(Event::Text("e".into()));
        h.input_mut().events.push(Event::PointerButton { pos: at, button, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        h.input_mut().events.push(Event::PointerButton { pos: at, button, pressed: false, modifiers: Modifiers::NONE });
        h.run_steps(3);
        assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B2=c B3=b B4=a B5=type", None), "{what} {button:?}");
    }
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

#[test]
fn half_a_formula_keeps_its_cell_at_a_header_menu() {
    let mut h = typing("B5", "=A1*2+");
    let end = h.state().app.editor.as_ref().unwrap().text.len();
    assert_eq!(end, 6);
    // A press on a cell or a header points at it while the formula waits for one; closed brackets can't.
    let mut h2 = typing("B5", "=SUM(1,2)*(");
    let at = row_header(&h2, "B1");
    right_click(&mut h2, at);
    assert_eq!(book(&h2), "B1=d B2=c B3=b B4=a");
    assert!(open(&h2).is_some_and(|t| t.starts_with("=SUM(1,2)*(")), "{:?}", open(&h2));
    drop(h);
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
    for (typed, after) in [("=A1+", "=A1+SUM()"), ("=", "=SUM()")] {
        let mut h = typing("C5", typed);
        click_spot(&mut h, "Functions");
        click_label(&mut h, "SUM");
        assert_eq!(open(&h).as_deref(), Some(after));
        type_text(&mut h, "B1");
        press(&mut h, Key::Enter);
        assert_eq!(cell(&h, "C5"), after.replace("()", "(B1)"));
    }
}

/// SUM with words or a number open: they are entered, and never replaced.
#[test]
fn a_function_never_replaces_what_was_typed() {
    let mut h = typing("C1", "42");
    choose(&mut h, "formulas.autoSum", json!({"function": "SUM"}));
    assert_eq!(cell(&h, "C1"), "42");
    assert!(open(&h).is_none_or(|t| t.starts_with("=SUM(")), "{:?}", open(&h));
    // The cell below is taken: it stays as it is too.
    let mut h = page();
    put(&mut h, "C2", "below");
    select(&mut h, "C1");
    type_text(&mut h, "42");
    choose(&mut h, "formulas.autoSum", json!({"function": "SUM"}));
    press(&mut h, Key::Escape);
    assert_eq!((cell(&h, "C1").as_str(), cell(&h, "C2").as_str()), ("42", "below"));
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

#[test]
fn undo_takes_back_the_open_typing_only() {
    let mut h = typing("B5", "abc");
    click_spot(&mut h, "toolbar:undo");
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B2=c B3=b B4=a", None), "the button");
    click_spot(&mut h, "toolbar:undo");
    assert_eq!(book(&h), "B1=d B2=c B3=b", "the next press goes back an entry");
    let mut h = typing("B5", "abc");
    choose(&mut h, "edit.undo", json!({}));
    assert_eq!((book(&h).as_str(), open(&h)), ("B1=d B2=c B3=b B4=a", None), "the menu");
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
