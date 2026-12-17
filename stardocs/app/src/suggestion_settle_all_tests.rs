//! Card 360 (S4): Accept all and Reject all in the Comments panel header. They run the same
//! commands as Tools > Review, each is one Undo step, and they are only there for someone who may
//! settle suggestions and only while there are suggestions. Driven through the whole window (kittest).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;

use crate::shell_tests::{Win, body_text, menu, run, steps, type_text, window};

const EMPTY: &str = "No comments or suggestions yet";

/// "Keep old words" with "old" typed over by "new", then "So " added at the start (two suggestions).
fn two_suggestions() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep old words");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 8}}));
    type_text(&mut h, "new");
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}}));
    type_text(&mut h, "So ");
    steps(&mut h, 3);
    h
}

fn open_panel(h: &mut Harness<'static, Win>) {
    run(h, "view.commentsPane", json!({"value": true}));
    steps(h, 4);
}

fn suggestions(h: &mut Harness<'static, Win>) -> usize {
    h.state_mut().app.run("review.trackedSuggestions", json!({})).unwrap().as_array().map_or(0, Vec::len)
}

fn has_buttons(h: &Harness<'static, Win>) -> (bool, bool) {
    (h.query_all(By::new().label("Accept all")).next().is_some(), h.query_all(By::new().label("Reject all")).next().is_some())
}

#[test]
fn accept_all_settles_every_suggestion_and_one_undo_brings_them_all_back() {
    let mut h = two_suggestions();
    assert_eq!(suggestions(&mut h), 2, "control: two suggestions");
    let pending = body_text(&mut h);
    open_panel(&mut h);
    h.get_by_label("Accept all").click();
    steps(&mut h, 4);
    assert_eq!(body_text(&mut h), "So Keep new words", "new text stays, removed text goes");
    assert_eq!(suggestions(&mut h), 0);
    h.get_by_label(EMPTY);
    assert_eq!(has_buttons(&h), (false, false), "no suggestions left: no buttons");
    run(&mut h, "edit.undo", json!({}));
    steps(&mut h, 3);
    assert_eq!(suggestions(&mut h), 2, "one Undo brings both back");
    assert_eq!(body_text(&mut h), pending);
    assert_eq!(has_buttons(&h), (true, true));
}

#[test]
fn reject_all_settles_every_suggestion_and_one_undo_brings_them_all_back() {
    let mut h = two_suggestions();
    open_panel(&mut h);
    h.get_by_label("Reject all").click();
    steps(&mut h, 4);
    assert_eq!(body_text(&mut h), "Keep old words", "the original stays");
    assert_eq!(suggestions(&mut h), 0);
    run(&mut h, "edit.undo", json!({}));
    steps(&mut h, 3);
    assert_eq!(suggestions(&mut h), 2, "one Undo brings both back");
}

/// Who may settle: the editor gets both buttons; a viewer, a commenter, a public link (viewing) and
/// protected documents get neither, and nothing changes.
#[test]
fn only_people_who_may_edit_get_accept_all_and_reject_all() {
    type Setup = fn(&mut Harness<'static, Win>);
    let roles: [(&str, bool, Setup); 6] = [
        ("owner or editor", true, |_| {}),
        ("viewer", false, |h| run(h, "view.viewing", json!({"value": true}))),
        ("public link", false, |h| run(h, "view.viewing", json!({"value": true}))),
        ("commenter", false, |h| run(h, "view.commenting", json!({"value": true}))),
        ("tracked-changes protection", false, |h| h.state_mut().app.session.doc.settings.protection = Some("trackedChanges".into())),
        ("read-only protection", false, |h| h.state_mut().app.session.doc.settings.protection = Some("readOnly".into())),
    ];
    for (who, shown, setup) in roles {
        let mut h = two_suggestions();
        setup(&mut h);
        let before = body_text(&mut h);
        open_panel(&mut h);
        assert_eq!(h.state().app.canvas.pane_suggestion_rows.len(), 2, "{who} still sees both rows");
        assert_eq!(has_buttons(&h), (shown, shown), "{who}");
        assert_eq!(body_text(&mut h), before, "{who}: nothing changed");
    }
}

#[test]
fn no_buttons_when_there_are_no_suggestions() {
    let mut h = window(1400.0);
    type_text(&mut h, "Plain text");
    open_panel(&mut h);
    h.get_by_label(EMPTY);
    assert_eq!(has_buttons(&h), (false, false));
}

#[test]
fn the_buttons_are_in_the_panel_whatever_the_filter_shows_of_comments() {
    // Under Resolved the suggestion rows are hidden, so the buttons settle nothing visible: they
    // stay (the suggestions still exist) and still act on every suggestion, as the menu does.
    let mut h = two_suggestions();
    open_panel(&mut h);
    h.get_by_label("Resolved").click();
    steps(&mut h, 3);
    assert_eq!(has_buttons(&h), (true, true));
}

#[test]
fn the_tools_menu_items_still_settle_everything() {
    let mut h = two_suggestions();
    menu(&mut h, &["Tools", "Review suggested edits", "Accept all"]);
    steps(&mut h, 4);
    assert_eq!(suggestions(&mut h), 0);
}

/// A comment with no suggestion beside it: the panel is not empty, yet there is nothing to settle.
#[test]
fn a_comment_alone_gets_no_buttons() {
    let mut h = window(1400.0);
    type_text(&mut h, "Plain text");
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 5}}));
    run(&mut h, "review.newComment", json!({"text": "Look here"}));
    open_panel(&mut h);
    h.get_by_label("Look here");
    assert!(h.query_by_label(EMPTY).is_none(), "control: the panel lists the comment");
    assert_eq!(has_buttons(&h), (false, false));
}
