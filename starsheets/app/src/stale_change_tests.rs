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
use gridcraft_engine::model::Workbook;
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

fn page(session: Session) -> Sheets {
    let mut h = Harness::builder().with_size(vec2(1280.0, 900.0)).allow_missing_glyphs().with_accessibility_check(false).build_ui_state(
        |ui, p: &mut Page| {
            let ctx = ui.ctx().clone();
            p.app.logic(&ctx);
            p.pivot.intercept(&mut p.app, &ctx);
            p.shell.ui(&mut p.app, ui);
            p.pivot.ui(&mut p.app, ui);
            p.app.ui(ui);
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
    // B4 has no card (B3 above it is empty): never anything to fill there.
    for at in ["B4", "D9"] {
        h.state_mut().app.session.execute("selection.set", json!({"range": at})).unwrap();
        for _ in 0..2 {
            press_key(&mut h);
            h.step();
            assert!(h.query_by_label("Accept").is_none(), "no card at {at}");
            assert_filled(&h, "", "");
        }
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
    let s = &mut h.state_mut().app.session;
    let d = s.active_mut().unwrap();
    let book = Arc::make_mut(&mut d.wb);
    let mut copy = Arc::new((*book.sheets[0]).clone());
    Arc::make_mut(&mut copy).name = "Two".into();
    book.sheets.push(copy);
    h.step();
    h.state_mut().app.session.active_mut().unwrap().wb.set_active_sheet(1);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    let s = &mut h.state_mut().app.session;
    let (copy, selection) = (wb(s).clone(), s.active().unwrap().selection.clone());
    s.new_workbook();
    let d = s.active_mut().unwrap();
    (d.wb, d.selection) = (copy, selection);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "", "");
    h.run_steps(3); // the grid lays the other file out before the card has a place beside its cell
    assert_card(&h, &["Grace", "Edsger"]);
    press_key(&mut h);
    h.step();
    assert_filled(&h, "Grace", "Edsger");
}

/// Put away with Escape, the card is not on the screen: the key fills nothing. With the suggestions
/// turned off there never is a card, and the key does what the menu does.
#[test]
fn smart_fill_key_without_a_card() {
    let mut h = names();
    let escape = Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.push(escape);
    h.step();
    for _ in 0..3 {
        press_key(&mut h);
        h.step();
        assert!(h.query_by_label("Accept").is_none(), "put away");
        assert_filled(&h, "", "");
    }

    crate::smartfill::set_off(true);
    press_key(&mut h);
    h.run_steps(2);
    crate::smartfill::set_off(false);
    assert_filled(&h, "Grace", "Edsger");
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
    let d = h.state_mut().app.session.active_mut().unwrap();
    let book = Arc::make_mut(&mut d.wb);
    let mut copy = Arc::new((*book.sheets[0]).clone());
    Arc::make_mut(&mut copy).name = "Two".into();
    book.sheets.push(copy);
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
