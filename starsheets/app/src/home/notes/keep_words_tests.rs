//! Card 680: orders of delete, undo, restore and refused saves after which words that were typed are on no page and not on
//! the server. Each of these must fail until its repair is in.

use egui_kittest::{Harness, kittest::Queryable};

use super::book::State;
use super::state::{CHANGED_ELSEWHERE, Notes, Response};
use super::unsaved_tests::{Server, answer, delete, page, settle, type_in, undo};

/// The server's words while the whole notebook is in the Bin or not shared any more: for a save and for a note's own ops.
const NOT_YOURS: &str = "That notebook isn't available to you";

fn refuse_op(n: &mut Notes, status: u16, words: &str) {
    answer(n, Response::Reply("item", status, serde_json::json!({ "error": words })));
}

/// Note "b" is in the Bin with its words; its Undo is on its way.
fn undo_is_out() -> (Notes, Server) {
    let (mut n, mut s) = page();
    type_in(&mut n, "b", "a dozen");
    settle(&mut n, &mut s);
    delete(&mut n, "b");
    settle(&mut n, &mut s);
    assert!(s.binned("b"));
    undo(&mut n, "b");
    n.dirty = true;
    assert_eq!(n.sends_now(5000.0).0.map(|op| op.what), Some("restore"));
    (n, s)
}

/// The notebook was deleted in another tab, and is brought back there: "Try again" here.
fn back_again(n: &mut Notes, s: &mut Server) {
    n.retry = true;
    settle(n, s);
    type_in(n, "a", "typed after");
    settle(n, s);
}

/// A note is restored while its notebook is in the Bin: "not here" is about the notebook, not about the note.
#[test]
fn notes_keep_words_of_a_note_restored_while_its_notebook_is_deleted() {
    let (mut n, mut s) = undo_is_out();
    refuse_op(&mut n, 404, NOT_YOURS);
    back_again(&mut n, &mut s);
    let kept = s.notes().iter().any(|x| x["text"] == "a dozen");
    assert!(kept, "the words are on the server, in the Bin or out of it: {:?}", s.notes());
}

/// The same, with words typed in the note before the answer came.
#[test]
fn notes_keep_words_typed_in_a_note_restored_while_its_notebook_is_deleted() {
    let (mut n, mut s) = undo_is_out();
    type_in(&mut n, "b", "a dozen, brown");
    refuse_op(&mut n, 404, NOT_YOURS);
    back_again(&mut n, &mut s);
    let kept = s.notes().iter().any(|x| x["text"] == "a dozen, brown");
    assert!(kept || n.unsaved_work(), "on the server, or still said to be unsaved: {:?}", s.notes());
}

/// An Undo before the delete is answered: the answer mustn't put the note among those that "Empty bin" deletes.
#[test]
fn notes_keep_words_of_an_undone_note_when_the_bin_is_emptied() {
    let (mut n, mut s) = page();
    delete(&mut n, "b");
    let op = n.sends_now(0.0).0.unwrap();
    undo(&mut n, "b");
    type_in(&mut n, "b", "a dozen");
    let done = s.op(&op);
    answer(&mut n, done);
    // What "Empty bin" and its question do with the notes that the Bin shows now.
    let shown: Vec<String> = n.book.as_ref().unwrap().notes.iter().filter(|x| x.state == State::Binned).map(|x| x.id.clone()).collect();
    for id in shown {
        n.queue_op(&id, "forget");
        n.book.as_mut().unwrap().delete_forever(&id);
        n.dirty = true;
    }
    settle(&mut n, &mut s);
    type_in(&mut n, "a", "typed after");
    settle(&mut n, &mut s);
    assert!(s.notes().iter().any(|x| x["text"] == "a dozen"), "{:?}", s.notes());
}

/// A refused delete or restore of one note doesn't keep the words of the others from being saved.
#[test]
fn notes_keep_words_typed_after_a_refused_delete_or_restore() {
    for what in ["bin", "restore"] {
        let (mut n, mut s) = page();
        delete(&mut n, "b");
        if what == "restore" {
            settle(&mut n, &mut s);
            undo(&mut n, "b");
        }
        assert_eq!(n.sends_now(5000.0).0.map(|op| op.what), Some(what));
        refuse_op(&mut n, 500, "That couldn't be saved. Nothing has been changed; try again.");
        type_in(&mut n, "a", "typed after");
        settle(&mut n, &mut s);
        assert_eq!(s.text("a").as_deref(), Some("typed after"), "after a refused {what}");
        assert!(n.problem().is_some(), "and the refusal is still said");
    }
}

/// A save that can never go through: beside "Try again" there is a way to keep the words.
#[test]
fn notes_keep_words_offers_a_copy_when_the_save_can_never_succeed() {
    for refusal in [
        Response::NotHere(NOT_YOURS.into()),
        Response::NotHere("You can only view this notebook.".into()),
        Response::Failed("That notebook is too big to save (25 MB at most).".into()),
        Response::Failed(CHANGED_ELSEWHERE.into()),
    ] {
        let (mut n, _) = page();
        type_in(&mut n, "a", "typed");
        assert!(n.sends_now(0.0).1.is_some());
        answer(&mut n, refusal);
        let said = n.problem().unwrap().to_string();
        let mut h = Harness::builder().with_size(egui::vec2(900.0, 700.0)).build_ui_state(
            |ui, n: &mut Notes| {
                n.body(ui, &[], true, false);
            },
            n,
        );
        h.run_steps(3);
        assert!(h.query_by_label("Try again").is_some(), "{said}");
        assert!(h.query_by_label("Save my text as a copy").is_some(), "no way to keep the words: {said}");
    }
}
