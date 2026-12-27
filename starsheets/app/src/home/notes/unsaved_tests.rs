//! Card 424: the browser asks before a tab with unsaved notes closes, and a save refused because
//! somebody else signed in waits for "Try again" with the typing kept.

use super::book::{Notebook, State};
use super::state::{Editor, ItemOp, Notes, Response};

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

/// Card 419: the server's own rules for one notebook (`crates/server/src/notes.rs`); a version is the bytes themselves.
struct Server {
    book: String,
    /// Refuses everything with this status (a proxy's 502, "please sign in").
    says: Option<u16>,
}

/// What becomes of a call.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Fine,
    /// The server is away.
    Away,
    /// The server does it, and its answer is lost.
    Lost,
}

impl Server {
    fn notes(&self) -> Vec<serde_json::Value> {
        serde_json::from_str::<serde_json::Value>(&self.book).unwrap()["notes"].as_array().unwrap().clone()
    }

    fn put(&mut self, from: &str, bytes: Vec<u8>) -> Response {
        if from != self.book {
            // The browser then asks for the notebook as it is now.
            return match self.says {
                Some(status) => Response::refused(status, "no".into(), true),
                None => Response::Newer(self.book.clone().into_bytes(), self.book.clone()),
            };
        }
        let mut sent: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let mut stamped = false;
        for n in sent["notes"].as_array_mut().unwrap() {
            // A note in the Bin stays as it is stored.
            if let Some(own) = self.notes().into_iter().find(|o| o["id"] == n["id"] && o["state"] == "binned" && o != n) {
                (*n, stamped) = (own, true);
            }
        }
        self.book = if stamped { sent.to_string() } else { String::from_utf8(bytes).unwrap() };
        Response::Saved(self.book.clone())
    }

    fn op(&mut self, op: &ItemOp) -> Response {
        let say = |status, v| Response::Reply("item", status, v);
        let was = self.book.clone();
        let mut book: serde_json::Value = serde_json::from_str(&was).unwrap();
        let list = book["notes"].as_array_mut().unwrap();
        let Some(i) = list.iter().position(|n| n["id"] == op.note.as_str()) else {
            return say(404, serde_json::json!({ "error": "That note was deleted for good." }));
        };
        let binned = list[i]["state"] == "binned";
        let mut out = serde_json::Value::Null;
        match op.what {
            "bin" if binned => return say(200, serde_json::json!({ "was": was, "etag": was, "note": list[i] })),
            "bin" => {
                list[i]["from_state"] = list[i]["state"].clone();
                list[i]["state"] = "binned".into();
                list[i]["binned"] = "2026-01-02T00:00:00Z".into();
                out = list[i].clone();
            }
            _ if !binned => return say(409, serde_json::json!({ "error": "That isn't in the Bin any more." })),
            "restore" => {
                let n = list[i].as_object_mut().unwrap();
                let back = n.remove("from_state").unwrap();
                n.remove("binned");
                n.insert("state".into(), back);
                out = list[i].clone();
            }
            _ => drop(list.remove(i)),
        }
        self.book = book.to_string();
        say(200, serde_json::json!({ "was": was, "etag": self.book, "note": out }))
    }

    /// Somebody else saves.
    fn other(&mut self, change: impl FnOnce(&mut Notebook)) {
        let mut book = Notebook::parse(self.book.as_bytes()).unwrap();
        change(&mut book);
        self.book = String::from_utf8(book.to_bytes().unwrap()).unwrap();
    }

    fn text(&self, id: &str) -> Option<String> {
        self.notes().iter().find(|n| n["id"] == id && n["state"] != "binned").map(|n| n["text"].as_str().unwrap().to_string())
    }

    fn binned(&self, id: &str) -> bool {
        self.notes().iter().any(|n| n["id"] == id && n["state"] == "binned")
    }
}

/// Notes "a" and "b" on the server and open in the page.
fn page() -> (Notes, Server) {
    let mut book = Notebook::default();
    assert!(book.add("b", "Eggs", "six", "t1") && book.add("a", "Milk", "words", "t1"));
    let mut n = Notes { id: "f1".into(), writable: true, ..Notes::default() };
    let s = Server { book: String::from_utf8(book.to_bytes().unwrap()).unwrap(), says: None };
    answer(&mut n, Response::Opened(book, s.book.clone()));
    (n, s)
}

fn answer(n: &mut Notes, a: Response) {
    n.take_answers(vec![("f1".into(), a)]);
}

const AWAY: &str = "the file server can't be reached";

/// One frame at `now`: what the page sends (and the browser side does with it), as long as `line` lets it. What went.
fn frame(n: &mut Notes, s: &mut Server, line: Line, now: f64) -> &'static str {
    let version = n.version.clone();
    let (op, save) = n.sends_now(now);
    assert!(op.is_none() || save.is_none(), "never both");
    let (what, lost) = match (&op, &save) {
        (Some(op), _) => (op.what, Response::Reply("item", 0, serde_json::Value::Null)),
        (_, Some(_)) => ("save", Response::Unreached(AWAY.into())),
        _ => return "",
    };
    assert_eq!(n.sends_now(now + 999.0), (None, None), "one at a time");
    if line == Line::Away {
        answer(n, lost);
        return what;
    }
    let a = match (op, save) {
        (Some(op), _) => s.op(&op),
        (_, save) => s.put(&version, save.unwrap()),
    };
    answer(n, if line == Line::Lost { lost } else { a });
    what
}

/// The server is there again: frames until nothing is sent for a minute. What went, in order.
fn settle(n: &mut Notes, s: &mut Server) -> Vec<&'static str> {
    let mut went = vec![];
    for now in 1000..1200 {
        went.extend(Some(frame(n, s, Line::Fine, now.into())).filter(|w| !w.is_empty()));
        assert!(went.len() < 20, "for ever: {went:?}");
    }
    went
}

fn type_in(n: &mut Notes, id: &str, text: &str) {
    n.book.as_mut().unwrap().notes.iter_mut().find(|x| x.id == id).unwrap().text = text.into();
    n.dirty = true;
}

fn delete(n: &mut Notes, id: &str) {
    assert!(n.book.as_mut().unwrap().bin(id, "t2"));
    n.queue_op(id, "bin");
}

fn undo(n: &mut Notes, id: &str) {
    assert!(n.book.as_mut().unwrap().restore(id, "t3"));
    n.queue_op(id, "restore");
}

/// Everything is on the server, nothing is said, and typing goes on being saved by itself.
fn all_well(n: &mut Notes, s: &mut Server) {
    assert!(n.problem().is_none() && !n.unsaved_work(), "{:?}", n.problem());
    let id = n.book.as_ref().unwrap().notes.iter().find(|x| x.state == State::Active).unwrap().id.clone();
    type_in(n, &id, "typed after");
    assert!(!settle(n, s).is_empty());
    assert_eq!((s.text(&id).as_deref(), n.problem(), n.unsaved_work()), (Some("typed after"), None, false));
}

#[test]
fn notes_without_an_answer_a_save_goes_again_by_itself_with_longer_pauses() {
    let (mut n, mut s) = page();
    type_in(&mut n, "a", "typed");
    let mut now = 100.0;
    assert_eq!(frame(&mut n, &mut s, Line::Away, now), "save");
    for wait in [2.0, 4.0, 8.0, 16.0, 30.0, 30.0] {
        // The pause begins with the first frame after the answer.
        for t in [now, now + 0.02, now + wait - 0.1] {
            assert_eq!(frame(&mut n, &mut s, Line::Away, t), "", "not before {wait} s");
            assert!(n.problem() == Some(AWAY) && n.unsaved_work(), "said, kept, and closing asks");
        }
        now += wait;
        n.book.as_mut().unwrap().notes[0].text.push('!');
        assert_eq!(frame(&mut n, &mut s, Line::Away, now), "save", "after {wait} s");
    }
    settle(&mut n, &mut s);
    assert_eq!(s.text("a").as_deref(), Some("typed!!!!!!"));
    // The next time begins with the short pause again.
    type_in(&mut n, "a", "again");
    assert_eq!(frame(&mut n, &mut s, Line::Away, 2000.0), "save");
    assert_eq!((frame(&mut n, &mut s, Line::Fine, 2000.0), frame(&mut n, &mut s, Line::Fine, 2002.0)), ("", "save"));
    all_well(&mut n, &mut s);
}

/// The words stay while it is sent again: the page must not jump at every try. They stop nothing.
#[test]
fn notes_without_an_answer_the_words_stay_until_one_comes() {
    let (mut n, mut s) = page();
    type_in(&mut n, "a", "typed");
    frame(&mut n, &mut s, Line::Away, 0.0);
    n.sends_now(0.0);
    assert!(n.sends_now(2.0).1.is_some() && n.pending);
    assert!(n.problem() == Some(AWAY) && n.error.is_none(), "still said, and no refusal");
    answer(&mut n, Response::Failed("The disk is full.".into()));
    assert_eq!(n.problem(), Some("The disk is full."), "an answer: its own words");
    assert_eq!(settle(&mut n, &mut s), [""; 0], "refused: never by itself");
    n.retry = true;
    assert_eq!(settle(&mut n, &mut s), ["save"]);
    all_well(&mut n, &mut s);
}

#[test]
fn notes_without_an_answer_a_delete_or_undo_meanwhile_does_not_stop_the_save() {
    // One or more Bin ops while the save waits; the first may itself go without an answer.
    for lines in [vec![], vec![Line::Away], vec![Line::Lost], vec![Line::Away, Line::Lost]] {
        for undone in [false, true] {
            let (mut n, mut s) = page();
            type_in(&mut n, "a", "typed");
            frame(&mut n, &mut s, Line::Away, 0.0);
            delete(&mut n, "b");
            if undone {
                undo(&mut n, "b");
            }
            for (i, line) in lines.iter().enumerate() {
                let now = 40.0 * i as f64;
                frame(&mut n, &mut s, *line, now);
                n.sends_now(now);
            }
            settle(&mut n, &mut s);
            assert_eq!((s.text("a").as_deref(), s.binned("b")), (Some("typed"), !undone));
            all_well(&mut n, &mut s);
        }
    }
}

#[test]
fn notes_without_an_answer_a_bin_op_the_server_did_is_known_as_the_pages_own() {
    for what in ["bin", "restore", "forget"] {
        for typed in [false, true] {
            let (mut n, mut s) = page();
            if what != "bin" {
                delete(&mut n, "b");
                assert_eq!(settle(&mut n, &mut s), ["bin"]);
            }
            match what {
                "bin" => delete(&mut n, "b"),
                "restore" => undo(&mut n, "b"),
                _ => {
                    n.book.as_mut().unwrap().notes.retain(|x| x.id != "b");
                    n.queue_op("b", "forget");
                }
            }
            assert_eq!(frame(&mut n, &mut s, Line::Lost, 0.0), what);
            if typed {
                type_in(&mut n, if what == "restore" { "b" } else { "a" }, "typed");
            }
            settle(&mut n, &mut s);
            assert_eq!(s.binned("b"), what == "bin");
            assert_eq!(s.notes().len(), if what == "forget" { 1 } else { 2 });
            assert!(n.said.is_none(), "nothing went wrong");
            all_well(&mut n, &mut s);
        }
    }
}

#[test]
fn notes_without_an_answer_a_stored_save_is_the_pages_own_also_after_a_delete() {
    for (deleted_before, deleted_after) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut n, mut s) = page();
        assert!(n.book.as_mut().unwrap().add("c", "Tea", "", "t1") && n.book.as_mut().unwrap().add("d", "Salt", "", "t1"));
        n.dirty = true;
        settle(&mut n, &mut s);
        if deleted_before {
            delete(&mut n, "c");
            settle(&mut n, &mut s);
        }
        type_in(&mut n, "a", "stored");
        assert_eq!(frame(&mut n, &mut s, Line::Lost, 0.0), "save");
        assert_eq!(s.text("a").as_deref(), Some("stored"));
        type_in(&mut n, "a", "stored, and more");
        if deleted_after {
            delete(&mut n, "d");
        }
        settle(&mut n, &mut s);
        assert_eq!(s.text("a").as_deref(), Some("stored, and more"));
        assert_eq!((s.binned("c"), s.binned("d")), (deleted_before, deleted_after));
        all_well(&mut n, &mut s);
    }
}

/// Somebody else's change, at whatever moment, is never written over: said, kept here, and nothing goes by itself.
#[test]
fn notes_without_an_answer_somebody_elses_notebook_is_never_written_over() {
    for case in 0..5 {
        let (mut n, mut s) = page();
        type_in(&mut n, "a", "typed");
        match case {
            // They save while this page's save finds nobody, or after it was stored.
            0 | 1 => {
                frame(&mut n, &mut s, if case == 0 { Line::Away } else { Line::Lost }, 0.0);
                s.other(|b| b.notes[1].text = "theirs".into());
            }
            // The same note and a delete of this page.
            2 => {
                frame(&mut n, &mut s, Line::Lost, 0.0);
                s.other(|b| b.notes[0].text = "theirs".into());
                delete(&mut n, "b");
            }
            // They typed in the note this page then takes out of the Bin.
            3 => {
                n.dirty = false;
                delete(&mut n, "b");
                settle(&mut n, &mut s);
                undo(&mut n, "b");
                frame(&mut n, &mut s, Line::Lost, 0.0);
                s.other(|b| b.notes[1].text = "theirs".into());
                type_in(&mut n, "a", "typed");
            }
            // They bring back what this page saved before its last save.
            _ => {
                frame(&mut n, &mut s, Line::Lost, 0.0);
                let first = s.book.clone();
                type_in(&mut n, "a", "typed later");
                settle(&mut n, &mut s);
                type_in(&mut n, "a", "typed last");
                s.book = first;
            }
        }
        let theirs = s.book.clone();
        settle(&mut n, &mut s);
        let texts = |b: &str| Notebook::parse(b.as_bytes()).unwrap().notes.into_iter().map(|x| x.text).collect::<Vec<_>>();
        assert_eq!(texts(&s.book), texts(&theirs), "case {case}");
        assert!(n.problem().is_some_and(|e| e.contains("saved elsewhere")) && n.unsaved_work(), "case {case}: {:?}", n.problem());
        n.retry = true;
        settle(&mut n, &mut s);
        assert_eq!(texts(&s.book), texts(&theirs), "case {case}: not on Try again either");
    }
}

/// After a refusal the page asks for the notebook as it is now, and that may go without an answer too.
#[test]
fn notes_without_an_answer_asking_what_is_there_is_tried_again_too() {
    for (status, by_itself) in [(502, true), (503, true), (504, true), (401, false)] {
        let (mut n, mut s) = page();
        type_in(&mut n, "a", "typed");
        frame(&mut n, &mut s, Line::Lost, 0.0);
        n.sends_now(0.0);
        s.says = Some(status);
        assert_eq!(frame(&mut n, &mut s, Line::Fine, 2.0), "save");
        assert_eq!(n.problem(), Some("no"), "not \"saved elsewhere\"");
        assert_eq!(n.waits_for_sign_in, !by_itself, "{status}");
        s.says = None;
        n.signed_in(1);
        settle(&mut n, &mut s);
        all_well(&mut n, &mut s);
    }
    assert!(matches!(Response::refused(502, String::new(), false), Response::Failed(_)), "opening isn't sent again");
    assert!(matches!(Response::refused(500, String::new(), true), Response::Failed(_)));
}

/// A rename nobody answered is said; what is typed is saved by itself all the same.
#[test]
fn notes_without_an_answer_a_rename_does_not_stop_the_saves() {
    let (mut n, mut s) = page();
    answer(&mut n, Response::Reply("rename", 0, serde_json::Value::Null));
    assert!(n.problem().is_some());
    type_in(&mut n, "a", "typed");
    assert_eq!(settle(&mut n, &mut s), ["save"]);
    all_well(&mut n, &mut s);
}

/// Everything typed here is saved, or "saved elsewhere" is said; somebody else's words in note "a" stay either way.
fn theirs_stay(n: &mut Notes, s: &mut Server, when: &str) {
    settle(n, s);
    let theirs = s.notes().iter().any(|x| x["id"] == "a" && x["text"] == "theirs");
    assert!(theirs, "{when}: written over");
}

/// Somebody else typed in a note that this page then deletes, and takes out of the Bin again with its own old words.
#[test]
fn notes_without_an_answer_words_in_a_note_deleted_here_are_never_written_over() {
    for refused_first in [false, true] {
        let (mut n, mut s) = page();
        s.other(|b| b.notes[0].text = "theirs".into());
        if refused_first {
            type_in(&mut n, "b", "typed");
            theirs_stay(&mut n, &mut s, "refused");
            assert!(n.problem().is_some_and(|e| e.contains("saved elsewhere")));
        }
        delete(&mut n, "a");
        theirs_stay(&mut n, &mut s, "deleted");
        type_in(&mut n, "b", "typed");
        n.retry = refused_first;
        theirs_stay(&mut n, &mut s, "typed");
        undo(&mut n, "a");
        theirs_stay(&mut n, &mut s, "undone");
        for id in ["b", "a"] {
            type_in(&mut n, id, "typed again");
            theirs_stay(&mut n, &mut s, "typed after the Undo");
            n.retry = true;
            theirs_stay(&mut n, &mut s, "Try again");
        }
        assert!(n.problem().is_some_and(|e| e.contains("saved elsewhere")) && n.unsaved_work(), "{:?}", n.problem());
    }
}

/// Delete, a save, then an Undo of which the answer is lost: the page's own.
#[test]
fn notes_without_an_answer_an_undo_after_a_save_is_the_pages_own() {
    let (mut n, mut s) = page();
    delete(&mut n, "b");
    type_in(&mut n, "a", "typed");
    assert_eq!(settle(&mut n, &mut s), ["bin", "save"]);
    undo(&mut n, "b");
    assert_eq!(frame(&mut n, &mut s, Line::Lost, 0.0), "restore");
    type_in(&mut n, "a", "typed more");
    settle(&mut n, &mut s);
    assert_eq!((s.text("a").as_deref(), s.text("b").as_deref()), (Some("typed more"), Some("six")));
    all_well(&mut n, &mut s);
}

/// Typed in a note and deleted before that was saved: the server's Bin keeps the note without those words, whatever is
/// saved later. The page knows, and doesn't take that for somebody else's change.
#[test]
fn notes_without_an_answer_a_note_typed_in_and_deleted_at_once_is_the_pages_own() {
    for undo_lost in [false, true] {
        let (mut n, mut s) = page();
        type_in(&mut n, "b", "typed");
        delete(&mut n, "b");
        assert_eq!(settle(&mut n, &mut s), ["bin", "save"]);
        type_in(&mut n, "a", "stored");
        assert_eq!(frame(&mut n, &mut s, if undo_lost { Line::Fine } else { Line::Lost }, 0.0), "save");
        if undo_lost {
            undo(&mut n, "b");
            assert_eq!(frame(&mut n, &mut s, Line::Lost, 50.0), "restore");
        }
        type_in(&mut n, "a", "stored, and more");
        settle(&mut n, &mut s);
        assert_eq!(s.text("a").as_deref(), Some("stored, and more"));
        assert_eq!(s.text("b").as_deref(), undo_lost.then_some("typed"));
        all_well(&mut n, &mut s);
    }
}

/// Somebody else's words in a note deleted here are the only thing the page doesn't have: still somebody else's.
#[test]
fn notes_without_an_answer_a_deleted_notes_other_words_alone_are_a_change() {
    let (mut n, mut s) = page();
    s.other(|b| b.notes[0].text = "theirs".into());
    delete(&mut n, "a");
    theirs_stay(&mut n, &mut s, "deleted");
    // Typed and taken back: the save carries what the server has in every other note.
    type_in(&mut n, "b", "six");
    theirs_stay(&mut n, &mut s, "saved");
    assert!(n.problem().is_some_and(|e| e.contains("saved elsewhere")), "{:?}", n.problem());
    undo(&mut n, "a");
    type_in(&mut n, "b", "typed");
    n.retry = true;
    theirs_stay(&mut n, &mut s, "undone");
}
