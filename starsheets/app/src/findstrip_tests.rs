//! Card 645: who has the keyboard while the Find bar is open, and which cell Replace changes. A browser can
//! put several keys in one frame, so what matters is said of one frame and of several.

use super::*;
use crate::house::Targets;

const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// A1:A3 "cat", "a cat", "bird"; B5 "cat"; the cell pointer in D9.
fn cats() -> Sheets {
    let mut h = page();
    for (at, v) in [("A1", "cat"), ("A2", "a cat"), ("A3", "bird"), ("B5", "cat")] {
        put(&mut h, at, v);
    }
    select(&mut h, "D9");
    h
}

/// A key pressed and let go: one that stays down would be a repeat the next time.
fn push(h: &mut Sheets, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
    }
}

fn text(h: &mut Sheets, t: &str) {
    h.input_mut().events.push(Event::Text(t.into()));
}

/// Opens with Ctrl+H and types both words.
fn replacing(h: &mut Sheets, find: &str, with: &str) {
    push(h, Key::H, CTRL);
    h.run_steps(2);
    type_text(h, find);
    press(h, Key::Tab);
    type_text(h, with);
    h.run_steps(2);
}

fn open(h: &mut Sheets, find: &str) {
    push(h, Key::F, CTRL);
    h.run_steps(2);
    type_text(h, find);
    h.run_steps(2);
}

fn hit(h: &mut Sheets, name: &str) {
    let at = spot(h, name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    click(h, at);
    h.run_steps(2);
}

/// Longer than the strip waits for more typing.
fn pause(h: &mut Sheets) {
    h.run_steps(30);
}

fn shown(h: &Sheets, name: &str) -> bool {
    let pass = h.ctx.cumulative_pass_nr();
    h.ctx.data(|d| d.get_temp::<Targets>(egui::Id::NULL)).is_some_and(|t| t.0.get(name).is_some_and(|(p, _)| *p + 1 >= pass))
}

fn active(h: &Sheets) -> String {
    h.state().app.session.active().unwrap().selection.active.a1()
}

fn value(h: &Sheets, name: &str) -> String {
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, name).accesskit_node().value().unwrap_or_default()
}

/// What stands in the open cell; nothing when none is open.
fn typing(h: &Sheets) -> String {
    h.state().app.editor.as_ref().map(|e| e.text.clone()).unwrap_or_default()
}

/// Sheet1 as `cats`, Sheet2 with `rows` from A1 down; Sheet1 is open.
fn two_sheets(rows: &[&str]) -> Sheets {
    let mut h = cats();
    h.state_mut().app.session.execute("home.insertSheet", json!({})).unwrap();
    for (i, v) in rows.iter().enumerate() {
        put(&mut h, &format!("A{}", i + 1), v);
    }
    sheet(&mut h, 0);
    select(&mut h, "D9");
    h
}

fn sheet(h: &mut Sheets, n: usize) {
    h.state_mut().app.session.execute("sheet.activate", json!({ "sheet": n })).unwrap();
    h.run_steps(2);
}

/// The open sheet and the selected cell.
fn place(h: &Sheets) -> (usize, String) {
    (h.state().app.session.active().unwrap().wb.active_sheet(), active(h))
}

/// "All sheets" or "Range" in the options, and what stands in the range's box.
fn search_in(h: &mut Sheets, what: &str, range: &str) {
    hit(h, "find:options");
    hit(h, "select:find_scope");
    hit(h, &format!("select:find_scope:{what}"));
    if !range.is_empty() {
        hit(h, "find:range");
        type_text(h, range);
        h.run_steps(2);
    }
}

#[track_caller]
fn says(h: &Sheets, t: &str) {
    assert!(h.query_by_label(t).is_some(), "the bar should say {t:?}");
}

// ---- keys ----

#[test]
fn an_enter_steps_and_the_next_letter_is_in_the_box() {
    for same_frame in [true, false] {
        let mut h = cats();
        open(&mut h, "ca");
        assert_eq!(active(&h), "A1", "typing shows the first");
        says(&h, "1 of 3");
        push(&mut h, Key::Enter, Modifiers::NONE);
        if !same_frame {
            h.step();
            assert_eq!(active(&h), "A2");
        }
        text(&mut h, "t");
        h.run_steps(4);
        assert_eq!(value(&h, "Find"), "cat");
        assert_eq!((cell(&h, "A1"), cell(&h, "A2"), cell(&h, "D9")), ("cat".into(), "a cat".into(), String::new()), "no cell changed");
        assert!(h.state().app.editor.is_none());
        push(&mut h, Key::Enter, Modifiers::SHIFT);
        h.run_steps(2);
        assert_eq!(active(&h), "A1", "the letter kept the match it had gone to");
        push(&mut h, Key::Enter, Modifiers::SHIFT);
        h.run_steps(2);
        assert_eq!(active(&h), "B5", "back from the first is the last");
    }
}

#[test]
fn several_enters_in_one_frame_are_several_steps() {
    let mut h = cats();
    open(&mut h, "cat");
    push(&mut h, Key::Enter, Modifiers::NONE);
    push(&mut h, Key::Enter, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(active(&h), "B5");
    says(&h, "3 of 3");
}

/// Escape closes the bar; what is typed after it, also in the same frame, is the page's.
#[test]
fn a_letter_after_escape_is_the_pages() {
    for same_frame in [true, false] {
        let mut h = cats();
        open(&mut h, "bird");
        push(&mut h, Key::Escape, Modifiers::NONE);
        if !same_frame {
            h.step();
        }
        text(&mut h, "x");
        h.run_steps(2);
        assert!(!shown(&h, "find:box"), "closed");
        press(&mut h, Key::Enter);
        assert_eq!(cell(&h, "A3"), "x", "the match was still selected");
    }
}

/// Letters typed in a cell before Ctrl+F stay in the cell, those after it go in the box.
#[test]
fn ctrl_f_parts_the_letters_of_one_frame() {
    let mut h = cats();
    text(&mut h, "one");
    push(&mut h, Key::F, CTRL);
    text(&mut h, "cat");
    h.run_steps(4);
    assert_eq!(value(&h, "Find"), "cat");
    assert_eq!((typing(&h), active(&h), cell(&h, "D9")), ("one".into(), "D9".into(), String::new()), "the cell waits");
    says(&h, "3 found");
    type_text(&mut h, "s");
    assert_eq!(value(&h, "Find"), "cats", "the box has the keyboard");
}

#[test]
fn tab_goes_between_the_boxes() {
    let mut h = cats();
    push(&mut h, Key::H, CTRL);
    text(&mut h, "cat");
    push(&mut h, Key::Tab, Modifiers::NONE);
    text(&mut h, "dog");
    push(&mut h, Key::Tab, Modifiers::SHIFT);
    text(&mut h, "s");
    h.run_steps(3);
    assert_eq!((value(&h, "Find"), value(&h, "Replace with")), ("cats".into(), "dog".into()));
    push(&mut h, Key::Tab, Modifiers::NONE);
    h.step();
    text(&mut h, "!");
    h.run_steps(2);
    assert_eq!(value(&h, "Replace with"), "dog!");
    assert_eq!(active(&h), "D9", "no cats");
}

/// Enter in the "Replace with" box steps too: it never replaces.
#[test]
fn enter_never_replaces() {
    let mut h = cats();
    replacing(&mut h, "cat", "dog");
    press(&mut h, Key::Enter);
    press(&mut h, Key::Enter);
    assert_eq!((cell(&h, "A1"), cell(&h, "A2"), cell(&h, "B5")), ("cat".into(), "a cat".into(), "cat".into()));
}

#[test]
fn f3_steps_and_opens_with_the_last_words() {
    let mut h = cats();
    open(&mut h, "cat");
    press(&mut h, Key::Escape);
    assert!(!shown(&h, "find:box"));
    select(&mut h, "A3");
    push(&mut h, Key::F3, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!((active(&h), value(&h, "Find")), ("B5".into(), "cat".into()), "the last words, not the selected ones");
    assert!(h.state().app.dialog.is_none(), "no other window");
    // On the page with the bar open, both ways from the bird between the cats.
    let at = spot(&h, "find:box").unwrap().center() + vec2(0.0, 300.0);
    for (modifiers, to) in [(Modifiers::SHIFT, "A2"), (Modifiers::NONE, "B5")] {
        click(&mut h, at);
        select(&mut h, "A3");
        push(&mut h, Key::F3, modifiers);
        h.run_steps(2);
        assert_eq!(active(&h), to, "{modifiers:?}");
    }
    type_text(&mut h, "z");
    assert_eq!(value(&h, "Find"), "cat", "the page kept the keyboard");
}

/// After a Replace Ctrl+Z in the bar is the page's Undo, until something is typed there.
#[test]
fn ctrl_z_after_a_replace_is_the_pages() {
    let mut h = cats();
    replacing(&mut h, "cat", "dog");
    hit(&mut h, "find:replace");
    assert_eq!((cell(&h, "A1"), active(&h)), ("dog".into(), "A2".into()));
    push(&mut h, Key::Z, CTRL);
    h.run_steps(2);
    assert_eq!((cell(&h, "A1"), value(&h, "Replace with")), ("cat".into(), "dog".into()));
    hit(&mut h, "find:next");
    hit(&mut h, "find:replace");
    let after = ["A1", "A2", "B5"].map(|at| cell(&h, at));
    type_text(&mut h, "s");
    push(&mut h, Key::Z, CTRL);
    h.run_steps(2);
    assert_eq!(["A1", "A2", "B5"].map(|at| cell(&h, at)), after, "something was typed: the box's own");
}

/// A click on an arrow, a button or an empty part gives the box the keyboard back; on the page, the page.
#[test]
fn a_click_on_the_bar_keeps_the_keyboard_in_the_box() {
    let mut h = cats();
    open(&mut h, "cat");
    let empty = spot(&h, "find:close").unwrap().center() - vec2(60.0, 0.0);
    for name in ["find:next", "find:open-replace", "find:options"] {
        hit(&mut h, name);
        type_text(&mut h, "x");
        press(&mut h, Key::Backspace);
        assert_eq!(value(&h, "Find"), "cat", "{name}");
        assert_eq!((cell(&h, "A1"), h.state().app.editor.is_none()), ("cat".into(), true), "{name}");
    }
    click(&mut h, empty);
    type_text(&mut h, "s");
    assert_eq!(value(&h, "Find"), "cats");
    let page = spot(&h, "find:box").unwrap().center() + vec2(200.0, 400.0);
    click(&mut h, page);
    type_text(&mut h, "y");
    assert_eq!(value(&h, "Find"), "cats");
    assert!(h.state().app.editor.is_some(), "typed on the page");
    press(&mut h, Key::Escape);
    assert!(shown(&h, "find:box"), "Escape on the page is the page's");
}

/// Escape closes an open menu first, then the bar.
#[test]
fn escape_closes_the_menu_first() {
    let mut h = cats();
    open(&mut h, "cat");
    hit(&mut h, "find:options");
    hit(&mut h, "select:find_scope");
    assert!(shown(&h, "select:find_scope:Range"));
    press(&mut h, Key::Escape);
    h.run_steps(3);
    assert!(!shown(&h, "select:find_scope:Range") && shown(&h, "find:box"));
    press(&mut h, Key::Escape);
    h.run_steps(3);
    assert!(!shown(&h, "find:box"));
}

/// Under a dialog the bar stays and gets no keys.
#[test]
fn a_dialog_has_the_keyboard() {
    let mut h = cats();
    open(&mut h, "cat");
    h.state_mut().app.open_dialog("goTo", json!({}));
    h.run_steps(3);
    let dialog = h.ctx.memory(|m| m.top_modal_layer()).is_some();
    crate::input::note_modal(&h.ctx);
    push(&mut h, Key::Enter, Modifiers::NONE);
    text(&mut h, "s");
    h.step();
    assert_eq!((value(&h, "Find"), active(&h), shown(&h, "find:box")), ("cat".into(), "A1".into(), true), "a modal: {dialog}");
}

/// Every button can be reached and pressed with the keyboard alone, and Tab goes round.
#[test]
fn tab_reaches_every_button() {
    let mut h = cats();
    replacing(&mut h, "cat", "dog");
    hit(&mut h, "find:options");
    let on = |h: &Sheets| {
        let id = h.ctx.memory(|m| m.focused()).expect("something has the keyboard");
        let at = h.ctx.read_response(id).expect("it is drawn").rect.center();
        let names =
            ["find:box", "find:with", "find:replace", "find:all", "find:prev", "find:next", "find:open-replace", "find:options", "find:close"];
        let named = names.iter().find(|n| spot(h, n).is_some_and(|r| r.contains(at)));
        let row = ["Match case", "Whole cell", "Regular expressions", "Search in formulas"];
        let named = named.or_else(|| row.iter().find(|n| h.get_by_label(n).rect().contains(at)));
        named.copied().unwrap_or(if spot(h, "select:find_scope").unwrap().contains(at) { "scope" } else { "?" })
    };
    let round = [
        "find:box",
        "find:with",
        "find:replace",
        "find:all",
        "find:prev",
        "find:next",
        "find:open-replace",
        "find:options",
        "find:close",
        "scope",
        "Match case",
        "Whole cell",
        "Regular expressions",
        "Search in formulas",
        "find:box",
    ];
    hit(&mut h, "find:box");
    for (i, name) in round.iter().enumerate() {
        assert_eq!(on(&h), *name, "after {i} times Tab");
        press(&mut h, Key::Tab);
    }
    for name in ["find:box", "Search in formulas", "Regular expressions"] {
        push(&mut h, Key::Tab, Modifiers::SHIFT);
        h.run_steps(2);
        assert_eq!(on(&h), name, "Shift+Tab");
    }
    // Letters on a button are nobody's; Space and Enter press it.
    type_text(&mut h, "x");
    assert!(h.state().app.editor.is_none() && value(&h, "Find") == "cat");
    hit(&mut h, "find:with");
    press(&mut h, Key::Tab);
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert_eq!((cell(&h, "A1"), cell(&h, "A2"), on(&h)), ("dog".into(), "a cat".into(), "find:replace"), "one Enter, one Replace");
    press(&mut h, Key::Tab);
    press(&mut h, Key::Space);
    h.run_steps(2);
    assert_eq!((cell(&h, "A2"), cell(&h, "B5")), ("a dog".into(), "dog".into()));
    press(&mut h, Key::Escape);
    assert!(!shown(&h, "find:box"), "Escape closes from a button too");
}

/// The list of "Search in" with the keyboard: it opens, a choice is taken, and the keyboard stays in the bar.
#[test]
fn the_list_works_with_the_keyboard() {
    let mut h = cats();
    open(&mut h, "cat");
    hit(&mut h, "find:options");
    // The arrows, Replace, Options and the cross are before it.
    for _ in 0..6 {
        press(&mut h, Key::Tab);
    }
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert!(shown(&h, "select:find_scope:All sheets"), "Enter opens it");
    press(&mut h, Key::Escape);
    h.run_steps(3);
    assert!(!shown(&h, "select:find_scope:All sheets") && shown(&h, "find:box"), "Escape closes the list only");
    press(&mut h, Key::Enter);
    h.run_steps(2);
    // "This sheet", then "All sheets".
    press(&mut h, Key::Tab);
    press(&mut h, Key::Tab);
    let on = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).map(|r| r.rect.center());
    let row = spot(&h, "select:find_scope:All sheets");
    assert!(on.zip(row).is_some_and(|(at, r)| r.contains(at)), "Tab goes to its rows: {on:?} {row:?}");
    press(&mut h, Key::Enter);
    h.run_steps(3);
    assert_eq!((active(&h).as_str(), h.state().find.count_words().as_str()), ("A1", "1 of 3, all sheets"));
    type_text(&mut h, "x");
    assert!(h.state().app.editor.is_none(), "nothing is typed on the page");
    // A click beside the list only closes it, as with the mouse; the next one is the page's.
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert!(shown(&h, "select:find_scope:All sheets"), "the button still has the keyboard");
    let page = spot(&h, "find:box").unwrap().center() + vec2(500.0, 400.0);
    click(&mut h, page);
    h.run_steps(2);
    assert!(!shown(&h, "select:find_scope:All sheets"));
    type_text(&mut h, "s");
    assert_eq!((typing(&h), value(&h, "Find")), (String::new(), "cats".into()));
    click(&mut h, page);
    type_text(&mut h, "y");
    assert_eq!(typing(&h), "y");
}

/// A click on an arrow that is grey does nothing, and the box keeps the keyboard.
#[test]
fn a_click_on_a_grey_arrow_does_nothing() {
    let mut h = cats();
    open(&mut h, "zebra");
    for name in ["find:next", "find:prev"] {
        assert!(h.get_by_label(if name == "find:next" { "Next match" } else { "Previous match" }).accesskit_node().is_disabled());
        hit(&mut h, name);
        assert_eq!(active(&h), "D9", "{name}");
    }
    type_text(&mut h, "s");
    assert_eq!((value(&h, "Find"), h.state().app.editor.is_none()), ("zebras".into(), true));
}

/// A formula that isn't finished is never entered from the bar, whatever is done there; Esc in the cell
/// still brings back what the cell held.
#[test]
fn an_open_formula_waits_in_the_bar_whatever_is_done() {
    for way in ["letters", "enter", "shift+enter", "f3", "find:next", "find:prev", "find:replace", "find:all"] {
        for typed in ["=A1*", "=1+1"] {
            let mut h = cats();
            put(&mut h, "B2", "1000");
            select(&mut h, "B2");
            type_text(&mut h, typed);
            replacing(&mut h, "cat", "dog");
            match way {
                "letters" => {}
                "enter" => press(&mut h, Key::Enter),
                "shift+enter" => push(&mut h, Key::Enter, Modifiers::SHIFT),
                "f3" => press(&mut h, Key::F3),
                button => hit(&mut h, button),
            }
            h.run_steps(3);
            let held = h.state().app.session.active().unwrap().wb.sheets[0].input_text(CellRef::parse("B2").unwrap());
            assert_eq!((held.as_str(), active(&h).as_str(), typing(&h).as_str()), ("1000", "B2", typed), "{way}");
            assert_eq!((cell(&h, "A1"), cell(&h, "B5")), ("cat".into(), "cat".into()), "{way}: nothing replaced");
            if way == "letters" {
                says(&h, "3 found");
                assert!(h.query_by_label("Finish the formula first.").is_none());
            } else {
                says(&h, "Finish the formula first.");
            }
            press(&mut h, Key::Escape);
            assert!(!shown(&h, "find:box") && typing(&h) == typed, "{way}: the first Escape closes the bar");
            press(&mut h, Key::Escape);
            assert!(h.state().app.editor.is_none(), "{way}: the second is the cell's");
            assert_eq!(cell(&h, "B2"), "1000", "{way}");
        }
    }
}

/// Text in an open cell: typing in the box only counts, a step enters it as a click on another cell does.
#[test]
fn an_open_text_waits_until_a_step() {
    let mut h = cats();
    type_text(&mut h, "one");
    open(&mut h, "cat");
    assert_eq!((typing(&h), active(&h), cell(&h, "D9")), ("one".into(), "D9".into(), String::new()));
    says(&h, "3 found");
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert_eq!((typing(&h), active(&h), cell(&h, "D9")), (String::new(), "A1".into(), "one".into()));
}

/// The sentence goes when the formula does.
#[test]
fn finish_the_formula_goes_away() {
    let mut h = cats();
    type_text(&mut h, "=1+");
    open(&mut h, "cat");
    press(&mut h, Key::Enter);
    says(&h, "Finish the formula first.");
    h.state_mut().app.cancel_edit();
    h.run_steps(2);
    assert!(h.query_by_label("Finish the formula first.").is_none());
}

/// Once the page was edited, Ctrl+Z in the box is the box's own again: that edit stays.
#[test]
fn an_edit_on_the_page_ends_the_pages_undo_in_the_bar() {
    let mut h = cats();
    replacing(&mut h, "cat", "dog");
    hit(&mut h, "find:replace");
    put(&mut h, "D1", "later");
    h.run_steps(2);
    for key in [Key::Z, Key::Y] {
        push(&mut h, key, CTRL);
        h.run_steps(2);
        assert_eq!((cell(&h, "A1"), cell(&h, "D1")), ("dog".into(), "later".into()), "{key:?}");
    }
}

/// Ctrl+Z and Ctrl+Y (or Ctrl+Shift+Z) in the bar after a Replace: back and forth, one frame or more.
#[test]
fn redo_in_the_bar_is_the_pages_too() {
    for same_frame in [true, false] {
        for again in [(Key::Y, CTRL), (Key::Z, Modifiers { shift: true, ..CTRL })] {
            let mut h = cats();
            replacing(&mut h, "cat", "dog");
            hit(&mut h, "find:replace");
            push(&mut h, Key::Z, CTRL);
            if !same_frame {
                h.run_steps(2);
                assert_eq!(cell(&h, "A1"), "cat");
            }
            push(&mut h, again.0, again.1);
            h.run_steps(3);
            assert_eq!((cell(&h, "A1"), value(&h, "Replace with")), ("dog".into(), "dog".into()), "{again:?}");
            push(&mut h, Key::Z, CTRL);
            h.run_steps(3);
            assert_eq!(cell(&h, "A1"), "cat", "and back once more");
        }
    }
}

// ---- which cell ----

/// All sheets: typing goes to the match nearest after the selected cell on this sheet, and to another
/// sheet only when this one has none.
#[test]
fn typing_stays_on_this_sheet_while_it_has_a_match() {
    let mut h = two_sheets(&["cat", "cow", "zebra"]);
    open(&mut h, "x");
    search_in(&mut h, "All sheets", "");
    sheet(&mut h, 1);
    select(&mut h, "A2");
    hit(&mut h, "find:box");
    press(&mut h, Key::Backspace);
    type_text(&mut h, "c");
    assert_eq!(place(&h), (1, "A2".into()), "the selected cell itself");
    type_text(&mut h, "at");
    assert_eq!(place(&h), (1, "A1".into()), "round, on this sheet; not the first of the file");
    sheet(&mut h, 0);
    hit(&mut h, "find:box");
    push(&mut h, Key::A, CTRL);
    type_text(&mut h, "z");
    assert_eq!(place(&h), (1, "A3".into()), "none here: the next sheet that has one");
}

/// A range on another sheet: the match it went to is the one that is shown, so Replace changes it.
#[test]
fn a_range_on_another_sheet_keeps_its_match() {
    let mut h = two_sheets(&["cat", "bird", "cat"]);
    push(&mut h, Key::H, CTRL);
    h.run_steps(2);
    search_in(&mut h, "Range", "Sheet2!A1:A9");
    hit(&mut h, "find:with");
    type_text(&mut h, "dog");
    hit(&mut h, "find:box");
    // Pasted: with letter after letter the last one starts on that sheet already.
    h.input_mut().events.push(Event::Paste("cat".into()));
    h.run_steps(3);
    assert_eq!(place(&h), (1, "A1".into()));
    says(&h, "1 of 2, range");
    hit(&mut h, "find:replace");
    assert_eq!((cell(&h, "A1"), cell(&h, "A3"), place(&h)), ("dog".into(), "cat".into(), (1, "A3".into())), "the first press replaces");
}

/// This sheet has none and others do: the bar says so, with how many.
#[test]
fn none_here_names_the_other_sheets() {
    let mut h = two_sheets(&["zebra", "a zebra", "cow"]);
    open(&mut h, "zebra");
    says(&h, "0 of 0");
    pause(&mut h);
    says(&h, "None on this sheet, 2 on others");
    assert_eq!(place(&h), (0, "D9".into()), "it stays here");
    type_text(&mut h, "s");
    h.run_steps(2);
    says(&h, "0 of 0");
    // Found there after an edit, and with a hidden sheet, which is named apart.
    let mut h = two_sheets(&["zebra"]);
    h.state_mut().app.session.execute("sheet.hide", json!({"sheet": 1})).unwrap();
    open(&mut h, "zebra");
    pause(&mut h);
    says(&h, "0 of 0");
    says(&h, "1 on hidden sheets.");
    // A match here: nothing about the others.
    let mut h = two_sheets(&["cat"]);
    open(&mut h, "cat");
    says(&h, "1 of 3");
}

/// Every letter read all other sheets (card 645).
#[test]
fn the_other_sheets_wait_for_a_pause_in_the_typing() {
    let mut h = two_sheets(&["zebra", "a zebra"]);
    push(&mut h, Key::F, CTRL);
    h.run_steps(2);
    for (letter, says_then) in [("z", "0 of 0"), ("e", "0 of 0")] {
        type_text(&mut h, letter);
        h.run_steps(3);
        says(&h, says_then);
    }
    pause(&mut h);
    says(&h, "None on this sheet, 2 on others");
    // An edit here doesn't take the sentence away while they are counted again.
    put(&mut h, "C3", "nothing");
    for _ in 0..60 {
        h.step();
        says(&h, "None on this sheet, 2 on others");
    }
}

#[test]
fn it_starts_with_the_selected_words() {
    let mut h = cats();
    select(&mut h, "A3");
    push(&mut h, Key::F, CTRL);
    h.run_steps(3);
    assert_eq!(value(&h, "Find"), "bird");
    says(&h, "1 of 1");
    type_text(&mut h, "c");
    assert_eq!(value(&h, "Find"), "c", "they were selected");
    press(&mut h, Key::Escape);
    // Several cells and a formula say nothing to look for.
    put(&mut h, "C1", "=1+1");
    for at in ["A1:A3", "C1", "D9"] {
        select(&mut h, at);
        push(&mut h, Key::F, CTRL);
        h.run_steps(3);
        assert_eq!(value(&h, "Find"), "c", "{at}");
        press(&mut h, Key::Escape);
    }
}

#[test]
fn replace_changes_the_match_that_is_shown_and_no_other() {
    let mut h = cats();
    replacing(&mut h, "cat", "dog");
    says(&h, "1 of 3");
    // Another cell clicked: this press only shows.
    select(&mut h, "A3");
    hit(&mut h, "find:replace");
    assert_eq!((cell(&h, "A1"), cell(&h, "B5"), active(&h)), ("cat".into(), "cat".into(), "B5".into()));
    // Its text changed since: again it only shows.
    put(&mut h, "B5", "my cat");
    hit(&mut h, "find:replace");
    assert_eq!(cell(&h, "B5"), "my cat");
    hit(&mut h, "find:replace");
    assert_eq!((cell(&h, "B5"), active(&h)), ("my dog".into(), "A1".into()));
    says(&h, "1 of 2");
}

/// A click in the other box takes the keyboard there, both ways.
#[test]
fn a_click_on_the_other_box_goes_there() {
    let mut h = cats();
    replacing(&mut h, "cat", "dog");
    for (name, label, held) in [("find:box", "Find", "cat"), ("find:with", "Replace with", "dog"), ("find:box", "Find", "cats")] {
        let r = spot(&h, name).unwrap();
        click(&mut h, r.right_center() - vec2(12.0, 0.0));
        h.run_steps(2);
        type_text(&mut h, "s");
        assert_eq!(value(&h, label), format!("{held}s"), "{name}");
    }
}

/// A cell that is being typed in is entered first. One that is refused: nothing is replaced.
#[test]
fn a_half_typed_cell_is_entered_first() {
    for button in ["find:replace", "find:all"] {
        for (typed, held) in [("new cat", "new dog"), ("a cat too many", "")] {
            let mut h = cats();
            if held.is_empty() {
                let rule = json!({"range": "A1:Z99", "type": "textLength", "operator": "lessThan", "formula1": "9", "errorStyle": "stop"});
                h.state_mut().app.session.execute("data.validation", rule).unwrap();
            }
            replacing(&mut h, "cat", "dog");
            select(&mut h, "D9");
            let page = spot(&h, "find:box").unwrap().center() + vec2(200.0, 400.0);
            click(&mut h, page);
            let at = active(&h);
            type_text(&mut h, typed);
            assert!(h.state().app.editor.is_some());
            hit(&mut h, button);
            let refused = held.is_empty();
            if refused {
                assert_eq!((cell(&h, "A1"), cell(&h, &at)), ("cat".into(), "".into()), "{button} {typed}");
            } else if button == "find:all" {
                assert_eq!((cell(&h, "A1"), cell(&h, &at)), ("dog".into(), held.into()), "{button} {typed}");
            } else {
                assert_eq!((cell(&h, "A1"), cell(&h, &at)), ("cat".into(), typed.into()), "{button} {typed}: the first press shows");
            }
        }
    }
}

#[test]
fn another_sheet_counts_again_and_shows_nothing_yet() {
    let mut h = cats();
    h.state_mut().app.session.execute("home.insertSheet", json!({})).unwrap();
    put(&mut h, "A1", "cat");
    h.state_mut().app.session.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    replacing(&mut h, "cat", "dog");
    says(&h, "1 of 3");
    h.state_mut().app.session.execute("sheet.activate", json!({"sheet": 1})).unwrap();
    h.run_steps(2);
    says(&h, "1 found");
    hit(&mut h, "find:replace");
    assert_eq!(cell(&h, "A1"), "cat", "only shown");
    says(&h, "1 of 1");
}

#[test]
fn an_edit_under_the_bar_is_counted() {
    let mut h = cats();
    replacing(&mut h, "cat", "dog");
    put(&mut h, "D1", "cat");
    hit(&mut h, "find:all");
    says(&h, "4 cells changed.");
    assert_eq!(cell(&h, "D1"), "dog");
    put(&mut h, "D1", "cat");
    h.run_steps(60);
    says(&h, "1 found");
}

/// The second press of a double click doesn't do it all again.
#[test]
fn a_double_click_replaces_once() {
    let mut h = cats();
    replacing(&mut h, "cat", "cats");
    let at = spot(&h, "find:all").unwrap().center();
    click(&mut h, at);
    click(&mut h, at);
    h.run_steps(2);
    assert_eq!(cell(&h, "A1"), "cats");
}

#[test]
fn a_viewer_finds_and_replaces_nothing() {
    let mut h = cats();
    h.state_mut().app.session.read_only = true;
    open(&mut h, "cat");
    push(&mut h, Key::H, CTRL);
    h.run_steps(3);
    assert!(!shown(&h, "find:open-replace") && !shown(&h, "find:replace"));
    // The rights go while it is open.
    let mut h = cats();
    replacing(&mut h, "cat", "dog");
    let at = spot(&h, "find:all").unwrap().center();
    h.state_mut().app.session.read_only = true;
    click(&mut h, at);
    h.run_steps(2);
    assert_eq!(cell(&h, "A1"), "cat");
    assert!(!shown(&h, "find:all"));
}

#[test]
fn hidden_sheets_are_named_and_not_stepped_into() {
    let mut h = cats();
    for (id, p) in [
        ("home.insertSheet", json!({})),
        ("range.setValues", json!({"range": "A1", "values": [["cat"], ["cat"]]})),
        ("sheet.hide", json!({"sheet": 1})),
    ] {
        h.state_mut().app.session.execute(id, p).unwrap();
    }
    open(&mut h, "cat");
    hit(&mut h, "find:options");
    hit(&mut h, "select:find_scope");
    hit(&mut h, "select:find_scope:All sheets");
    says(&h, "1 of 3, all sheets");
    says(&h, "2 more on hidden sheets.");
}

#[test]
fn what_cannot_be_read_stands_in_the_counts_place() {
    let mut h = cats();
    open(&mut h, "(");
    hit(&mut h, "find:options");
    h.get_by_label("Regular expressions").click();
    h.run_steps(3);
    says(&h, "Not a valid pattern");
    assert!(h.get_by_label("Next match").accesskit_node().is_disabled());
    h.get_by_label("Regular expressions").click();
    h.run_steps(3);
    hit(&mut h, "select:find_scope");
    hit(&mut h, "select:find_scope:Range");
    hit(&mut h, "find:range");
    type_text(&mut h, "nowhere");
    h.run_steps(2);
    says(&h, "Not a valid range");
}

/// Nothing lies over something else or outside the window, also with the longest sentence.
#[test]
fn every_part_has_its_own_place() {
    for width in [1440.0, 1200.0, 700.0, 420.0] {
        let mut h = page_sized(width, 800.0);
        for i in 1..30 {
            put(&mut h, &format!("A{i}"), if i % 2 == 0 { "=\"cat\"" } else { "cat" });
        }
        replacing(&mut h, "cat", "dog");
        hit(&mut h, "find:options");
        hit(&mut h, "find:all");
        says(&h, "15 cells changed. 14 left alone: 14 formulas.");
        let names = [
            "find:box",
            "find:prev",
            "find:next",
            "find:open-replace",
            "find:options",
            "find:with",
            "find:replace",
            "find:all",
            "find:close",
            "select:find_scope",
        ];
        let mut rects: Vec<_> = names.iter().map(|n| (n.to_string(), spot(&h, n).unwrap_or_else(|| panic!("{n} at {width}")))).collect();
        for label in ["Match case", "Whole cell", "Regular expressions", "Search in formulas", "15 cells changed. 14 left alone: 14 formulas."] {
            rects.push((label.into(), h.get_by_label(label).rect()));
        }
        for (i, (a, r)) in rects.iter().enumerate() {
            assert!(r.left() >= 0.0 && r.right() <= width, "{a} at {width}: {r:?}");
            for (b, q) in &rects[i + 1..] {
                assert!(!r.shrink(1.0).intersects(q.shrink(1.0)), "{a} {r:?} and {b} {q:?} at {width}");
            }
        }
        if width >= 1200.0 {
            assert!((rects[0].1.center().y - rects[7].1.center().y).abs() < 1.0, "one row at {width}");
        }
    }
}
