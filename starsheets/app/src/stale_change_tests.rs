//! Card 410: the Smart Fill card, the pivot table editor and the web font loader follow every
//! change at once, also the ones GridCraft's `revision` does not count: someone else's paste or
//! import, and this tab's own undo and redo in a live file (the server's workbook is put in place
//! of this one). Two sessions, with the change made and sent as the live server's tabs do it.

use std::sync::Arc;

use egui::{Event, Key, Modifiers, PointerButton, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::{SheetUid, Workbook};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::{Value, json};
use starsheets_sync::{self as sync, Change};

use crate::fonts::OpenWorkbooks;
use crate::pivotpanel::PivotPanel;
use crate::shell::Shell;

struct Page {
    app: SheetApp,
    shell: Shell,
    pivot: PivotPanel,
}

type Sheets = Harness<'static, Page>;

/// Frames are 1/60 s apart, as in a browser: at the harness's own 1/4 s a press held for a few frames
/// is too long for a click, and a test that lets go after a change would pass for that reason alone.
fn page(session: Session) -> Sheets {
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .allow_missing_glyphs()
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, p: &mut Page| {
                let ctx = ui.ctx().clone();
                p.app.logic(&ctx);
                p.pivot.intercept(&mut p.app, &ctx);
                p.shell.ui(&mut p.app, ui);
                p.pivot.ui(&mut p.app, ui);
                p.app.ui(ui);
                crate::house::show_toast(&ctx);
            },
            Page { app: SheetApp::new(session, Services::default()), shell: Shell::default(), pivot: PivotPanel::default() },
        );
    h.run_steps(4);
    h
}

fn session(rows: Value, at: &str) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1", "values": rows})).unwrap();
    s.execute("selection.set", json!({"range": at})).unwrap();
    s
}

fn wb(s: &Session) -> &Arc<Workbook> {
    &s.active().unwrap().wb
}

fn revision(s: &Session) -> u64 {
    s.active().unwrap().revision
}

/// What another person's tab sends after running `cmds` on the same workbook (a paste or an
/// import travels like this: the finished state, not the command).
fn from_someone_else(s: &Session, cmds: &[(&str, Value)]) -> Change {
    let before = wb(s).clone();
    let mut theirs = Session::new();
    theirs.new_workbook();
    theirs.active_mut().unwrap().wb = before.clone();
    for (cmd, p) in cmds {
        theirs.execute(cmd, p.clone()).unwrap();
    }
    Change::State { patch: sync::make_patch(&before, wb(&theirs)) }
}

/// Their change arrives here; GridCraft's change count does not move.
fn arrives(s: &mut Session, cmds: &[(&str, Value)]) {
    let at = revision(s);
    let change = from_someone_else(s, cmds);
    sync::apply(s, &change).unwrap();
    assert_eq!(revision(s), at, "the engine's change count does not see this one");
}

fn cell(h: &Sheets, at: &str) -> String {
    h.state().app.session.active().unwrap().wb.active().unwrap().input_text(CellRef::parse(at).unwrap())
}

/// Adds a copy of the first sheet, as Duplicate does (a new identity), and leaves the first one open.
fn copy_sheet(h: &mut Sheets) {
    let book = Arc::make_mut(&mut h.state_mut().app.session.active_mut().unwrap().wb);
    let mut copy = (*book.sheets[0]).clone();
    (copy.name, copy.uid) = ("Two".into(), SheetUid::fresh());
    book.sheets.push(Arc::new(copy));
}

/// Opens a second file with the same contents and the same cell selected.
fn copy_file(h: &mut Sheets) {
    let s = &mut h.state_mut().app.session;
    let (copy, selection) = (wb(s).clone(), s.active().unwrap().selection.clone());
    s.new_workbook();
    let d = s.active_mut().unwrap();
    (d.wb, d.selection) = (copy, selection);
}

fn select(h: &mut Sheets, at: &str) {
    h.state_mut().app.session.execute("selection.set", json!({"range": at})).unwrap();
}

fn press_or_release(h: &mut Sheets, at: egui::Pos2, pressed: bool) {
    let button = Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([Event::PointerMoved(at), button]);
    h.step();
}

fn set(range: &str, values: Value) -> (&'static str, Value) {
    ("range.setValues", json!({"range": range, "values": values}))
}

// ---- the Smart Fill card ----

/// Names in A1:A4, two first names typed in B1:B2, and B3 is the active cell.
fn names() -> Sheets {
    let h = page(session(json!([["Ada Lovelace", "Ada"], ["Alan Turing", "Alan"], ["Grace Hopper", null], ["Edsger Dijkstra", null]]), "B3"));
    assert_card(&h, &["Grace", "Edsger"]);
    h
}

#[track_caller]
fn assert_card(h: &Sheets, values: &[&str]) {
    assert!(h.query_by_label("Smart Fill").is_some(), "the card is open");
    for v in values {
        assert!(h.query_by_label(v).is_some(), "the card shows {v:?}");
    }
}

#[test]
fn smart_fill_card_follows_a_change_from_someone_else() {
    let mut h = names();
    arrives(&mut h.state_mut().app.session, &[set("A3", json!([["Katherine Johnson"]]))]);
    h.step();
    assert_card(&h, &["Katherine", "Edsger"]);
    assert!(h.query_by_label("Grace").is_none(), "the old value is gone");
    h.run_steps(2);
    h.get_by_label("Accept").click();
    h.run_steps(3);
    assert_eq!((cell(&h, "B3").as_str(), cell(&h, "B4").as_str()), ("Katherine", "Edsger"), "what the card showed");
}

#[test]
fn smart_fill_card_closes_when_someone_else_fills_the_cell() {
    let mut h = names();
    arrives(&mut h.state_mut().app.session, &[set("B3", json!([["Gracie"]]))]);
    h.step();
    assert!(h.query_by_label("Accept").is_none(), "nothing to fill here any more");
    assert_eq!(cell(&h, "B3"), "Gracie");
}

/// In a live file undo is the server's: this tab's own undo is put back, then the server's comes.
#[test]
fn smart_fill_card_follows_an_undo_in_a_live_file() {
    let mut h = names();
    h.state_mut().app.session.execute("range.setValues", json!({"range": "A3", "values": [["Katherine Johnson"]]})).unwrap();
    h.step();
    assert_card(&h, &["Katherine"]);
    let s = &mut h.state_mut().app.session;
    let before = wb(s).clone();
    s.execute("edit.undo", json!({})).unwrap();
    h.step();
    assert_card(&h, &["Grace"]);
    sync::restore_workbook(&mut h.state_mut().app.session, &before);
    h.step();
    assert_card(&h, &["Katherine"]);
    arrives(&mut h.state_mut().app.session, &[set("A3", json!([["Grace Hopper"]]))]);
    h.step();
    assert_card(&h, &["Grace"]);
    assert!(h.query_by_label("Katherine").is_none());
}

/// The change lands between pressing and letting go of Accept: the click was for the old values.
#[test]
fn smart_fill_never_fills_what_a_click_began_before() {
    let mut h = names();
    let at = h.get_by_label("Accept").rect().center();
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.push(Event::PointerMoved(at));
    h.step();
    h.input_mut().events.push(button(true));
    h.step();
    arrives(&mut h.state_mut().app.session, &[set("A3", json!([["Katherine Johnson"]]))]);
    h.input_mut().events.push(button(false));
    h.step();
    h.run_steps(2);
    assert_eq!(cell(&h, "B3"), "", "nothing is filled: the card showed Grace when the click began");
    assert_card(&h, &["Katherine"]);
    // The same click, whole, on the card as it is now does fill.
    for pressed in [true, false] {
        h.input_mut().events.push(button(pressed));
        h.step();
    }
    h.run_steps(2);
    assert_eq!(cell(&h, "B3"), "Katherine");
}

/// Someone typing elsewhere leaves the card as it is, and a click on it counts.
#[test]
fn smart_fill_click_survives_a_change_elsewhere() {
    let mut h = names();
    let at = h.get_by_label("Accept").rect().center();
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([Event::PointerMoved(at), button(true)]);
    h.step();
    arrives(&mut h.state_mut().app.session, &[set("F20", json!([["hello"]]))]);
    h.input_mut().events.push(button(false));
    h.run_steps(3);
    assert_eq!((cell(&h, "B3").as_str(), cell(&h, "B4").as_str()), ("Grace", "Edsger"));
}

/// Ctrl+Alt+Y arrives in the next frame drawn, together with whatever else arrived before it.
/// (`key_press_modifiers` won't do here: it draws a frame for the modifiers before the key.)
fn press_key(h: &mut Sheets) {
    let modifiers = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::ALT;
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key { key: Key::Y, physical_key: None, pressed, repeat: false, modifiers });
    }
}

#[track_caller]
fn assert_filled(h: &Sheets, b3: &str, b4: &str) {
    assert_eq!((cell(h, "B3").as_str(), cell(h, "B4").as_str()), (b3, b4));
}

fn katherine() -> (&'static str, Value) {
    set("A3", json!([["Katherine Johnson"]]))
}

/// Ctrl+Alt+Y in the very frame the change arrives was pressed for the old card.
#[test]
fn smart_fill_key_does_not_fill_what_the_card_did_not_show() {
    for (theirs, b3) in [(katherine(), ""), (set("B3", json!([["Grace"]])), "Grace")] {
        let mut h = names();
        arrives(&mut h.state_mut().app.session, &[theirs]);
        press_key(&mut h);
        h.step();
        h.run_steps(2);
        assert_filled(&h, b3, "");
    }
}

/// One frame later the card has shown the new values, and the key fills those.
#[test]
fn smart_fill_key_fills_the_new_card_once_it_was_drawn() {
    let mut h = names();
    arrives(&mut h.state_mut().app.session, &[katherine()]);
    h.step();
    assert_card(&h, &["Katherine", "Edsger"]);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "Katherine", "Edsger");
}

/// Their change closed the card: the key, pressed for it a moment later, fills nothing. (They typed
/// what the pattern gives, so filling B4 from B3 would be possible.)
#[test]
fn smart_fill_key_fills_nothing_after_a_change_closed_the_card() {
    for frames in [1, 5] {
        let mut h = names();
        arrives(&mut h.state_mut().app.session, &[set("B3", json!([["Grace"]]))]);
        h.run_steps(frames);
        assert!(h.query_by_label("Accept").is_none(), "the card is closed");
        press_key(&mut h);
        h.run_steps(3);
        assert_filled(&h, "Grace", "");
    }
}

/// A change and its undo, with the key in the frame of either: only what was on the screen.
#[test]
fn smart_fill_key_with_an_undo_in_between() {
    let mut h = names();
    arrives(&mut h.state_mut().app.session, &[katherine()]);
    h.step();
    assert_card(&h, &["Katherine"]);
    let grace = set("A3", json!([["Grace Hopper"]]));
    arrives(&mut h.state_mut().app.session, std::slice::from_ref(&grace));
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    assert_card(&h, &["Grace"]);
    // Both between two frames: the card never said anything but Grace, so Grace it is.
    arrives(&mut h.state_mut().app.session, &[katherine()]);
    arrives(&mut h.state_mut().app.session, &[grace]);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "Grace", "Edsger");
}

/// This tab's own undo, in the frame of the key.
#[test]
fn smart_fill_key_in_the_frame_of_an_own_undo() {
    let mut h = names();
    let (cmd, p) = katherine();
    h.state_mut().app.session.execute(cmd, p).unwrap();
    h.step();
    assert_card(&h, &["Katherine"]);
    h.state_mut().app.session.execute("edit.undo", json!({})).unwrap();
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    press_key(&mut h);
    h.step();
    assert_filled(&h, "Grace", "Edsger");
}

/// Another cell, sheet or file has a card of its own: the key waits until that one was drawn.
#[test]
fn smart_fill_key_after_moving_waits_for_the_card() {
    let mut h = names();
    for _ in 0..2 {
        select(&mut h, "D9");
        press_key(&mut h);
        h.step();
        assert!(h.query_by_label("Accept").is_none(), "no pattern at D9");
        assert_filled(&h, "", "");
    }
    h.state_mut().app.session.execute("selection.set", json!({"range": "B3"})).unwrap();
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    assert_card(&h, &["Grace", "Edsger"]);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "Grace", "Edsger");

    // A copy of the sheet, and a copy of the file, offer the very same values.
    let mut h = names();
    copy_sheet(&mut h);
    h.step();
    h.state_mut().app.session.active_mut().unwrap().wb.set_active_sheet(1);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    copy_file(&mut h);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    h.run_steps(3); // the grid lays the other file out before the card has a place beside its cell
    assert_card(&h, &["Grace", "Edsger"]);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "Grace", "Edsger");
}

fn press_escape(h: &mut Sheets) {
    h.input_mut().events.push(Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.step();
    h.input_mut().events.push(Event::Key { key: Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
}

/// The first key shows these values and writes nothing.
#[track_caller]
fn key_shows(h: &mut Sheets, values: &[&str]) {
    let before = wb(&h.state().app.session).clone();
    assert!(h.query_by_label("Accept").is_none(), "no card yet");
    press_key(h);
    h.run_steps(3);
    assert_card(h, values);
    assert!(Arc::ptr_eq(&before, wb(&h.state().app.session)), "the first key writes nothing");
}

/// The names with these first names in column B.
fn names_with(b: [Option<&str>; 4], at: &str) -> Sheets {
    let a = ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Edsger Dijkstra"];
    page(session(json!(a.iter().zip(b).map(|(a, b)| json!([a, b])).collect::<Vec<_>>()), at))
}

/// The key in the first frame after Escape: the card had just gone, so this press only shows it.
#[test]
fn smart_fill_key_right_after_escape_fills_nothing() {
    let mut h = names();
    h.input_mut().events.push(Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.step();
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    assert_card(&h, &["Grace", "Edsger"]);
}

/// James, 22 Dec 2026: with no card showing, the first Ctrl+Alt+Y shows it and the second fills.
/// Put away with Escape or the x, the card comes back; Escape puts it away again, nothing written.
#[test]
fn smart_fill_key_brings_a_closed_card_back() {
    for by_mouse in [false, true] {
        let mut h = names();
        if by_mouse {
            h.get_by_label("×").click();
            h.run_steps(3);
        } else {
            press_escape(&mut h);
        }
        key_shows(&mut h, &["Grace", "Edsger"]);
        press_escape(&mut h);
        assert_filled(&h, "", "");
        assert!(h.query_by_label("Accept").is_none(), "put away again, and it stays away");
        key_shows(&mut h, &["Grace", "Edsger"]);
        press_key(&mut h);
        h.run_steps(2);
        assert_filled(&h, "Grace", "Edsger");
        assert!(h.query_by_label("Accept").is_none(), "done");
    }
}

/// One example, a cell further down, or a cell that has a value: no card by itself, but the key asks.
#[test]
fn smart_fill_key_shows_a_card_that_does_not_come_by_itself() {
    let (ada, alan) = (Some("Ada"), Some("Alan"));
    for (b, at, shown) in [
        ([ada, None, None, None], "B2", &["Alan", "Grace", "Edsger"][..]),
        ([ada, alan, None, None], "B4", &["Grace", "Edsger"][..]),
        ([ada, alan, None, None], "B1", &["Grace", "Edsger"][..]),
    ] {
        let mut h = names_with(b, at);
        key_shows(&mut h, shown);
        press_key(&mut h);
        h.run_steps(2);
        assert_eq!(cell(&h, "B2"), "Alan", "from {at}");
        assert_filled(&h, "Grace", "Edsger");
    }
}

/// Escape on a card that was asked for leaves the column as it was: the second example still brings
/// the card by itself.
#[test]
fn smart_fill_card_still_comes_by_itself_after_an_asked_one_was_closed() {
    let mut h = names_with([Some("Ada"), None, None, None], "B2");
    key_shows(&mut h, &["Alan"]);
    press_escape(&mut h);
    assert!(h.query_by_label("Accept").is_none());
    let (cmd, p) = set("B2", json!([["Alan"]]));
    h.state_mut().app.session.execute(cmd, p).unwrap();
    select(&mut h, "B3");
    h.run_steps(2);
    assert_card(&h, &["Grace", "Edsger"]);
}

/// The card that was asked for belongs to its cell: gone on the next one, and asked for again there.
#[test]
fn smart_fill_key_asks_for_one_cell() {
    let mut h = names_with([Some("Ada"), None, None, None], "B2");
    key_shows(&mut h, &["Alan"]);
    for at in ["B3", "B2"] {
        select(&mut h, at);
        h.run_steps(2);
        key_shows(&mut h, &["Alan"]);
    }
}

/// A change between the first key and the second: the second shows the new values, the third fills.
#[test]
fn smart_fill_second_key_never_fills_what_the_first_did_not_show() {
    let mut h = names_with([Some("Ada"), None, None, None], "B2");
    key_shows(&mut h, &["Alan", "Grace"]);
    arrives(&mut h.state_mut().app.session, &[katherine()]);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    assert_card(&h, &["Alan", "Katherine"]);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "Katherine", "Edsger");
}

/// Holding the key down is one press: it shows the card and does not go on to fill.
#[test]
fn smart_fill_key_held_down_only_shows_the_card() {
    let mut h = names_with([Some("Ada"), None, None, None], "B2");
    let modifiers = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::ALT;
    for _ in 0..5 {
        h.input_mut().events.push(Event::Key { key: Key::Y, physical_key: None, pressed: true, repeat: false, modifiers });
        h.step();
    }
    assert_card(&h, &["Alan"]);
    assert_eq!(cell(&h, "B2"), "");
}

/// The cell is scrolled out of view: the first key brings it back into view with its card.
#[test]
fn smart_fill_key_scrolls_to_the_card() {
    let mut h = names();
    let (cmd, p) = set("F900", json!([["end"]]));
    h.state_mut().app.session.execute(cmd, p).unwrap();
    h.state_mut().app.view_mut().unwrap().scroll.y = 5000.0;
    h.run_steps(3);
    assert!(h.state().app.view().scroll.y > 1000.0, "scrolled away");
    key_shows(&mut h, &["Grace", "Edsger"]);
    assert!(h.state().app.view().scroll.y < 100.0, "back at row 3");
    press_key(&mut h);
    h.step();
    assert_filled(&h, "Grace", "Edsger");
}

/// No pattern: the key says so, in the words Tools > Smart Fill uses, and writes nothing.
#[test]
fn smart_fill_key_says_when_there_is_no_pattern() {
    for (b, at) in [([Some("Ada"), Some("Alan"), None, None], "D9"), ([Some("Ada"), Some("zebra"), Some("yak"), None], "B4"), ([None; 4], "A2")] {
        let mut h = names_with(b, at);
        crate::smartfill::accept(&mut h.state_mut().app);
        let (_, words) = h.state_mut().app.message.take().expect("Tools says so");
        let before = wb(&h.state().app.session).clone();
        assert!(h.query_by_label(&words).is_none());
        press_key(&mut h);
        h.run_steps(3);
        assert!(h.query_by_label(&words).is_some(), "says so at {at}: {words}");
        assert!(h.query_by_label("Accept").is_none());
        assert!(Arc::ptr_eq(&before, wb(&h.state().app.session)), "nothing written at {at}");
    }
}

/// With the suggestions turned off there never is a card, and the key does what the menu does.
#[test]
fn smart_fill_key_with_suggestions_off_fills_at_once() {
    for (b, at) in [([Some("Ada"), Some("Alan"), None, None], "B3"), ([Some("Ada"), None, None, None], "B2")] {
        let mut h = names_with(b, at);
        crate::smartfill::set_off(true);
        press_key(&mut h);
        h.run_steps(2);
        crate::smartfill::set_off(false);
        assert_filled(&h, "Grace", "Edsger");
    }
}

/// A click begun on one sheet or file, let go on another one that offers the very same values.
#[test]
fn smart_fill_click_begun_on_another_sheet_or_file_fills_nothing() {
    for other_file in [false, true] {
        let mut h = names();
        copy_sheet(&mut h);
        // The other file was open before, so its card is there in the first frame.
        let first = h.state().app.session.active_index();
        copy_file(&mut h);
        h.run_steps(4);
        let second = h.state().app.session.active_index();
        h.state_mut().app.session.set_active(first);
        h.run_steps(4);
        let at = h.get_by_label("Accept").rect().center();
        press_or_release(&mut h, at, true);
        if other_file {
            h.state_mut().app.session.set_active(second);
        } else {
            h.state_mut().app.session.active_mut().unwrap().wb.set_active_sheet(1);
        }
        h.step();
        assert_eq!(h.get_by_label("Accept").rect().center(), at, "the same card in the same place");
        press_or_release(&mut h, at, false);
        h.run_steps(2);
        assert_filled(&h, "", "");
        press_or_release(&mut h, at, true);
        press_or_release(&mut h, at, false);
        h.run_steps(2);
        assert_filled(&h, "Grace", "Edsger");
    }
}

/// A whole click in the frame of the change, and one with a change and its undo inside it: each
/// began on a card that is gone.
#[test]
fn smart_fill_click_in_the_frame_of_a_change() {
    let mut h = names();
    let at = h.get_by_label("Accept").rect().center();
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.push(Event::PointerMoved(at));
    h.step();
    arrives(&mut h.state_mut().app.session, &[katherine()]);
    h.input_mut().events.extend([button(true), button(false)]);
    h.step();
    h.run_steps(2);
    assert_filled(&h, "", "");
    h.input_mut().events.push(button(true));
    h.step();
    for theirs in [set("A3", json!([["Grace Hopper"]])), katherine()] {
        arrives(&mut h.state_mut().app.session, &[theirs]);
        h.step();
    }
    h.input_mut().events.push(button(false));
    h.run_steps(3);
    assert_filled(&h, "", "");
    h.input_mut().events.extend([button(true), button(false)]);
    h.run_steps(3);
    assert_filled(&h, "Katherine", "Edsger");
}

/// The open sheet and the active cell change without a new workbook: each is looked at by itself.
#[test]
fn smart_fill_card_follows_the_sheet_and_the_cell() {
    let mut h = names();
    let s = &mut h.state_mut().app.session;
    s.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Two"})).unwrap();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Mary Shelley", "Mary"], ["Jane Austen", "Jane"], ["Emily Bronte", null]]}))
        .unwrap();
    s.execute("selection.set", json!({"range": "B3"})).unwrap();
    h.step();
    assert_card(&h, &["Emily"]);
    for (sheet, first) in [(0, "Grace"), (1, "Emily"), (0, "Grace")] {
        let d = h.state_mut().app.session.active_mut().unwrap();
        d.wb.set_active_sheet(sheet);
        d.selection = gridcraft_engine::Selection::at(CellRef::parse("B3").unwrap());
        h.step();
        assert_card(&h, &[first]);
    }
    h.state_mut().app.session.execute("selection.set", json!({"range": "D9"})).unwrap();
    h.step();
    assert!(h.query_by_label("Accept").is_none(), "no pattern beside D9");
}

// ---- the pivot table editor ----

const EMPTY_AREA: &str = "None yet: use Add.";

/// A pivot table (rows Region, values Sales) with the active cell in it: Columns and Filters are empty.
fn pivot() -> Sheets {
    let mut s = session(json!([["Region", "Team", "Sales"], ["North", "Red", 1], ["South", "Blue", 2]]), "A1");
    s.execute(
        "insert.pivotTable",
        json!({"source": "Sheet1!$A$1:$C$3", "destination": "Sheet1!H3", "name": "P", "rows": ["Region"], "values": ["Sales"]}),
    )
    .unwrap();
    s.execute("selection.set", json!({"range": "H3"})).unwrap();
    let h = page(s);
    assert_empty_areas(&h, 2);
    h
}

#[track_caller]
fn assert_empty_areas(h: &Sheets, n: usize) {
    assert!(h.query_by_label("Pivot table editor").is_some(), "the panel is open");
    assert_eq!(h.query_all_by_label(EMPTY_AREA).count(), n, "areas with nothing in them");
}

fn add_team() -> (&'static str, Value) {
    ("pivot.addField", json!({"pivot": "P", "field": "Team", "area": "columns"}))
}

#[test]
fn pivot_panel_follows_a_change_from_someone_else() {
    let mut h = pivot();
    arrives(&mut h.state_mut().app.session, &[add_team()]);
    h.step();
    assert_empty_areas(&h, 1);
}

#[test]
fn pivot_panel_follows_an_undo_in_a_live_file() {
    let mut h = pivot();
    let (cmd, p) = add_team();
    h.state_mut().app.session.execute(cmd, p).unwrap();
    h.step();
    assert_empty_areas(&h, 1);
    let s = &mut h.state_mut().app.session;
    let before = wb(s).clone();
    s.execute("edit.undo", json!({})).unwrap();
    let undone = wb(s).clone();
    h.step();
    assert_empty_areas(&h, 2);
    sync::restore_workbook(&mut h.state_mut().app.session, &before);
    h.step();
    assert_empty_areas(&h, 1);
    // The server's undo arrives.
    let patch = sync::make_patch(&before, &undone);
    sync::apply(&mut h.state_mut().app.session, &Change::State { patch }).unwrap();
    h.step();
    assert_empty_areas(&h, 2);
}

/// Two pivot tables on one sheet: moving from one to the other changes nothing but the cell.
#[test]
fn pivot_panel_follows_the_table_the_cell_is_in() {
    let mut h = pivot();
    h.state_mut()
        .app
        .session
        .execute(
            "insert.pivotTable",
            json!({"source": "Sheet1!$A$1:$C$3", "destination": "Sheet1!P3", "name": "Q", "rows": ["Region"], "columns": ["Team"], "values": ["Sales"]}),
        )
        .unwrap();
    for (at, empty) in [("P3", 1), ("H3", 2), ("P3", 1)] {
        let d = h.state_mut().app.session.active_mut().unwrap();
        d.selection = gridcraft_engine::Selection::at(CellRef::parse(at).unwrap());
        h.step();
        assert_empty_areas(&h, empty);
    }
}

/// Two sheets may each have a pivot table called P (a duplicated sheet).
#[test]
fn pivot_panel_follows_the_sheet() {
    let mut h = pivot();
    copy_sheet(&mut h);
    let (cmd, p) = add_team();
    h.state_mut().app.session.execute(cmd, p).unwrap();
    h.step();
    assert_empty_areas(&h, 1);
    for (sheet, empty) in [(1, 2), (0, 1), (1, 2)] {
        let d = h.state_mut().app.session.active_mut().unwrap();
        d.wb.set_active_sheet(sheet);
        d.selection = gridcraft_engine::Selection::at(CellRef::parse("H3").unwrap());
        h.step();
        assert_empty_areas(&h, empty);
    }
}

/// Pivot tables P and Q, alike, side by side on one sheet: rows Region and Team, and a filter.
fn two_pivots() -> Sheets {
    let mut s = session(json!([["Region", "Team", "Sales"], ["North", "Red", 1], ["South", "Blue", 2]]), "A1");
    for (name, to) in [("P", "Sheet1!H3"), ("Q", "Sheet1!P3")] {
        let p = json!({"source": "Sheet1!$A$1:$C$3", "destination": to, "name": name, "rows": ["Region", "Team"], "values": ["Sales"]});
        s.execute("insert.pivotTable", p).unwrap();
    }
    s.execute("selection.set", json!({"range": "H3"})).unwrap();
    let mut h = page(s);
    h.run_steps(2);
    h
}

fn pivot_rows(h: &mut Sheets, pivot: &str) -> Vec<String> {
    let v = h.state_mut().app.session.run("pivot.fields", json!({ "pivot": pivot })).unwrap();
    v["rows"].as_array().unwrap().iter().map(|f| f["field"].as_str().unwrap().to_string()).collect()
}

/// The x on the card of row field `field`: the button without a word, on the line of the field's name.
fn field_x(h: &Sheets, field: &str) -> egui::Pos2 {
    let line = h.query_all_by_label(field).map(|n| n.rect()).find(|r| r.left() > 900.0).expect("the field's card").center().y;
    let on_line = |r: &egui::Rect| r.left() > 900.0 && r.y_range().contains(line) && r.width() < 40.0;
    h.query_all_by_role(egui::accesskit::Role::Button).map(|n| n.rect()).find(on_line).expect("its x").center()
}

/// Someone else removes the field while its x is held down: the next field moves into its place.
#[test]
fn pivot_click_begun_on_one_field_never_removes_the_next() {
    let mut h = two_pivots();
    let at = field_x(&h, "Region");
    press_or_release(&mut h, at, true);
    arrives(&mut h.state_mut().app.session, &[("pivot.removeField", json!({"pivot": "P", "field": "Region", "area": "rows"}))]);
    h.run_steps(2);
    assert_eq!(field_x(&h, "Team"), at, "Team is where Region was");
    press_or_release(&mut h, at, false);
    h.run_steps(2);
    assert_eq!(pivot_rows(&mut h, "P"), ["Team"]);
    // The whole click does remove it.
    press_or_release(&mut h, at, true);
    press_or_release(&mut h, at, false);
    h.run_steps(2);
    assert!(pivot_rows(&mut h, "P").is_empty());
}

/// A press held on a field's x while someone else types elsewhere on the sheet still counts.
#[test]
fn pivot_click_survives_a_change_elsewhere() {
    let mut h = two_pivots();
    let at = field_x(&h, "Region");
    press_or_release(&mut h, at, true);
    arrives(&mut h.state_mut().app.session, &[set("F20", json!([["hello"]]))]);
    h.step();
    press_or_release(&mut h, at, false);
    h.run_steps(2);
    assert_eq!(pivot_rows(&mut h, "P"), ["Team"]);
}

/// The cell moves to a table that looks the same while the button is held down: nothing happens there.
#[test]
fn pivot_click_begun_on_one_table_never_changes_another() {
    let mut h = two_pivots();
    let at = field_x(&h, "Region");
    press_or_release(&mut h, at, true);
    select(&mut h, "P3");
    h.run_steps(2);
    assert_eq!(field_x(&h, "Region"), at);
    press_or_release(&mut h, at, false);
    h.run_steps(2);
    assert_eq!((pivot_rows(&mut h, "P").len(), pivot_rows(&mut h, "Q").len()), (2, 2));

    // Add, on another table and on a copy of the sheet.
    for sheet in [0, 1] {
        let mut h = two_pivots();
        copy_sheet(&mut h);
        h.run_steps(2);
        let at = h.query_all_by_label("Add").next().expect("the first Add").rect().center();
        press_or_release(&mut h, at, true);
        if sheet == 0 {
            select(&mut h, "P3");
        } else {
            let d = h.state_mut().app.session.active_mut().unwrap();
            d.wb.set_active_sheet(1);
            d.selection = gridcraft_engine::Selection::at(CellRef::parse("H3").unwrap());
        }
        h.run_steps(2);
        let words = |h: &Sheets| h.query_all_by_label("Sales").count();
        let closed = words(&h);
        press_or_release(&mut h, at, false);
        h.run_steps(2);
        assert_eq!(words(&h), closed, "no menu opens for a click begun on another table");
        press_or_release(&mut h, at, true);
        press_or_release(&mut h, at, false);
        h.run_steps(2);
        assert!(words(&h) > closed, "a whole click opens it");
    }
}

// ---- web fonts ----

fn lobster() -> (&'static str, Value) {
    ("home.fontName", json!({"range": "A1", "name": "Lobster"}))
}

fn uses_lobster(app: &SheetApp) -> bool {
    app.used_fonts().iter().any(|f| f == "Lobster")
}

#[test]
fn web_fonts_are_looked_up_again_after_a_change_from_someone_else() {
    let mut app = SheetApp::new(session(json!([["x"]]), "A1"), Services::default());
    let mut open = OpenWorkbooks::default();
    assert!(open.changed(&app), "a file just opened");
    assert!(!open.changed(&app), "nothing changed");
    assert!(!uses_lobster(&app));
    let mine = wb(&app.session).clone();
    arrives(&mut app.session, &[lobster()]);
    assert!(uses_lobster(&app), "their paste brought the font");
    assert!(open.changed(&app), "so the fonts are looked through again");
    assert!(!open.changed(&app));
    sync::restore_workbook(&mut app.session, &mine);
    assert!(open.changed(&app), "and after an undo");
}

/// Every open file counts, not only the one on top.
#[test]
fn web_fonts_follow_every_open_file() {
    let mut app = SheetApp::new(session(json!([["x"]]), "A1"), Services::default());
    let mut open = OpenWorkbooks::default();
    assert!(open.changed(&app));
    let first = app.session.active_index();
    app.session.new_workbook();
    assert!(open.changed(&app), "one more file");
    assert!(!open.changed(&app));
    app.session.set_active(first);
    arrives(&mut app.session, &[lobster()]);
    app.session.set_active(1 - first);
    assert!(open.changed(&app), "a change in the file behind");
    assert!(!open.changed(&app));
}

// ---- all three ----

/// Remembering the workbook must not itself look like a change, frame after frame.
#[test]
fn watching_a_workbook_leaves_it_alone() {
    for mut h in [names(), pivot()] {
        let at = Arc::as_ptr(wb(&h.state().app.session));
        h.run_steps(20);
        assert_eq!(Arc::as_ptr(wb(&h.state().app.session)), at);
        assert_eq!(Arc::strong_count(wb(&h.state().app.session)), 1, "only the open file holds the workbook");
    }
}
