//! Card 400 (b): every path that deletes a comment thread (Review › Delete Comment on the ribbon or
//! by keytip, the Comments pane, the card's ⋮ Delete, Clear All, Clear Comments and Notes,
//! deleting rows or columns, Remove Duplicates) asks the card's own Delete rule (`may_delete`,
//! comment_rule) through GridCraft's `Session::thread_rule`. A refusal changes nothing and its
//! message names the cell; an allowed delete is undone by Undo.
use super::*;
use gridcraft_engine::model::Comment;
use starbase_design::comment_rule::{OTHERS_DELETE, REPLIED};

/// What the ribbon, keytip, pane, card and menus run for each path (all through `run_or_alert`).
const PATHS: [(&str, &str); 7] = [
    ("review.deleteComment", r#"{"cell": "B2"}"#),
    ("review.deleteComment", r#"{"range": "A1:C3"}"#),
    ("edit.clearAll", r#"{"range": "A1:C3"}"#),
    ("edit.clearComments", r#"{"range": "B2"}"#),
    ("home.deleteRows", r#"{"rows": "2:2"}"#),
    ("home.deleteColumns", r#"{"cols": "B:B"}"#),
    ("data.removeDuplicates", r#"{"range": "B1:B3", "header": false}"#),
];

/// B1:B3 = x, x, y (B2 repeats B1, for Remove Duplicates); a thread on B2 by `author`, with
/// `reply` when given; the app's rule set as web.rs sets it.
fn app(author: &str, reply: Option<&str>) -> SheetApp {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default());
    app.session.execute("file.new", json!({})).unwrap();
    for (c, v) in [("B1", "x"), ("B2", "x"), ("B3", "y")] {
        app.session.execute("cell.set", json!({ "cell": c, "input": v })).unwrap();
    }
    app.session
        .execute("review.newComment", json!({ "cell": "B2", "text": "Is 148 right?", "author": author, "date": "2026-12-20T09:12:00Z" }))
        .unwrap();
    if let Some(r) = reply {
        app.session.execute("review.replyComment", json!({ "cell": "B2", "text": "Yes", "author": r })).unwrap();
    }
    app.session.thread_rule = Some(thread_rule());
    app
}

fn commenter(app: &mut SheetApp) {
    app.session.read_only = true;
    app.session.comment_only = true;
}

fn thread(app: &SheetApp) -> Option<Comment> {
    app.session.active().unwrap().wb.active().unwrap().comments.get(&CellRef::new(1, 1)).cloned().filter(is_comment)
}

fn shown(app: &SheetApp) -> String {
    app.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default()
}

#[test]
fn an_editor_deletes_by_every_path_and_undo_brings_the_thread_back() {
    for (id, p) in PATHS {
        let mut a = app("Maya Lee (maya)", Some("Sam Ode (sam)"));
        let before = a.session.active().unwrap().wb.clone();
        a.run_or_alert(id, serde_json::from_str(p).unwrap());
        assert_eq!(shown(&a), "", "{id} {p}: no refusal");
        assert!(thread(&a).is_none_or(|c| c.author != "Maya Lee (maya)"), "{id} {p}: the thread went");
        a.run_or_alert("edit.undo", json!({}));
        assert_eq!(a.session.active().unwrap().wb, before, "{id} {p}: Undo");
    }
}

#[test]
fn a_commenter_cannot_delete_someone_elses_thread_by_any_path() {
    for (id, p) in PATHS {
        let mut a = app("Maya Lee (maya)", None);
        commenter(&mut a);
        let before = a.session.active().unwrap().wb.clone();
        let undo = a.session.active().unwrap().undo.len();
        a.run_or_alert(id, serde_json::from_str(p).unwrap());
        let said = shown(&a);
        assert!(!said.is_empty(), "{id} {p}: refused with a message");
        assert_eq!(a.session.active().unwrap().wb, before, "{id} {p}: nothing changed");
        assert_eq!(a.session.active().unwrap().undo.len(), undo, "{id} {p}: no step");
        // Delete Comment reaches the thread rule (the others stop at "view only" first).
        if id == "review.deleteComment" {
            assert!(said.contains("The comment in cell B2 on Sheet1 was kept.") && said.contains(OTHERS_DELETE), "{id} {p}: {said}");
        }
    }
}

#[test]
fn a_commenter_deletes_an_own_thread_until_someone_else_replies() {
    let me = crate::localstore::os_user_name();
    // Own, nobody else replied: deleted, and Undo brings it back.
    let mut a = app(&me, None);
    commenter(&mut a);
    let before = a.session.active().unwrap().wb.clone();
    a.run_or_alert("review.deleteComment", json!({ "cell": "B2" }));
    assert_eq!(shown(&a), "");
    assert!(thread(&a).is_none());
    a.run_or_alert("edit.undo", json!({}));
    assert_eq!(a.session.active().unwrap().wb, before);
    // Own, someone else replied: refused, the cell named.
    let mut a = app(&me, Some("Sam Ode (sam)"));
    commenter(&mut a);
    a.run_or_alert("review.deleteComment", json!({ "cell": "B2" }));
    let said = shown(&a);
    assert!(said.contains("cell B2 on Sheet1") && said.contains(REPLIED), "{said}");
    assert_eq!(thread(&a).unwrap().replies.len(), 1);
}

/// Card 400 (c): what other people write arrives in this tab as `sync::apply_cmd` applies it,
/// which leaves this tab's own Undo steps as they were. A commenter's Undo and Redo still work
/// afterwards, and touch only the commenter's own thread.
#[test]
fn a_commenters_undo_and_redo_keep_threads_that_arrived_since() {
    use starsheets_sync::{InputLocale, apply_cmd};
    let me = crate::localstore::os_user_name();
    let at = |a: &SheetApp, cell: &str| a.session.active().unwrap().wb.active().unwrap().comments.get(&CellRef::parse(cell).unwrap()).cloned();
    let arrives = |a: &mut SheetApp, cell: &str| {
        let sel = a.session.active().unwrap().selection.clone();
        let p = json!({ "cell": cell, "text": "From Sam", "author": "Sam Ode (sam)", "date": "2026-12-21T10:00:00Z" });
        apply_cmd(&mut a.session, 0, &sel, "review.newComment", &p, &InputLocale::current()).unwrap();
    };
    let mut a = app("Maya Lee (maya)", None);
    commenter(&mut a);
    a.run_or_alert("review.newComment", json!({ "cell": "D4", "text": "Mine", "author": me, "date": "2026-12-21T09:00:00Z" }));
    assert!(at(&a, "D4").is_some());
    arrives(&mut a, "E5");
    a.run_or_alert("edit.undo", json!({}));
    assert_eq!(shown(&a), "", "Undo is not refused");
    assert!(at(&a, "D4").is_none(), "the commenter's own thread is undone");
    assert!(at(&a, "E5").is_some() && thread(&a).is_some(), "Sam's and Maya's stay");
    arrives(&mut a, "F6");
    a.run_or_alert("edit.redo", json!({}));
    assert_eq!(shown(&a), "", "Redo is not refused");
    assert_eq!(at(&a, "D4").unwrap().text, "Mine");
    assert!(at(&a, "E5").is_some() && at(&a, "F6").is_some() && thread(&a).is_some());
}

/// The rule is the card's own: for each thread, `thread_rule` refuses exactly when the card's ⋮
/// menu leaves Delete out (the same `view_of` the card draws from).
#[test]
fn the_rule_matches_the_cards_delete() {
    use starbase_design::ui::comment_thread::menu_rows;
    let me = crate::localstore::os_user_name();
    for (author, reply) in [("Maya Lee (maya)", None), (me.as_str(), None), (me.as_str(), Some("Sam Ode (sam)")), ("Excel Person", None)] {
        let a = app(author, reply);
        let c = thread(&a).unwrap();
        let view = view_of(Some(&c), CellRef::new(1, 1), "Sheet1", false, true, &mine);
        for commenting in [false, true] {
            let role = role_of(false, commenting);
            let card_deletes = menu_rows(&view, role).iter().any(|r| r.0 == "Delete");
            let rule = a.session.thread_rule.as_ref().unwrap();
            assert_eq!(rule(&c, commenting).is_ok(), card_deletes, "{author} {reply:?} {role:?}");
        }
    }
}

#[test]
fn the_comment_role_follows_the_session() {
    assert_eq!(role_of(false, false), Role::Editor);
    assert_eq!(role_of(true, false), Role::Viewer);
    assert_eq!(role_of(true, true), Role::Commenter);
}
