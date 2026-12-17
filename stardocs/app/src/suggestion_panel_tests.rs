//! Card 360 (S3): the Comments panel lists suggestions too, one row per suggestion, in the same
//! card as the margin: a tick and a cross for someone who may settle it, a click on the row moves
//! the caret to its text. Driven through the whole window (kittest).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::{Value, json};

use crate::shell_tests::{Win, body_text, menu, run, steps, type_text, window};

const LINE: &str = "Replace: old with new";
const EMPTY: &str = "No comments or suggestions yet";

/// "Keep old words" with "old" typed over by "new" in Suggesting mode, the caret at the end.
fn replaced() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep old words");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 8}}));
    type_text(&mut h, "new");
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 14}, "focus": {"block": 0, "off": 14}}));
    steps(&mut h, 3);
    h
}

fn open_panel(h: &mut Harness<'static, Win>) {
    run(h, "view.commentsPane", json!({"value": true}));
    steps(h, 4);
}

/// The suggestion rows as the panel drew them (none while it is shut), as the test hook reports them.
fn rows(h: &mut Harness<'static, Win>) -> Vec<Value> {
    let app = &h.state().app;
    app.canvas
        .pane_suggestion_rows
        .iter()
        .filter(|_| app.session.view.comments_pane)
        .map(|r| json!({ "author": r.author, "line": r.line, "buttons": r.buttons }))
        .collect()
}

fn suggestions(h: &mut Harness<'static, Win>) -> usize {
    h.state_mut().app.run("review.trackedSuggestions", json!({})).unwrap().as_array().map_or(0, Vec::len)
}

#[test]
fn a_replace_is_one_row_with_the_margin_cards_line() {
    let mut h = replaced();
    assert_eq!(suggestions(&mut h), 1, "the engine has one suggestion");
    assert!(rows(&mut h).is_empty(), "the panel is shut: no rows reported");
    open_panel(&mut h);
    let r = rows(&mut h);
    assert_eq!(r.len(), 1, "one row for the removed and the added part: {r:?}");
    assert_eq!(r[0]["line"], LINE);
    assert_eq!(r[0]["buttons"], true);
    assert_eq!(h.query_all(By::new().label(LINE)).count(), 1, "the line is on the page once");
    assert!(h.query_all(By::new().label("Accept")).next().is_some() && h.query_all(By::new().label("Reject")).next().is_some());
    assert!(h.query_by_label(EMPTY).is_none(), "not empty");
}

#[test]
fn tick_on_a_row_accepts_the_whole_suggestion_and_one_undo_brings_it_back() {
    let mut h = replaced();
    open_panel(&mut h);
    h.get_by_label("Accept").click();
    steps(&mut h, 4);
    assert_eq!(body_text(&mut h), "Keep new words", "the new text stays, the removed text goes");
    assert_eq!(suggestions(&mut h), 0);
    assert!(rows(&mut h).is_empty(), "the row is gone after the tick");
    h.get_by_label(EMPTY);
    run(&mut h, "edit.undo", json!({}));
    steps(&mut h, 3);
    assert_eq!(suggestions(&mut h), 1, "one Undo brings the whole suggestion back");
    assert_eq!(rows(&mut h).len(), 1, "and its row");
}

#[test]
fn cross_on_a_row_rejects_the_whole_suggestion() {
    let mut h = replaced();
    open_panel(&mut h);
    h.get_by_label("Reject").click();
    steps(&mut h, 4);
    assert_eq!(body_text(&mut h), "Keep old words", "the original stays");
    assert_eq!(suggestions(&mut h), 0);
    assert!(rows(&mut h).is_empty());
}

#[test]
fn clicking_a_row_moves_the_caret_to_the_suggestion() {
    let mut h = replaced();
    open_panel(&mut h);
    let start = h.state_mut().app.run("review.trackedSuggestions", json!({})).unwrap()[0]["start"]["off"].as_u64().unwrap();
    let before = h.state().app.session.sel.focus.clone();
    assert_ne!(before.off as u64, start, "control: the caret starts elsewhere");
    h.get_by_label(LINE).click();
    steps(&mut h, 4);
    let sel = h.state().app.session.sel.clone();
    assert!(sel.is_collapsed(), "a click on the row puts the caret, selects nothing");
    assert_eq!(sel.focus.off as u64, start, "the caret is at the start of the suggestion");
    assert_eq!(suggestions(&mut h), 1, "a click on the row settles nothing");
    assert!(h.state().app.canvas.suggestion.is_none(), "no margin card from a panel click");
}

#[test]
fn an_empty_panel_says_there_are_no_comments_or_suggestions() {
    let mut h = window(1400.0);
    type_text(&mut h, "Plain text");
    open_panel(&mut h);
    h.get_by_label(EMPTY);
    assert!(rows(&mut h).is_empty());
}

#[test]
fn rows_follow_edits_and_the_resolved_filter_hides_them() {
    let mut h = replaced();
    open_panel(&mut h);
    assert_eq!(rows(&mut h).len(), 1);
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}}));
    type_text(&mut h, "So ");
    steps(&mut h, 3);
    assert_eq!(rows(&mut h).len(), 2, "a new edit adds its row: {:?}", rows(&mut h));
    h.get_by_label("Resolved").click();
    steps(&mut h, 3);
    assert!(rows(&mut h).is_empty(), "suggestions are pending: not under Resolved");
    h.get_by_label("Open").click();
    steps(&mut h, 3);
    assert_eq!(rows(&mut h).len(), 2);
}

/// Who may settle: the editor gets the buttons; a viewer, a commenter, a public link (viewing) and
/// protected documents see the row without them.
#[test]
fn only_people_who_may_edit_get_buttons_on_a_row() {
    type Setup = fn(&mut Harness<'static, Win>);
    let roles: [(&str, bool, Setup); 6] = [
        ("owner or editor", true, |_| {}),
        ("viewer", false, |h| run(h, "view.viewing", json!({"value": true}))),
        ("public link", false, |h| run(h, "view.viewing", json!({"value": true}))),
        ("commenter", false, |h| run(h, "view.commenting", json!({"value": true}))),
        ("tracked-changes protection", false, |h| h.state_mut().app.session.doc.settings.protection = Some("trackedChanges".into())),
        ("read-only protection", false, |h| h.state_mut().app.session.doc.settings.protection = Some("readOnly".into())),
    ];
    for (who, buttons, setup) in roles {
        let mut h = replaced();
        setup(&mut h);
        let before = body_text(&mut h);
        open_panel(&mut h);
        let r = rows(&mut h);
        assert_eq!(r.len(), 1, "{who} still sees the row: {r:?}");
        assert_eq!(r[0]["line"], LINE, "{who}");
        assert_eq!(r[0]["buttons"], buttons, "{who}");
        for label in ["Accept", "Reject"] {
            assert_eq!(h.query_all(By::new().label(label)).next().is_some(), buttons, "{who}: {label}");
        }
        assert_eq!(body_text(&mut h), before, "{who}: nothing changed");
    }
}

#[test]
fn tools_review_suggestions_opens_the_panel() {
    let mut h = replaced();
    assert!(!h.state().app.session.view.comments_pane, "control: the panel is shut");
    menu(&mut h, &["Tools", "Review suggestions"]);
    steps(&mut h, 4);
    assert!(h.state().app.session.view.comments_pane, "the panel is open");
    assert_eq!(rows(&mut h).len(), 1, "with the suggestion listed");
}
