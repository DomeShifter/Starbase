//! Card 424: the browser asks before a tab with unsaved notes closes, and a save refused because
//! somebody else signed in waits for "Try again" with the typing kept.

use super::book::Notebook;
use super::state::{Editor, Notes, Response};

const OTHER: &str = "You're signed in as Ben now. This page belongs to Ann: sign in as Ann to save it.";

fn open() -> Notes {
    let mut book = Notebook::default();
    assert!(book.add("a", "Milk", "words", "t1"));
    Notes { id: "f1".into(), version: "v1".into(), writable: true, book: Some(book), ..Notes::default() }
}

/// What typing in the open note and Done do to the notebook.
fn edit(n: &mut Notes) {
    n.book.as_mut().unwrap().notes[0].text = "more words".into();
    n.dirty = true;
}

#[test]
fn notes_unsaved_asks_while_anything_typed_is_not_on_the_server() {
    let mut n = open();
    assert!(!n.unsaved_work(), "nothing typed");
    n.draft_text = "  ".into();
    assert!(!n.unsaved_work(), "an empty box");
    n.draft_text = "eggs".into();
    assert!(n.unsaved_work(), "words in the Take-a-note box");
    n.draft_text.clear();
    n.draft_title = "Shop".into();
    assert!(n.unsaved_work(), "a title in the box");
    n.draft_title.clear();
    let note = n.book.as_ref().unwrap().get("a").cloned().unwrap();
    n.editor = Some(Editor::of(&note));
    assert!(!n.unsaved_work(), "a note only opened");
    for field in 0..4 {
        let mut e = Editor::of(&note);
        match field {
            0 => e.title.push('!'),
            1 => e.text.push('!'),
            2 => e.new_item = "row".into(),
            _ => e.new_label = "home".into(),
        }
        n.editor = Some(e);
        assert!(n.unsaved_work(), "typed in the open note ({field})");
    }
    n.writable = false;
    assert!(!n.unsaved_work(), "a viewer's note can't be changed");
    n.writable = true;
    n.editor = None;
    n.queue_op("a", "bin");
    assert!(n.unsaved_work(), "a delete not sent yet");
}

/// `n` with an edit whose save was refused (`answer`).
fn refused(answer: Response) -> Notes {
    let mut n = open();
    edit(&mut n);
    assert_eq!(n.next_send(false), (None, true));
    assert!(n.begin_save().is_some());
    n.pending = true;
    assert!(n.unsaved_work(), "a save on its way (or never answered)");
    n.take_answers(vec![("f1".into(), answer)]);
    assert!(n.error.is_some() && n.unsaved_work(), "said, kept, and closing asks");
    assert_eq!(n.next_send(false), (None, false), "never by itself");
    n
}

/// The save that `n` sends now goes through: once, and nothing is left to send or to ask about.
fn saved_once(mut n: Notes) {
    assert!(n.begin_save().is_some());
    // What sending does (`request` in app.rs, browser only).
    (n.pending, n.error) = (true, None);
    assert_eq!(n.next_send(true), (None, false), "not twice");
    n.take_answers(vec![("f1".into(), Response::Saved("v2".into()))]);
    assert_eq!(n.next_send(false), (None, false));
    assert!(!n.unsaved_work(), "saved");
}

#[test]
fn notes_unsaved_a_failed_save_is_kept_and_sent_once_by_try_again() {
    for error in ["the file server can't be reached", "The server said 500."] {
        let mut n = refused(Response::Failed(error.into()));
        assert_eq!(n.error.as_deref(), Some(error));
        n.signed_in(1);
        assert!(!n.retry, "a sign-in is not what it waits for");
        assert_eq!(n.next_send(true), (None, true));
        saved_once(n);
    }
}

#[test]
fn notes_unsaved_a_save_waiting_for_a_sign_in_goes_by_itself_once() {
    for said in ["please sign in", OTHER] {
        let mut n = refused(Response::SignIn(said.into()));
        assert_eq!(n.error.as_deref(), Some(said), "the server's words");
        n.signed_in(0);
        assert!(!n.retry && n.waits_for_sign_in, "nobody came back yet");
        n.signed_in(1);
        assert!(std::mem::take(&mut n.retry), "the page's person is back");
        assert_eq!(n.next_send(true), (None, true));
        n.signed_in(1);
        assert!(!n.retry, "told once");
        saved_once(n);
    }
}

/// A delete refused for the same reason stays queued, says why and goes when the person is back.
#[test]
fn notes_unsaved_a_refused_delete_stays_queued() {
    for (status, waits) in [(401, true), (422, true), (500, false)] {
        let mut n = open();
        n.queue_op("a", "bin");
        assert!(n.next_op().is_some());
        n.take_answers(vec![("f1".into(), Response::Reply("item", status, serde_json::json!({"error": OTHER})))]);
        assert_eq!((n.ops.len(), n.op_held, n.error.as_deref()), (1, true, Some(OTHER)));
        assert!(n.unsaved_work() && n.next_op().is_none());
        n.signed_in(1);
        assert_eq!(n.retry, waits, "{status}");
    }
}

/// Card 419: `n` sends its save now (what `request` in app.rs does, browser only); the bytes that went.
fn send(n: &mut Notes, again: bool) -> Vec<u8> {
    assert_eq!(n.next_send(again), (None, true), "a save goes");
    let bytes = n.begin_save().unwrap();
    n.pending = true;
    bytes
}

fn answer(n: &mut Notes, a: Response) {
    n.take_answers(vec![("f1".into(), a)]);
}

const AWAY: &str = "the file server can't be reached";

#[test]
fn notes_a_save_without_an_answer_goes_again_by_itself_with_longer_pauses() {
    let mut n = open();
    edit(&mut n);
    let mut now = 100.0;
    assert!(!n.again_due(now), "nothing failed");
    send(&mut n, false);
    for wait in [2.0, 4.0, 8.0, 16.0, 30.0, 30.0] {
        answer(&mut n, Response::Unreached(AWAY.into()));
        assert!(n.error.as_deref() == Some(AWAY) && n.unsaved_work(), "said, kept, and closing asks");
        assert!(!n.again_due(now) && !n.again_due(now + wait - 0.1), "not before {wait} s");
        now += wait;
        assert!(n.again_due(now), "after {wait} s");
        assert!(!n.again_due(now), "once");
        // Typed meanwhile: the next try carries it.
        n.book.as_mut().unwrap().notes[0].text.push('!');
        let sent = send(&mut n, true);
        assert!(!n.again_due(now + 99.0), "not while one is on its way");
        assert_eq!(Some(sent), n.book.as_ref().unwrap().to_bytes());
    }
    answer(&mut n, Response::Saved("v2".into()));
    assert!(n.error.is_none() && !n.unsaved_work(), "saved, and the message went by itself");
    assert_eq!((n.next_send(false), n.again_due(now + 99.0)), ((None, false), false));
    // The next time begins with the short pause again.
    edit(&mut n);
    n.book.as_mut().unwrap().notes[0].text.push('?');
    send(&mut n, false);
    answer(&mut n, Response::Unreached(AWAY.into()));
    assert!(!n.again_due(now) && n.again_due(now + 2.0));
}

#[test]
fn notes_a_stored_save_whose_answer_was_lost_is_not_somebody_elses() {
    let mut n = open();
    edit(&mut n);
    let first = send(&mut n, false);
    answer(&mut n, Response::Unreached(AWAY.into()));
    n.book.as_mut().unwrap().notes[0].text = "typed meanwhile".into();
    let second = send(&mut n, true);
    assert!(n.unsure && first != second);
    answer(&mut n, Response::Newer(first, "v2".into()));
    assert_eq!((n.version.as_str(), n.error.as_deref()), ("v2", None), "goes on from its own save");
    assert!(n.unsaved_work(), "what was typed meanwhile is not there yet");
    assert_eq!(send(&mut n, false), second);
    assert!(!n.unsure, "that one is settled");
    answer(&mut n, Response::Saved("v3".into()));
    assert!(!n.unsaved_work() && n.version == "v3");
}

#[test]
fn notes_somebody_elses_newer_notebook_is_never_written_over() {
    let mut n = open();
    edit(&mut n);
    send(&mut n, false);
    answer(&mut n, Response::Unreached(AWAY.into()));
    send(&mut n, true);
    answer(&mut n, Response::Newer(b"{\"notes\":[]}".to_vec(), "v9".into()));
    assert_eq!(n.version, "v1", "a later try is refused too");
    assert!(n.error.as_deref().is_some_and(|e| e.contains("saved elsewhere")) && n.unsaved_work());
    assert_eq!((n.next_send(false), n.again_due(1e9)), ((None, false), false), "never by itself");
}

#[test]
fn notes_a_delete_without_an_answer_goes_again_by_itself() {
    let mut n = open();
    n.queue_op("a", "bin");
    let (op, save) = n.next_send(false);
    assert!(op.is_some() && !save);
    answer(&mut n, Response::Reply("item", 502, serde_json::Value::Null));
    assert!(n.op_held && n.error.is_some());
    assert!(!n.again_due(10.0) && n.again_due(12.0));
    assert_eq!(n.next_send(true).0, op, "the same one");
    answer(&mut n, Response::Reply("item", 200, serde_json::json!({ "was": "v1", "etag": "v2" })));
    assert!(n.error.is_none() && n.ops.is_empty() && n.version == "v2");
}
