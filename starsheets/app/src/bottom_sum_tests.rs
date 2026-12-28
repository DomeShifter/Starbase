//! Card 350: the quick sum is worked out once per change, not on every frame, and is never old:
//! one test for each way the numbers behind it can change. The grid is drawn too, as in the app.

use std::sync::Arc;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::Workbook;
use gridcraft_engine::{Session, display};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::{Value, json};
use starsheets_sync::{self as sync, Change};

use super::{Bottom, fmt};
use crate::shell::filterviews;

type Sheets = Harness<'static, (SheetApp, Bottom)>;

/// Teams in A1:A5 (under a heading) and the numbers 1, 2, 4, 8 in B2:B5, which are selected.
fn sheets() -> Sheets {
    let mut session = Session::new();
    session.new_workbook();
    let rows = json!([["team", "n"], ["Red", 1], ["Blue", 2], ["Red", 4], ["Blue", 8]]);
    session.execute("range.setValues", json!({"range": "A1", "values": rows})).unwrap();
    session.execute("selection.set", json!({"range": "B2:B5"})).unwrap();
    let app = SheetApp::new(session, Services::default());
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, (app, bottom): &mut (SheetApp, Bottom)| {
            app.logic(ui.ctx());
            filterviews::refresh(app);
            bottom.ui(app, ui);
            app.ui(ui);
        },
        (app, Bottom::default()),
    );
    h.run_steps(4);
    assert_shows(&h, "15");
    h
}

/// Runs a command and draws one frame.
fn run(h: &mut Sheets, cmd: &str, p: Value) {
    h.state_mut().0.session.execute(cmd, p).unwrap();
    h.step();
}

#[track_caller]
fn assert_shows(h: &Sheets, sum: &str) {
    let want = format!("Sum: {sum}");
    let seen = h.query_all_by_label_contains("Sum: ").count();
    // The engine names its own text "Sum: 15" too: the bar's is the button.
    assert!(h.query_by_role_and_label(egui::Role::Button, &want).is_some(), "the bar should show {want:?} ({seen} other sums on screen)");
}

fn wb(h: &Sheets) -> &Arc<Workbook> {
    &h.state().0.session.active().unwrap().wb
}

fn revision(h: &Sheets) -> u64 {
    h.state().0.session.active().unwrap().revision
}

/// What another person's tab sends after setting B2 to 101 (the total is then 115).
fn change_from_someone_else(h: &Sheets) -> Change {
    let before = wb(h).clone();
    let mut theirs = Session::new();
    theirs.new_workbook();
    theirs.active_mut().unwrap().wb = before.clone();
    theirs.execute("range.setValues", json!({"range": "B2", "values": [[101]]})).unwrap();
    Change::State { patch: sync::make_patch(&before, &theirs.active().unwrap().wb) }
}

#[test]
fn quick_sum_is_worked_out_once_while_nothing_changes() {
    let mut h = sheets();
    let before = h.state().1.worked_out;
    assert!(before > 0, "the counter counts");
    h.run_steps(100);
    assert_eq!(h.state().1.worked_out, before, "100 frames with nothing changed");
    assert_eq!(before, 1, "once since the file was opened");
    run(&mut h, "range.setValues", json!({"range": "B2", "values": [[3]]}));
    h.run_steps(100);
    assert_shows(&h, "17");
    assert_eq!(h.state().1.worked_out, 2, "once more for the edit");
}

#[test]
fn quick_sum_follows_an_edit_undo_and_redo() {
    let mut h = sheets();
    run(&mut h, "range.setValues", json!({"range": "B2", "values": [[11]]}));
    assert_shows(&h, "25");
    run(&mut h, "edit.undo", json!({}));
    assert_shows(&h, "15");
    run(&mut h, "edit.redo", json!({}));
    assert_shows(&h, "25");
}

#[test]
fn quick_sum_follows_calculate_now() {
    let mut h = sheets();
    run(&mut h, "range.setValues", json!({"range": "B2", "values": [["=RAND()*1000000"]]}));
    let total = |h: &Sheets| {
        let d = h.state().0.session.active().unwrap();
        fmt(display::stats(d.wb.active().unwrap(), &d.selection.ranges).sum)
    };
    for _ in 0..5 {
        let (old, at) = (total(&h), revision(&h));
        assert_shows(&h, &old);
        run(&mut h, "formulas.calculateNow", json!({}));
        assert_eq!(revision(&h), at, "the engine's change count does not see this one");
        assert_ne!(total(&h), old, "RAND() gave another number");
        assert_shows(&h, &total(&h));
    }
}

#[test]
fn quick_sum_follows_a_change_from_someone_else() {
    let mut h = sheets();
    let (mine, at) = (wb(&h).clone(), revision(&h));
    let change = change_from_someone_else(&h);
    sync::apply(&mut h.state_mut().0.session, &change).unwrap();
    h.step();
    assert_shows(&h, "115");
    // Back to the server's copy, as when a change of ours is refused.
    sync::restore_workbook(&mut h.state_mut().0.session, &mine);
    h.step();
    assert_shows(&h, "15");
    assert_eq!(revision(&h), at, "the engine's change count does not see these");
}

#[test]
fn quick_sum_follows_a_filter() {
    let mut h = sheets();
    run(&mut h, "data.filter", json!({"range": "A1:B5"}));
    run(&mut h, "selection.set", json!({"range": "B2:B5"}));
    assert_shows(&h, "15");
    run(&mut h, "data.filterBy", json!({"column": "A", "values": ["Red"]}));
    run(&mut h, "selection.set", json!({"range": "B2:B5"}));
    assert_shows(&h, "5");
}

/// Opening and closing a view changes the workbook in place when nothing else holds it.
#[test]
fn quick_sum_follows_a_filter_view_opened_and_closed() {
    let mut h = sheets();
    run(&mut h, "selection.set", json!({"range": "A1:B5"}));
    filterviews::run(&mut h.state_mut().0, "panel:filterViewNew", &json!({}));
    h.state_mut().0.run("data.filterBy", json!({"column": "A", "values": ["Red"], "view": 1})).unwrap();
    filterviews::run(&mut h.state_mut().0, "panel:filterViewClose", &json!({}));
    run(&mut h, "selection.set", json!({"range": "B2:B5"}));
    h.run_steps(2);
    assert_shows(&h, "15");
    for _ in 0..2 {
        assert_eq!(Arc::strong_count(wb(&h)), 1, "only the open file holds the workbook");
        filterviews::run(&mut h.state_mut().0, "panel:filterViewOpen", &json!({"id": 1}));
        h.step();
        assert_shows(&h, "5");
        filterviews::run(&mut h.state_mut().0, "panel:filterViewClose", &json!({}));
        h.step();
        assert_shows(&h, "15");
    }
}

#[test]
fn quick_sum_follows_hidden_and_shown_rows() {
    let mut h = sheets();
    run(&mut h, "home.hideRows", json!({"rows": "5:5"}));
    assert_shows(&h, "7");
    run(&mut h, "home.unhideRows", json!({"rows": "5:5"}));
    assert_shows(&h, "15");
}

#[test]
fn quick_sum_follows_the_sheet() {
    let mut h = sheets();
    run(&mut h, "home.insertSheet", json!({"name": "Two"}));
    run(&mut h, "sheet.activate", json!({"sheet": "Two"}));
    run(&mut h, "range.setValues", json!({"range": "B2", "values": [[100], [200]]}));
    run(&mut h, "selection.set", json!({"range": "B2:B5"}));
    assert_shows(&h, "300");
    run(&mut h, "sheet.activate", json!({"sheet": 0}));
    run(&mut h, "selection.set", json!({"range": "B2:B5"}));
    // From here each sheet remembers its selection: only the open sheet differs.
    for _ in 0..2 {
        run(&mut h, "sheet.activate", json!({"sheet": 0}));
        assert_shows(&h, "15");
        run(&mut h, "sheet.activate", json!({"sheet": "Two"}));
        assert_shows(&h, "300");
    }
}

#[test]
fn quick_sum_follows_the_open_file() {
    let mut h = sheets();
    let session = &mut h.state_mut().0.session;
    let first = session.active_index();
    let second = session.new_workbook();
    session.execute("range.setValues", json!({"range": "B2", "values": [[1000], [2000]]})).unwrap();
    session.execute("selection.set", json!({"range": "B2:B5"})).unwrap();
    h.step();
    assert_shows(&h, "3,000");
    for (file, sum) in [(first, "15"), (second, "3,000"), (first, "15")] {
        h.state_mut().0.session.set_active(file);
        h.step();
        assert_shows(&h, sum);
    }
}

#[test]
fn quick_sum_follows_a_selection_of_the_same_size() {
    let mut h = sheets();
    run(&mut h, "selection.set", json!({"range": "B2:B3"}));
    assert_shows(&h, "3");
    run(&mut h, "selection.set", json!({"range": "B3:B4"}));
    assert_shows(&h, "6");
}

/// Remembering which workbook the sum came from must not make the next change copy the workbook:
/// its list of sheets stays the very same memory, it is only moved.
#[test]
fn quick_sum_does_not_make_a_change_copy_the_workbook() {
    let mut h = sheets();
    assert_eq!(Arc::strong_count(wb(&h)), 1, "only the open file holds the workbook");
    let sheets_at = wb(&h).sheets.as_ptr();
    let d = h.state_mut().0.session.active_mut().unwrap();
    let cell = CellRef::parse("B2").unwrap();
    let changed = Arc::make_mut(&mut d.wb);
    assert_eq!(changed.sheets.as_ptr(), sheets_at, "moved, not copied");
    assert!(!changed.active().unwrap().value(cell).is_empty(), "with everything in it");
}

/// Card 691: written with the Locale's marks, as the cells are.
#[test]
fn quick_sum_is_written_in_the_locale() {
    let _l = crate::testregion::region(crate::testregion::GERMANY).enter();
    assert_eq!((fmt(1234.0).as_str(), fmt(-0.5).as_str()), ("1.234", "-0,50"));
}
