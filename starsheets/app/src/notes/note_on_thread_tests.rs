//! Card 113 slice 2b: Insert › Note (and right-click › Insert note, Shift+F2) on a cell holding a
//! comment thread used to open an EMPTY note box there; clicking away then ran
//! `review.deleteComment` (an emptied note is deleted) and the thread went with its replies, and
//! typing a note wrote it over the thread. A cell keeps one comment: on a thread's cell the
//! request opens the thread's own reply box instead (comment actions, never note actions).
use super::*;
use gridcraft_engine::model::Comment;

fn app() -> SheetApp {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default());
    app.session.execute("file.new", json!({})).unwrap();
    app.session.execute("review.newComment", json!({ "cell": "B2", "text": "Is 148 right?", "author": "Maya Lee (maya)" })).unwrap();
    app.session.execute("review.replyComment", json!({ "cell": "B2", "text": "Yes", "author": "Sam Ode (sam)" })).unwrap();
    app.session.execute("review.newNote", json!({ "cell": "D2", "text": "a note", "author": "Ed" })).unwrap();
    app
}

fn on(app: &mut SheetApp, cell: &str) -> Notes {
    app.session.execute("selection.set", json!({ "range": cell })).unwrap();
    let ctx = egui::Context::default();
    ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), true));
    let mut notes = Notes::default();
    notes.intercept(app, &ctx);
    notes
}

fn thread(app: &SheetApp) -> Comment {
    app.session.active().unwrap().wb.active().unwrap().comments[&CellRef::new(1, 1)].clone()
}

#[test]
fn insert_note_on_a_thread_opens_its_reply_box_not_a_note() {
    let mut a = app();
    let before = thread(&a);
    // Positive controls: a note's cell opens its note with the text, an empty cell an empty box.
    let n = on(&mut a, "D2");
    assert_eq!(n.editing.as_ref().map(|e| e.2.as_str()), Some("a note"));
    let n = on(&mut a, "C5");
    assert_eq!(n.editing.as_ref().map(|e| e.2.as_str()), Some(""));
    // The thread's cell: no note box; the thread's reply box opens.
    let n = on(&mut a, "B2");
    assert!(n.editing.is_none(), "no note box on a thread's cell");
    assert!(n.comments.writing(), "the thread's reply box opens instead");
    assert_eq!(thread(&a), before);
}

/// An emptied note box deletes a note, never a thread that reached the cell meanwhile.
#[test]
fn an_emptied_note_box_never_deletes_a_thread() {
    let a = app();
    let sh = a.session.active().unwrap().wb.active().unwrap();
    assert!(emptied_note_deletes(sh.comments.get(&CellRef::new(1, 3))), "D2's note goes");
    assert!(!emptied_note_deletes(sh.comments.get(&CellRef::new(1, 1))), "B2's thread stays");
    assert!(!emptied_note_deletes(None));
}
