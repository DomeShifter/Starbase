//! Card 497: a table change that can't be a suggestion is refused while Suggesting is on, with a
//! message whose button switches to Editing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::json;
use starbase_design::ui::message_bar::current;
use wordcraft_doc::{Path, StoryRef, Table};
use wordcraft_engine::CellRange;
use wordcraft_engine::cmd::table_mouse::cell_rects;

use crate::shell_tests::{Win, body_text, click, menu, run, steps, type_text, window};

type H = Harness<'static, Win>;

const REFUSED: &str = "This table change can't be a suggestion. Switch to Editing to make it.";
const ONLY_SUGGESTIONS: &str = "This table change can't be a suggestion, and this document only allows suggestions.";
const SWITCH: &str = "Switch to Editing";

/// A window with a 3x3 table made in Editing, the caret in its first cell, then Suggesting on.
fn suggesting() -> H {
    let mut h = window(1400.0);
    run(&mut h, "insert.table", json!({"rows": 3, "cols": 3}));
    run(&mut h, "text.insert", json!({"text": "Apples"}));
    run(&mut h, "review.trackChanges", json!({"value": true}));
    assert_eq!(h.state_mut().state()["mode"], "suggesting");
    h
}

fn table(h: &H) -> Table {
    let doc = &h.state().app.session.doc;
    doc.story(StoryRef::Body).unwrap().iter().find_map(|b| b.as_table()).cloned().expect("a table")
}

fn columns(h: &H) -> usize {
    table(h).grid.len()
}

/// The message on the screen and its button.
fn said(h: &H) -> Option<(String, Option<String>)> {
    current(&h.ctx).map(|m| (m.text, m.action))
}

fn refused() -> Option<(String, Option<String>)> {
    Some((REFUSED.into(), Some(SWITCH.into())))
}

/// Where the middle of cell (`row`, `cell`) and its right and bottom borders are on the screen.
fn cell(h: &mut H, row: usize, cell: usize) -> (Pos2, f32, f32) {
    let table_at = {
        let body = h.state().app.session.doc.story(StoryRef::Body).unwrap();
        body.iter().position(|b| b.as_table().is_some()).expect("a table") as u32
    };
    let app = &mut h.state_mut().app;
    let page = app.canvas.page_rects[0];
    let laid = app.session.layout();
    let scale = page.width() / laid.pages[0].w;
    let one = CellRange { story: StoryRef::Body, table: Path(vec![table_at]), rows: (row, row), cols: (cell, cell), stream: true };
    let (_, r) = cell_rects(&laid, &app.session.doc, &one)[0];
    let at = |x: f32, y: f32| page.min + egui::vec2(x, y) * scale;
    let end = at(r.x + r.w, r.y + r.h);
    (at(r.x + r.w / 2.0, r.y + r.h / 2.0), end.x, end.y)
}

fn press(h: &mut H, pos: Pos2, button: PointerButton, pressed: bool) {
    h.input_mut().events.push(Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE });
    steps(h, 1);
}

fn hover(h: &mut H, pos: Pos2) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 2);
}

/// The row worded `label` of the right-click menu (its name ends with its empty shortcut).
fn pick(h: &mut H, label: &str) {
    h.get_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).click();
    steps(h, 3);
}

#[test]
fn a_refused_menu_change_says_why_and_offers_editing() {
    let mut h = suggesting();
    let (before, depth) = (h.state().app.session.doc.clone(), h.state().app.session.undo_depth());
    menu(&mut h, &["Format", "Table", "Insert column right"]);
    assert_eq!(said(&h), refused());
    assert!(h.state().app.session.doc.same_content(&before), "the table is as it was");
    assert_eq!(h.state().app.session.undo_depth(), depth, "nothing to undo");
    steps(&mut h, 30);
    assert_eq!(said(&h), refused(), "it waits for the reader");

    click(&mut h, SWITCH);
    assert_eq!(h.state_mut().state()["mode"], "editing");
    assert_eq!(said(&h), None);
    assert_eq!(columns(&h), 3, "the button changes the mode, not the table");
    menu(&mut h, &["Format", "Table", "Insert column right"]);
    assert_eq!((columns(&h), said(&h)), (4, None));
}

/// The right-click menu dropped every refusal without a word.
#[test]
fn a_refused_change_from_the_right_click_menu_says_why() {
    let mut h = suggesting();
    let (pos, ..) = cell(&mut h, 1, 1);
    hover(&mut h, pos);
    for pressed in [true, false] {
        press(&mut h, pos, PointerButton::Secondary, pressed);
    }
    steps(&mut h, 3);
    pick(&mut h, "Split cells");
    assert_eq!(said(&h), refused());
    assert!(
        h.query_all(By::new().role(egui::accesskit::Role::Button))
            .all(|n| { n.accesskit_node().label().unwrap_or_default().trim_end() != "Split cells" })
    );
}

#[test]
fn dragging_a_column_border_says_why_and_a_row_border_moves() {
    let mut h = suggesting();
    let grid = table(&h).grid;
    let (mid, right, bottom) = cell(&mut h, 0, 0);
    let border = pos2(right, mid.y);
    hover(&mut h, border);
    press(&mut h, border, PointerButton::Primary, true);
    steps(&mut h, 1);
    assert_eq!(said(&h), refused(), "at the press, not after the whole drag");
    hover(&mut h, border + egui::vec2(40.0, 0.0));
    press(&mut h, border + egui::vec2(40.0, 0.0), PointerButton::Primary, false);
    steps(&mut h, 3);
    assert_eq!(table(&h).grid, grid);

    let border = pos2(mid.x, bottom);
    hover(&mut h, border);
    press(&mut h, border, PointerButton::Primary, true);
    hover(&mut h, border + egui::vec2(0.0, 30.0));
    press(&mut h, border + egui::vec2(0.0, 30.0), PointerButton::Primary, false);
    steps(&mut h, 3);
    let (_, _, lower) = cell(&mut h, 0, 0);
    assert!(lower > bottom + 20.0, "the row grew: {bottom} to {lower}");
}

/// Split cells has a window of its own; it must not open for an answer that is no.
#[test]
fn no_window_opens_for_a_refused_change() {
    let mut h = suggesting();
    menu(&mut h, &["Format", "Table", "Split cells"]);
    assert_eq!(said(&h), refused());
    assert!(h.state().app.dialog.is_none());
}

#[test]
fn the_message_goes_with_the_mode_and_with_the_document() {
    let mut h = suggesting();
    menu(&mut h, &["Format", "Table", "Insert column right"]);
    assert_eq!(said(&h), refused());
    run(&mut h, "review.trackChanges", json!({"value": false}));
    steps(&mut h, 2);
    assert_eq!(said(&h), None, "Editing was chosen another way");

    let mut h = suggesting();
    menu(&mut h, &["Format", "Table", "Insert column right"]);
    menu(&mut h, &["Format", "Table", "Distribute columns"]);
    assert_eq!(said(&h), refused(), "a second refusal leaves one message");
    h.state_mut().app.session = wordcraft_engine::Session::new(wordcraft_doc::Document::new());
    h.state_mut().app.session.doc.settings.track_changes = true;
    steps(&mut h, 3);
    assert_eq!(said(&h), None, "it was about the other document");
}

/// Where Editing isn't to be had, no button offers it.
#[test]
fn a_document_that_only_allows_suggestions_offers_no_editing() {
    let mut h = suggesting();
    h.state_mut().app.session.doc.settings.protection = Some("trackedChanges".into());
    steps(&mut h, 2);
    menu(&mut h, &["Format", "Table", "Insert column right"]);
    assert_eq!(said(&h), Some((ONLY_SUGGESTIONS.into(), None)));
    assert_eq!(columns(&h), 3);
    assert!(h.query_by_label(SWITCH).is_none());
}

/// What can be a suggestion still is one, without a message (also true before this change).
#[test]
fn rows_and_words_are_suggested_as_before() {
    let mut h = suggesting();
    menu(&mut h, &["Format", "Table", "Insert row below"]);
    assert_eq!((table(&h).rows.len(), said(&h)), (4, None));
    assert!(table(&h).rows.iter().any(|r| r.props.ins.is_some()), "the new row is a suggestion");
    type_text(&mut h, "Pears");
    assert!(body_text(&mut h).contains("Pears"));
}

/// Who may only read or comment can't change the table in any mode, so "Switch to Editing" would be no help.
#[test]
fn a_column_border_says_nothing_to_who_may_not_change_the_document() {
    for only in ["view.viewing", "view.commenting"] {
        let mut h = suggesting();
        let grid = table(&h).grid;
        let (mid, right, _) = cell(&mut h, 0, 0);
        let border = pos2(right, mid.y);
        run(&mut h, only, json!({"value": true}));
        hover(&mut h, border);
        // One frame after the press: in Viewing the message would be taken away again on the next.
        press(&mut h, border, PointerButton::Primary, true);
        assert_eq!(said(&h), None, "{only}: at the press");
        assert!(h.state().app.status_msg.as_ref().is_none_or(|m| !m.0.contains("suggestion")), "{only}: nor on the status line");
        hover(&mut h, border + egui::vec2(40.0, 0.0));
        press(&mut h, border + egui::vec2(40.0, 0.0), PointerButton::Primary, false);
        steps(&mut h, 3);
        assert_eq!((said(&h), table(&h).grid), (None, grid), "{only}");
    }
}
