//! Card 545: every way out of an open note saves what was typed, exactly as Done does. When it can't be
//! saved the person stays or is asked, and the text is still there.

use egui_kittest::{Harness, kittest::Queryable};

use super::book::{Notebook, State};
use super::state::{Closing, Editor, ItemOp, Leave, Notes, Response, ShelfRow, Words};

const TYPED: &str = "words typed just now";

fn row(id: &str) -> ShelfRow {
    ShelfRow {
        id: id.into(),
        name: format!("{id}.notes"),
        count: Some(1),
        role: "owner".into(),
        owner: "me".into(),
        shared_with: 0,
        state: "ok".into(),
    }
}

/// Notebook f1 with note "a" open and `TYPED` in it, nothing sent yet.
fn typing() -> Notes {
    let mut book = Notebook::default();
    assert!(book.add("a", "Milk", "words", "t1"));
    let mut n = Notes { id: "f1".into(), version: "v1".into(), writable: true, book: Some(book), ..Notes::default() };
    n.shelf.rows = vec![row("f1"), row("f2")];
    type_into(&mut n, "a");
    n
}

fn type_into(n: &mut Notes, id: &str) {
    let mut e = Editor::of(n.book.as_ref().unwrap().get(id).unwrap());
    e.text = TYPED.into();
    n.editor = Some(e);
}

/// A save goes out now: the ids of the notes in it, and of those that hold the text.
fn sent(n: &mut Notes) -> (Vec<String>, Vec<String>) {
    assert_eq!(n.next_send(false), (None, true), "a save goes");
    let v: serde_json::Value = serde_json::from_slice(&n.begin_save().unwrap()).unwrap();
    (n.pending, n.error) = (true, None);
    let ids = |typed: bool| {
        let notes = v["notes"].as_array().unwrap().iter().filter(|x| !typed || x["text"] == TYPED);
        notes.map(|x| x["id"].as_str().unwrap().to_string()).collect()
    };
    (ids(false), ids(true))
}

/// The save carries the text in the note that was open, and no note more than there was.
fn sends_it(n: &mut Notes) {
    assert_eq!(sent(n), (vec!["a".to_string()], vec!["a".to_string()]));
}

/// The save carries the text in one note that is not "a"; `all`: how many notes there are.
fn sends_a_new_note(n: &mut Notes, all: usize) {
    let (ids, typed) = sent(n);
    assert_eq!((ids.len(), typed.len()), (all, 1), "{ids:?} {typed:?}");
    assert_ne!(typed[0], "a");
}

fn answer(n: &mut Notes, r: Response) {
    n.take_answers(vec![("f1".into(), r)]);
}

fn leave(n: &mut Notes, to: Leave) -> bool {
    let mut exit = Some(to);
    n.hold_leave(&mut exit).is_some() || exit.is_some()
}

/// Wherever the person goes: the note is closed as Done does, its save goes out, and only then they leave.
#[test]
fn notes_leave_every_way_out_saves_the_open_note_first() {
    for (name, to) in [("Back out of Notes", Leave::Drive), ("another notebook", Leave::Book("f2".into()))] {
        let mut n = typing();
        assert!(!leave(&mut n, to), "{name}: waits for the save");
        assert!(n.editor.is_none(), "{name}: closed, as Done does");
        sends_it(&mut n);
        assert!(n.hold_leave(&mut None).is_none(), "{name}: still waiting");
        answer(&mut n, Response::Saved("v2".into()));
        assert!(n.hold_leave(&mut None).is_some(), "{name}: saved, so it leaves");
    }
    // The list opens another notebook (one just made or put back).
    let mut n = typing();
    n.pending_open = Some(row("f2"));
    assert!(n.take_open().is_none(), "the list: waits for the save");
    sends_it(&mut n);
    assert!(n.take_open().is_none());
    answer(&mut n, Response::Saved("v2".into()));
    assert!(n.take_open().is_some(), "the list: saved, so it opens");
}

#[test]
fn notes_leave_a_refused_save_asks_and_keeps_the_text() {
    let mut n = typing();
    assert!(!leave(&mut n, Leave::Drive));
    sends_it(&mut n);
    answer(&mut n, Response::Failed("The server said 500.".into()));
    assert!(n.hold_leave(&mut None).is_none() && n.confirm_close.is_some(), "asked");
    assert_eq!(n.book.as_ref().unwrap().get("a").unwrap().text, TYPED, "on the page");
    assert!(n.unsaved_work());
    // A notebook chosen by the list is not opened over it.
    n.pending_open = Some(row("f2"));
    assert!(n.take_open().is_none() && n.pending_open.is_none(), "stays");
}

/// A note opened and typed in while an earlier leave waits for its save is not lost when the answer comes.
#[test]
fn notes_leave_typing_while_the_save_is_on_its_way_is_saved_too() {
    let mut n = typing();
    n.editor = None;
    n.dirty = true;
    assert!(!leave(&mut n, Leave::Drive));
    assert!(n.begin_save().is_some());
    n.pending = true;
    type_into(&mut n, "a");
    answer(&mut n, Response::Saved("v2".into()));
    assert!(n.hold_leave(&mut None).is_none(), "not yet: this typing is not saved");
    sends_it(&mut n);
    answer(&mut n, Response::Saved("v3".into()));
    assert!(n.hold_leave(&mut None).is_some());
}

/// Words in the Take-a-note box become a note, as Add note does.
#[test]
fn notes_leave_the_take_a_note_box_is_added_first() {
    let mut n = typing();
    n.editor = None;
    super::box_tests::type_box(&mut n, TYPED);
    assert!(!leave(&mut n, Leave::Drive));
    assert!(super::box_tests::box_says(&n).is_none());
    sends_a_new_note(&mut n, 2);
}

/// Nothing typed: leaving is at once and nothing is saved.
#[test]
fn notes_leave_a_note_only_opened_leaves_at_once() {
    let mut n = typing();
    n.editor = Some(Editor::of(n.book.as_ref().unwrap().get("a").unwrap()));
    assert!(leave(&mut n, Leave::Drive));
    assert_eq!(n.next_send(false), (None, false));
}

fn press_done(n: Notes) -> Notes {
    let mut h = Harness::builder().with_size(egui::vec2(700.0, 700.0)).build_ui_state(|ui, n: &mut Notes| n.edit_ui(ui.ctx()), n);
    h.run_steps(2);
    h.get_by_label("Done").click();
    h.run_steps(2);
    h.into_state()
}

/// The notebook's folder is being moved: nothing can be saved, so the note stays open with its text.
#[test]
fn notes_leave_a_notebook_being_moved_keeps_the_note_open() {
    let mut n = typing();
    n.moving.set(true);
    let mut n = press_done(n);
    assert_eq!(n.editor.as_ref().map(|e| e.text.as_str()), Some(TYPED), "Done keeps it open");
    assert!(n.said.is_some(), "and says why");
    assert!(!leave(&mut n, Leave::Drive) && n.confirm_close.is_some(), "leaving asks");
    assert!(n.editor.is_some());
    n.confirm_close = None;
    n.pending_open = Some(row("f2"));
    assert!(n.take_open().is_none() && n.pending_open.is_none() && n.editor.is_some(), "no other notebook over it");
    // The move is over: Done saves it.
    n.moving.set(false);
    let mut n = press_done(n);
    assert!(n.editor.is_none());
    sends_it(&mut n);
}

/// Somebody else deleted the note meanwhile (gone, or in the Bin): what was typed becomes a new note.
#[test]
fn notes_leave_a_note_removed_meanwhile_is_kept_as_a_new_one() {
    for gone in [true, false] {
        for done in [true, false] {
            let mut n = typing();
            let book = n.book.as_mut().unwrap();
            if gone {
                book.notes.clear()
            } else {
                assert!(book.bin("a", "t2"))
            }
            if done {
                n = press_done(n);
            } else {
                assert!(!leave(&mut n, Leave::Drive));
            }
            assert!(n.editor.is_none());
            let said = n.said.clone().unwrap();
            assert!(said.contains("If saving it fails, copy it"), "true before the server answered, after it saved and after it refused: {said}");
            let new: Vec<_> = n.book.as_ref().unwrap().notes.iter().filter(|x| x.id != "a").collect();
            assert_eq!(new.iter().map(|x| (x.title.as_str(), x.text.as_str(), x.state)).collect::<Vec<_>>(), [("Milk", TYPED, State::Active)]);
            sends_a_new_note(&mut n, if gone { 1 } else { 2 });
        }
        // Nothing typed: no new note, nothing to say or save.
        let mut n = typing();
        n.editor = Some(Editor::of(n.book.as_ref().unwrap().get("a").unwrap()));
        let book = n.book.as_mut().unwrap();
        if gone {
            book.notes.clear()
        } else {
            assert!(book.bin("a", "t2"))
        }
        assert!(!n.unsaved_work());
        let n = press_done(n);
        assert!(n.editor.is_none() && !n.dirty && n.said.is_none());
        assert!(n.book.as_ref().unwrap().notes.iter().all(|x| x.id == "a"));
    }
}

/// Back or Forward: while something typed is not on the server, nothing else follows the address.
#[test]
fn notes_leave_back_holds_the_address_until_the_text_is_saved() {
    let mut n = typing();
    assert!(!n.hold_address(false, true), "no Back pressed");
    assert!(n.hold_address(true, false), "Back: held");
    let mut exit = n.leave.take();
    assert!(matches!(exit, Some(Leave::Address)));
    assert!(n.hold_leave(&mut exit).is_none() && exit.is_none());
    sends_it(&mut n);
    assert!(n.hold_address(false, false) && n.hold_address(true, false), "held while the save is out, a second Back too");
    answer(&mut n, Response::Saved("v2".into()));
    assert!(matches!(n.hold_leave(&mut None), Some(Leave::Address)), "saved: goes where the address says");
    assert!(!n.hold_address(true, false), "and nothing is held any more");
    // Nothing typed: never held.
    n.editor = Some(Editor::of(n.book.as_ref().unwrap().get("a").unwrap()));
    assert!(!n.hold_address(true, false));
}

/// Forward again before the save is through: the person is back, and stays. The same while being asked.
#[test]
fn notes_leave_forward_again_stays() {
    for refused in [false, true] {
        let mut n = typing();
        assert!(n.hold_address(true, false));
        let mut exit = n.leave.take();
        assert!(n.hold_leave(&mut exit).is_none());
        sends_it(&mut n);
        if refused {
            answer(&mut n, Response::Failed("The server said 500.".into()));
            assert!(n.hold_leave(&mut None).is_none() && n.confirm_close.is_some());
        }
        assert!(!n.hold_address(true, true), "the address is right again");
        assert!(n.leave_after_save.is_none() && n.confirm_close.is_none());
        answer(&mut n, Response::Saved("v2".into()));
        assert!(n.hold_leave(&mut None).is_none(), "stays");
    }
}

/// A full notebook takes no new note: the words stay where they were typed, and leaving asks.
#[test]
fn notes_leave_a_full_notebook_keeps_the_words() {
    let full = || {
        let mut n = typing();
        let book = n.book.as_mut().unwrap();
        while book.notes.len() < super::book::MAX_NOTES {
            let id = format!("x{}", book.notes.len());
            assert!(book.add(&id, "x", "", "t1"));
        }
        n
    };
    let mut n = full();
    n.editor = None;
    super::box_tests::type_box(&mut n, TYPED);
    assert!(!leave(&mut n, Leave::Drive) && n.confirm_close.is_some());
    assert_eq!(super::box_tests::box_says(&n).as_deref(), Some(TYPED));
    let mut n = full();
    assert!(n.book.as_mut().unwrap().bin("a", "t2"));
    assert!(!leave(&mut n, Leave::Drive) && n.confirm_close.is_some());
    assert_eq!(n.editor.as_ref().map(|e| e.text.as_str()), Some(TYPED));
}

fn op(n: &mut Notes, status: u16, v: serde_json::Value) {
    n.take_answers(vec![("f1".into(), Response::Reply("item", status, v))]);
}

/// Delete, Undo, open the note again and type: the answer to the delete doesn't put the note in the Bin here again (card 680),
/// and the text goes into that note, not into a second one. Done, and leaving.
#[test]
fn notes_leave_a_note_being_put_back_is_the_same_note() {
    for done in [true, false] {
        let mut n = typing();
        n.editor = None;
        assert!(n.book.as_mut().unwrap().bin("a", "t2"));
        n.queue_op("a", "bin");
        assert_eq!(n.next_op().map(|o| o.what), Some("bin"));
        assert!(n.book.as_mut().unwrap().restore("a", "t3"));
        n.queue_op("a", "restore");
        type_into(&mut n, "a");
        op(&mut n, 200, serde_json::json!({ "was": "v1", "etag": "v2", "note": { "id": "a", "state": "binned", "binned": "t2" } }));
        assert_eq!(n.next_op(), Some(ItemOp { note: "a".into(), what: "restore", binned: Some("t2".into()), words: Words::Saved }));
        assert_eq!(n.book.as_ref().unwrap().get("a").unwrap().state, State::Active, "the Undo is the last thing done with it");
        if done {
            n = press_done(n);
        } else {
            assert!(!leave(&mut n, Leave::Drive));
        }
        assert!(n.editor.is_none() && n.said.is_none());
        op(&mut n, 200, serde_json::json!({ "was": "v2", "etag": "v3", "note": { "id": "a", "state": "active" } }));
        assert_eq!(n.book.as_ref().unwrap().get("a").unwrap().state, State::Active);
        sends_it(&mut n);
    }
}

/// Back waits for the save and the person clicks another notebook: the click counts, the address is put back
/// (`address_back`) and Back is over. Also when both come in the same frame, or Back came after a refused save.
#[test]
fn notes_leave_a_click_while_back_waits_puts_the_address_back() {
    let clicked = |n: &mut Notes| {
        let mut exit = Some(Leave::Book("f2".into()));
        assert!(n.hold_leave(&mut exit).is_none() && exit.is_none());
        assert!(std::mem::take(&mut n.address_back), "the address is put back");
        assert!(!n.hold_address(false, true), "Back waits no more");
    };
    // The save is on its way.
    let mut n = typing();
    assert!(n.hold_address(true, false));
    assert!(n.hold_leave(&mut None).is_none());
    assert!(!n.address_back && matches!(n.leave_after_save, Some(Leave::Address)), "Back alone leaves the address");
    sends_it(&mut n);
    clicked(&mut n);
    answer(&mut n, Response::Saved("v2".into()));
    assert!(matches!(n.hold_leave(&mut None), Some(Leave::Book(id)) if id == "f2"));
    assert!(!n.address_back);
    // Both in one frame.
    let mut n = typing();
    assert!(n.hold_address(true, false));
    clicked(&mut n);
    assert!(matches!(n.leave_after_save, Some(Leave::Book(_))) && n.leave.is_none());
    // While being asked.
    let mut n = typing();
    n.confirm_close = Some(Leave::Address);
    clicked(&mut n);
    // A click alone: nothing to put back.
    let mut n = typing();
    assert!(!leave(&mut n, Leave::Drive) && !n.address_back);
}

/// A delete that could not be sent waits for "Try again". Leaving asks, also after something else (a rename that
/// worked) took the error away; it never waits for an answer that can't come.
#[test]
fn notes_leave_a_held_delete_asks_even_without_an_error() {
    let held = || {
        let mut n = typing();
        n.editor = None;
        n.queue_op("a", "bin");
        n
    };
    let fail = |n: &mut Notes| {
        assert!(n.next_op().is_some());
        op(n, 0, serde_json::Value::Null);
        n.waiting = None;
        assert!(n.op_held);
    };
    let mut n = held();
    fail(&mut n);
    assert!(!leave(&mut n, Leave::Drive) && n.confirm_close.is_some() && n.leave_after_save.is_none(), "asked at once");
    let mut n = held();
    assert!(!leave(&mut n, Leave::Drive) && n.leave_after_save.is_some());
    fail(&mut n);
    assert!(n.hold_leave(&mut None).is_none() && n.confirm_close.is_some(), "asked when it fails while leaving");
    let mut n = held();
    fail(&mut n);
    n.pending_open = Some(row("f2"));
    assert!(n.take_open().is_none() && n.pending_open.is_none(), "no other notebook over it, now or later");
}

/// Note "a" deleted while the server can't be reached, then brought back with Undo: both ops wait for "Try again".
fn undone_offline() -> Notes {
    let mut n = typing();
    n.editor = None;
    assert!(n.book.as_mut().unwrap().bin("a", "t2"));
    n.queue_op("a", "bin");
    n.dirty = true;
    assert_eq!(n.next_send(false).0.map(|o| o.what), Some("bin"));
    op(&mut n, 0, serde_json::Value::Null);
    undo(&mut n);
    assert!(n.op_held && n.problem().is_some());
    n
}

fn undo(n: &mut Notes) {
    assert!(n.book.as_mut().unwrap().restore("a", "t3"));
    n.queue_op("a", "restore");
}

fn gone() -> serde_json::Value {
    serde_json::json!({ "error": "That note was deleted for good.", "gone": "note" })
}

/// "Try again" was clicked, once: the op that goes out.
fn try_again(n: &mut Notes) -> Option<&'static str> {
    let (op, save) = n.next_send(true);
    assert!(!save, "the ops first");
    op.map(|o| o.what)
}

/// Card 576: the server doesn't have the note any more, so the delete is answered "gone" while the
/// Undo waits behind it. The note stays, and the same "Try again" saves it. Also typed in since, and still open.
#[test]
fn notes_kept_a_delete_answered_gone_keeps_the_note_that_was_undone() {
    for case in ["not typed in", "typed, Done", "still open"] {
        let mut n = undone_offline();
        if case != "not typed in" {
            type_into(&mut n, "a");
        }
        if case == "typed, Done" {
            n = press_done(n);
        }
        assert_eq!(try_again(&mut n), Some("bin"), "{case}");
        op(&mut n, 404, gone());
        let a = n.book.as_ref().unwrap().get("a").unwrap_or_else(|| panic!("{case}: the note went"));
        assert_eq!(a.state, State::Active, "{case}");
        assert!(n.ops.is_empty() && n.said.is_none(), "{case}: nothing was deleted: {:?} {:?}", n.ops, n.said);
        if case == "still open" {
            n = press_done(n);
        }
        if case == "not typed in" {
            let (ids, _) = sent(&mut n);
            assert_eq!(ids, ["a"]);
        } else {
            sends_it(&mut n);
        }
    }
    // Deleted once more after the Undo: the person's last word was the delete.
    let mut n = undone_offline();
    assert!(n.book.as_mut().unwrap().bin("a", "t4"));
    n.queue_op("a", "bin");
    assert_eq!(try_again(&mut n), Some("bin"));
    op(&mut n, 404, gone());
    // It stays in the Bin here, with whatever was typed in it, and that delete still waits for the save.
    assert_eq!(n.book.as_ref().unwrap().get("a").unwrap().state, State::Binned);
    assert!(n.ops.iter().map(|o| (o.what, o.words)).eq([("restore", Words::Saved), ("bin", Words::Unsaved)]) && n.said.is_none());
}

/// Note "a" (from the Archive if `archived`) deleted on the server, its Undo held: "Try again" sends the restore.
fn restore_held(archived: bool) -> Notes {
    let mut n = typing();
    n.editor = None;
    assert!(!archived || n.book.as_mut().unwrap().archive("a", "t1"));
    assert!(n.book.as_mut().unwrap().bin("a", "t2"));
    n.queue_op("a", "bin");
    assert!(n.next_op().is_some());
    undo(&mut n);
    let from = if archived { "archived" } else { "active" };
    op(&mut n, 200, serde_json::json!({ "was": "v1", "etag": "v2", "note": { "id": "a", "state": "binned", "binned": "t2", "from_state": from } }));
    assert_eq!(n.next_op().map(|o| o.what), Some("restore"));
    op(&mut n, 0, serde_json::Value::Null);
    n
}

/// Card 576: the restore is answered "gone" (deleted for good by somebody else) after the person typed in the note:
/// it stays, where it was before the delete, and the next save carries it.
#[test]
fn notes_kept_a_restore_answered_gone_keeps_what_was_typed() {
    for archived in [false, true] {
        let mut n = restore_held(archived);
        type_into(&mut n, "a");
        let mut n = press_done(n);
        assert_eq!(try_again(&mut n), Some("restore"));
        op(&mut n, 404, gone());
        let a = n.book.as_ref().unwrap().get("a").expect("the note stays");
        assert_eq!((a.text.as_str(), a.state), (TYPED, if archived { State::Archived } else { State::Active }));
        assert!(!a.extra.contains_key("binned") && !a.extra.contains_key("from_state"), "{a:?}");
        let words =
            "This note couldn't be restored from the Bin, but your version is still here. If saving it fails, copy it before you reload the page.";
        assert_eq!(n.said.as_deref(), Some(words), "not the server's words: the note is not gone here");
        sends_it(&mut n);
    }
    // Nothing typed: it goes, and that is said.
    let mut n = restore_held(false);
    assert_eq!(try_again(&mut n), Some("restore"));
    op(&mut n, 404, gone());
    assert!(n.book.as_ref().unwrap().get("a").is_none());
    assert_eq!(n.said.as_deref(), Some("That note was deleted for good."));
}

/// Card 576: the same with the words still in the open note: Done makes them a new note, and it is saved without a
/// second "Try again".
#[test]
fn notes_kept_a_restore_answered_gone_while_the_note_is_open() {
    let mut n = restore_held(false);
    type_into(&mut n, "a");
    assert_eq!(try_again(&mut n), Some("restore"));
    op(&mut n, 404, gone());
    assert_eq!(n.editor.as_ref().map(|e| e.text.as_str()), Some(TYPED), "still open");
    assert!(n.unsaved_work());
    let mut n = press_done(n);
    sends_a_new_note(&mut n, 1);
}

/// Card 576: Undo, Delete and Undo again: the answer to the first Undo doesn't forget what the second one restored,
/// so words typed since are still noticed.
#[test]
fn notes_kept_the_second_undo_still_knows_what_it_restored() {
    let mut n = restore_held(false);
    assert_eq!(try_again(&mut n), Some("restore"));
    // The first Undo is still out, and the note stands here as that left it.
    assert!(n.book.as_mut().unwrap().bin("a", "t4"));
    n.queue_op("a", "bin");
    undo(&mut n);
    type_into(&mut n, "a");
    let mut n = press_done(n);
    op(&mut n, 200, serde_json::json!({ "was": "v2", "etag": "v3", "note": { "id": "a", "state": "active" } }));
    assert_eq!(n.next_op().map(|o| o.what), Some("bin"));
    op(&mut n, 200, serde_json::json!({ "was": "v3", "etag": "v4", "note": { "id": "a", "state": "binned", "binned": "t4" } }));
    assert_eq!(n.next_op().map(|o| o.what), Some("restore"));
    op(&mut n, 404, gone());
    assert_eq!(n.book.as_ref().unwrap().get("a").map(|a| a.text.as_str()), Some(TYPED));
}

/// Card 576: the restore meets another refusal after typing and Done. 409, deleted again: the words are a new note, which
/// is saved. 500: held; one "Try again" sends all.
#[test]
fn notes_kept_a_restore_refused_after_typing() {
    let mut n = restore_held(false);
    type_into(&mut n, "a");
    let mut n = press_done(n);
    assert_eq!(try_again(&mut n), Some("restore"));
    op(&mut n, 409, deleted_again());
    assert!(n.book.as_ref().unwrap().notes.iter().any(|x| x.text == TYPED && x.state == State::Active));
    assert_eq!(n.said.as_deref(), Some("That note was deleted again somewhere else. What you typed is in a new note."));
    assert!(n.problem().is_none());
    sends_a_new_note(&mut n, 2);
    let mut n = restore_held(false);
    type_into(&mut n, "a");
    let mut n = press_done(n);
    assert_eq!(try_again(&mut n), Some("restore"));
    op(&mut n, 500, serde_json::json!({ "error": "The server's disk is full." }));
    assert_eq!(try_again(&mut n), Some("restore"));
    op(&mut n, 200, serde_json::json!({ "was": "v2", "etag": "v3", "note": { "id": "a", "state": "active" } }));
    sends_it(&mut n);
}

fn deleted_again() -> serde_json::Value {
    serde_json::json!({ "error": "Deleted again.", "note": { "id": "a", "state": "binned", "binned": "t9" } })
}

/// Card 419: the first restore did it and only its answer got lost: nothing is refused, and what was typed is saved.
#[test]
fn notes_kept_a_restore_the_server_did_already_is_no_refusal() {
    let mut n = restore_held(false);
    type_into(&mut n, "a");
    let mut n = press_done(n);
    assert_eq!(try_again(&mut n), Some("restore"));
    op(&mut n, 409, serde_json::json!({ "error": "That isn't in the Bin any more." }));
    assert!(n.problem().is_none() && n.said.is_none() && n.restored_as.is_empty());
    assert!(!n.book.as_ref().unwrap().get("a").unwrap().extra.contains_key("binned"));
    sends_it(&mut n);
}

fn renamed(n: &mut Notes) {
    n.take_answers(vec![("f1".into(), Response::Reply("rename", 200, serde_json::json!({ "name": "New name" })))]);
    assert!(n.error.is_none(), "the rename took the error away");
}

fn body(n: Notes) -> Harness<'static, Notes> {
    let mut h = Harness::builder().with_size(egui::vec2(900.0, 700.0)).build_ui_state(
        |ui, n: &mut Notes| {
            n.body(ui, &[], true, false);
        },
        n,
    );
    h.run_steps(3);
    h
}

/// Card 576: a delete is held, then a rename works and takes the error away. The bar with "Try again" stays, also
/// after typing, and one click sends the delete and then what was typed.
#[test]
fn notes_kept_a_held_delete_keeps_its_bar_and_one_try_again_sends_everything() {
    let mut n = typing();
    n.editor = None;
    assert!(n.book.as_mut().unwrap().add("b", "Eggs", "", "t1") && n.book.as_mut().unwrap().bin("b", "t2"));
    n.queue_op("b", "bin");
    assert!(n.next_op().is_some());
    op(&mut n, 0, serde_json::Value::Null);
    renamed(&mut n);
    type_into(&mut n, "a");
    let mut n = press_done(n);
    assert_eq!(n.next_send(false), (None, false), "nothing goes by itself");
    let mut h = body(n);
    h.get_by_label("Try again").click();
    h.run_steps(2);
    let mut n = h.into_state();
    assert!(std::mem::take(&mut n.retry));
    assert_eq!(try_again(&mut n), Some("bin"));
    op(&mut n, 200, serde_json::json!({ "was": "v1", "etag": "v2", "note": { "id": "b", "state": "binned" } }));
    let (ids, typed) = sent(&mut n);
    assert_eq!((ids.len(), typed), (2, vec!["a".to_string()]));
    // All sent: no bar.
    n.pending = false;
    n.dirty = false;
    assert!(body(n).query_by_label("Try again").is_none());
}

/// Card 576: a delete is held (or its answer is still on its way) and the whole notebook is deleted: nothing of it
/// waits any more, so no bar shows and the next notebook opens.
#[test]
fn notes_kept_deleting_the_notebook_ends_what_was_held() {
    for held in [true, false] {
        let mut n = restore_held(false);
        if !held {
            assert_eq!(try_again(&mut n), Some("restore"), "out, not answered");
        }
        n.take_answers(vec![("f1".into(), Response::Reply("delete", 200, serde_json::json!({ "bin": "f1" })))]);
        assert!(n.book.is_none() && n.restored_as.is_empty());
        assert!(n.problem().is_none() && !n.unsent(), "{:?}", n.problem());
        n.pending_open = Some(row("f2"));
        assert!(n.take_open().is_some(), "the next notebook opens");
    }
}

/// Card 576: what was typed can't be saved and a rename took the error away: leaving asks, it doesn't wait for a save
/// that never goes. After a restore that met a delete (409) the words are saved as a new note: leaving waits for that.
#[test]
fn notes_kept_leaving_asks_while_the_changes_cannot_be_saved() {
    for status in [409, 500] {
        let mut n = restore_held(false);
        type_into(&mut n, "a");
        let mut n = press_done(n);
        assert_eq!(try_again(&mut n), Some("restore"));
        op(&mut n, status, deleted_again());
        renamed(&mut n);
        assert!(!leave(&mut n, Leave::Drive));
        assert_eq!((n.confirm_close.is_some(), n.leave_after_save.is_some()), (status == 500, status == 409), "{status}");
    }
}

/// Typed in the open note, then its own "Delete": the words go to the Bin with it, and Undo has them.
#[test]
fn notes_typed_then_deleted_in_the_open_note_keeps_the_words() {
    let press_delete = |n: Notes| {
        let mut h = Harness::builder().with_size(egui::vec2(700.0, 700.0)).build_ui_state(|ui, n: &mut Notes| n.edit_ui(ui.ctx()), n);
        h.run_steps(2);
        h.get_by_label("Delete").click();
        h.run_steps(2);
        h.into_state()
    };
    let mut n = press_delete(typing());
    let a = n.book.as_ref().unwrap().get("a").unwrap();
    assert_eq!((a.text.as_str(), a.state), (TYPED, State::Binned));
    assert_eq!(n.undo.as_deref(), Some("a"));
    sends_it(&mut n);
    // Nothing typed: deleted at once.
    let mut n = typing();
    n.editor = Some(Editor::of(n.book.as_ref().unwrap().get("a").unwrap()));
    let mut n = press_delete(n);
    assert_eq!(n.next_send(false).0.map(|o| o.what), Some("bin"));
    // Emptied of all its words: it goes as it was.
    let mut n = typing();
    let e = n.editor.as_mut().unwrap();
    (e.title, e.text) = (String::new(), String::new());
    let n = press_delete(n);
    let a = n.book.as_ref().unwrap().get("a").unwrap();
    assert_eq!((a.title.as_str(), a.text.as_str(), a.state), ("Milk", "words", State::Binned));
}

/// "Move to bin" on the wall while something typed isn't saved: the save goes first. Nothing unsaved: at once.
#[test]
fn notes_typed_then_deleted_on_the_wall_saves_first() {
    for typed in [false, true] {
        let mut n = typing();
        n.editor = None;
        // The Archive has the button on the card.
        n.view = super::book::View::Archive;
        assert!(n.book.as_mut().unwrap().archive("a", "t1"));
        if typed {
            n.book.as_mut().unwrap().notes[0].text = TYPED.into();
            n.dirty = true;
        }
        let mut h = body(n);
        h.get_by_label("Move to bin").click();
        h.run_steps(2);
        let mut n = h.into_state();
        assert_eq!(n.book.as_ref().unwrap().get("a").unwrap().state, State::Binned, "gone from the wall at once");
        if typed {
            sends_it(&mut n);
        } else {
            assert_eq!(n.next_send(false).0.map(|o| o.what), Some("bin"));
        }
    }
}

/// "Delete" in an open note that is gone already (another tab, another person): the words typed there go to the Bin.
#[test]
fn delete_in_an_open_note_that_is_gone_keeps_the_words() {
    for forgotten in [false, true] {
        let mut n = typing();
        let book = n.book.as_mut().unwrap();
        if forgotten {
            book.notes.clear();
        } else {
            assert!(book.bin("a", "t2"));
        }
        assert!(n.close_note(Closing::Delete) && n.editor.is_none());
        let kept = n.book.as_ref().unwrap().notes.iter().find(|x| x.text == TYPED).expect("the words are kept");
        assert_eq!(kept.state, State::Binned);
        assert_eq!((n.undo.as_ref(), n.said.as_ref()), (Some(&kept.id), None), "with its Undo");
        assert!(n.ops.iter().any(|o| o.note == kept.id && o.what == "bin" && o.words == Words::Unsaved));
        sends_a_new_note(&mut n, if forgotten { 1 } else { 2 });
        // Nothing typed: nothing to keep.
        let mut n = typing();
        n.editor.as_mut().unwrap().text = "words".into();
        n.book.as_mut().unwrap().notes.clear();
        assert!(n.close_note(Closing::Delete) && n.book.as_ref().unwrap().notes.is_empty() && !n.unsent());
    }
}

/// A delete that waits for a refused save isn't called done; once the save goes through, it is.
#[test]
fn a_delete_that_waits_for_a_refused_save_says_so() {
    // A notebook this page can't read can't be put together with its own.
    let theirs = br#"{"format":2,"notes":[]}"#.to_vec();
    for refusal in [Response::Failed("The disk is full.".into()), Response::Newer(theirs, "v2".into())] {
        let mut n = typing();
        assert!(n.close_note(Closing::Delete));
        sends_it(&mut n);
        answer(&mut n, refusal);
        let mut h = body(n);
        h.run_steps(3);
        assert!(h.query_by_label("Note moved to the bin.").is_none());
        assert!(h.query_by_label("The note goes to the bin once your changes are saved.").is_some());
        assert!(h.query_by_label("The note you deleted isn't in the bin yet: it goes there once your changes are saved.").is_some());
        h.state_mut().retry = true;
        assert!(h.state_mut().sends_now(0.0).1.is_some());
        answer(h.state_mut(), Response::Saved("v3".into()));
        h.run_steps(3);
        assert!(h.query_by_label("Note moved to the bin.").is_some());
        assert!(h.query_by_label("The note goes to the bin once your changes are saved.").is_none());
    }
}
