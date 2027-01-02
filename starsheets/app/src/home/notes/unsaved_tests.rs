//! Card 424: the browser asks before a tab with unsaved notes closes, and a save refused because
//! somebody else signed in waits for "Try again" with the typing kept.

use super::book::{Notebook, State};
use super::state::{Closing, Editor, ItemOp, Notes, Response};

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
    super::box_tests::type_box(&mut n, "  ");
    assert!(!n.unsaved_work(), "an empty box");
    super::box_tests::type_box(&mut n, "eggs");
    assert!(n.unsaved_work(), "words in the Take-a-note box");
    super::box_tests::type_box(&mut n, "");
    super::box_tests::title_box(&mut n, "Shop");
    assert!(n.unsaved_work(), "a title in the box");
    n.editor = None;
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
pub(super) struct Server {
    pub(super) book: String,
    /// Refuses everything with this status (a proxy's 502, "please sign in").
    pub(super) says: Option<u16>,
    /// The notebook is in the Notebook Bin, or not shared with this person any more.
    pub(super) hidden: bool,
    /// Counts the deletes: each has its own `binned` time.
    deletes: usize,
}

/// The server's words while the whole notebook is away: for a save and for a note's own ops.
pub(super) const NOT_YOURS: &str = "That notebook isn't available to you";

/// What becomes of a call.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Line {
    Fine,
    /// The server is away.
    Away,
    /// The server does it, and its answer is lost.
    Lost,
}

impl Server {
    pub(super) fn notes(&self) -> Vec<serde_json::Value> {
        serde_json::from_str::<serde_json::Value>(&self.book).unwrap()["notes"].as_array().unwrap().clone()
    }

    pub(super) fn put(&mut self, from: &str, bytes: Vec<u8>) -> Response {
        if self.hidden {
            return Response::refused(404, NOT_YOURS.into(), true);
        }
        if from != self.book {
            // The browser then asks for the notebook as it is now.
            return match self.says {
                Some(status) => Response::refused(status, "no".into(), true),
                None => Response::Newer(self.book.clone().into_bytes(), self.book.clone()),
            };
        }
        let mut sent: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let mut stamped = false;
        // A note the save leaves out goes to the Bin; one that was there already is gone (the owner's save).
        for mut own in self.notes() {
            if own["state"] != "binned" && sent["notes"].as_array().unwrap().iter().all(|n| n["id"] != own["id"]) {
                self.bin(&mut own);
                sent["notes"].as_array_mut().unwrap().push(own);
                stamped = true;
            }
        }
        for n in sent["notes"].as_array_mut().unwrap() {
            // The Bin fields are the server's.
            if n["state"] != "binned" {
                let n = n.as_object_mut().unwrap();
                stamped |= n.remove("binned").is_some() | n.remove("from_state").is_some();
            }
            // A note in the Bin stays as it is stored.
            if let Some(own) = self.notes().into_iter().find(|o| o["id"] == n["id"] && o["state"] == "binned" && o != n) {
                (*n, stamped) = (own, true);
            }
        }
        self.book = if stamped { sent.to_string() } else { String::from_utf8(bytes).unwrap() };
        Response::Saved(self.book.clone())
    }

    fn bin(&mut self, n: &mut serde_json::Value) {
        self.deletes += 1;
        n["from_state"] = n["state"].clone();
        n["state"] = "binned".into();
        n["binned"] = format!("delete {}", self.deletes).into();
    }

    pub(super) fn op(&mut self, op: &ItemOp) -> Response {
        let say = |status, v| Response::Reply("item", status, v);
        if self.hidden {
            return say(404, serde_json::json!({ "error": NOT_YOURS }));
        }
        let was = self.book.clone();
        let mut book: serde_json::Value = serde_json::from_str(&was).unwrap();
        let list = book["notes"].as_array_mut().unwrap();
        let Some(i) = list.iter().position(|n| n["id"] == op.note.as_str()) else {
            return say(404, serde_json::json!({ "error": "That note was deleted for good.", "gone": "note" }));
        };
        let binned = list[i]["state"] == "binned";
        let mut out = serde_json::Value::Null;
        match op.what {
            "bin" if binned => return say(200, serde_json::json!({ "was": was, "etag": was, "note": list[i] })),
            "bin" => {
                self.bin(&mut list[i]);
                out = list[i].clone();
            }
            _ if !binned => return say(409, serde_json::json!({ "error": "That isn't in the Bin any more." })),
            "restore" | "forget" if op.binned.as_ref().is_some_and(|b| list[i]["binned"] != b.as_str()) => {
                return say(409, serde_json::json!({ "error": "That note was deleted again since.", "note": list[i] }));
            }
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
    pub(super) fn other(&mut self, change: impl FnOnce(&mut Notebook)) {
        let mut book = Notebook::parse(self.book.as_bytes()).unwrap();
        change(&mut book);
        self.book = String::from_utf8(book.to_bytes().unwrap()).unwrap();
    }

    pub(super) fn text(&self, id: &str) -> Option<String> {
        self.notes().iter().find(|n| n["id"] == id && n["state"] != "binned").map(|n| n["text"].as_str().unwrap().to_string())
    }

    pub(super) fn binned(&self, id: &str) -> bool {
        self.notes().iter().any(|n| n["id"] == id && n["state"] == "binned")
    }
}

/// Notes "a" and "b" on the server and open in the page.
pub(super) fn page() -> (Notes, Server) {
    let mut book = Notebook::default();
    assert!(book.add("b", "Eggs", "six", "t1") && book.add("a", "Milk", "words", "t1"));
    let mut n = Notes { id: "f1".into(), writable: true, ..Notes::default() };
    let s = Server { book: String::from_utf8(book.to_bytes().unwrap()).unwrap(), says: None, hidden: false, deletes: 0 };
    answer(&mut n, Response::Opened(book, s.book.clone()));
    (n, s)
}

pub(super) fn answer(n: &mut Notes, a: Response) {
    n.take_answers(vec![("f1".into(), a)]);
}

const AWAY: &str = "the file server can't be reached";

/// One frame at `now`: what the page sends (and the browser side does with it), as long as `line` lets it. What went.
pub(super) fn frame(n: &mut Notes, s: &mut Server, line: Line, now: f64) -> &'static str {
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
pub(super) fn settle(n: &mut Notes, s: &mut Server) -> Vec<&'static str> {
    let mut went = vec![];
    for now in 1000..1200 {
        went.extend(Some(frame(n, s, Line::Fine, now.into())).filter(|w| !w.is_empty()));
        assert!(went.len() < 20, "for ever: {went:?}");
    }
    went
}

pub(super) fn type_in(n: &mut Notes, id: &str, text: &str) {
    n.book.as_mut().unwrap().notes.iter_mut().find(|x| x.id == id).unwrap().text = text.into();
    n.dirty = true;
}

pub(super) fn delete(n: &mut Notes, id: &str) {
    assert!(n.book.as_mut().unwrap().bin(id, "t2"));
    n.queue_op(id, "bin");
}

pub(super) fn undo(n: &mut Notes, id: &str) {
    assert!(n.book.as_mut().unwrap().restore(id, "t3"));
    n.queue_op(id, "restore");
}

/// Everything is on the server, nothing is said, and typing goes on being saved by itself.
pub(super) fn all_well(n: &mut Notes, s: &mut Server) {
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
                    n.queue_op("b", "forget");
                    n.book.as_mut().unwrap().notes.retain(|x| x.id != "b");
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

/// Somebody else's change, at whatever moment, and what is typed here are both on the server, without a question.
#[test]
fn notes_two_pages_somebody_elses_changes_and_mine_are_both_saved() {
    for case in 0..5 {
        let (mut n, mut s) = page();
        type_in(&mut n, "a", "typed");
        let want = match case {
            // They save while this page's save finds nobody, or after it was stored.
            0 | 1 => {
                frame(&mut n, &mut s, if case == 0 { Line::Away } else { Line::Lost }, 0.0);
                s.other(|b| b.notes[1].text = "theirs".into());
                vec!["typed", "theirs"]
            }
            // The same note and a delete of this page.
            2 => {
                frame(&mut n, &mut s, Line::Lost, 0.0);
                s.other(|b| b.notes[0].text = "theirs".into());
                delete(&mut n, "b");
                vec!["theirs", "typed", "six"]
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
                vec!["typed", "theirs"]
            }
            // They bring back what this page saved before its last save.
            _ => {
                frame(&mut n, &mut s, Line::Lost, 0.0);
                let first = s.book.clone();
                type_in(&mut n, "a", "typed later");
                settle(&mut n, &mut s);
                type_in(&mut n, "a", "typed last");
                s.book = first;
                vec!["typed", "typed last", "six"]
            }
        };
        settle(&mut n, &mut s);
        let texts: Vec<_> = s.notes().iter().map(|x| x["text"].as_str().unwrap().to_string()).collect();
        assert_eq!(texts, want, "case {case}");
        assert_eq!(s.binned("b"), case == 2, "case {case}");
        assert_eq!(n.said.take().is_some(), want.len() == 3, "case {case}: a copy is told");
        all_well(&mut n, &mut s);
    }
}

#[test]
fn notes_two_pages_two_texts_in_one_note_are_told_by_name() {
    let (mut n, mut s) = page();
    s.other(|b| b.notes[0].text = "theirs".into());
    type_in(&mut n, "a", "typed");
    settle(&mut n, &mut s);
    assert_eq!(n.said.take().as_deref(), Some("“Milk” was also changed somewhere else. Both are kept: yours is “Milk (copy)”."));
    s.other(|b| b.notes.retain(|x| x.id != "a"));
    type_in(&mut n, "a", "typed again");
    settle(&mut n, &mut s);
    assert_eq!(n.said.take().as_deref(), Some("“Milk” was deleted somewhere else. What you typed is kept in a new note."));
    assert_eq!(s.text("a").as_deref(), Some("typed again"));
    all_well(&mut n, &mut s);
}

/// A colleague's words this page never showed: "Delete forever" right after the delete doesn't take them.
#[test]
fn notes_two_pages_delete_forever_takes_no_words_never_shown() {
    for at_once in [true, false] {
        for typed in [false, true] {
            let (mut n, mut s) = page();
            s.other(|b| b.notes[0].text = "theirs".into());
            if typed {
                type_in(&mut n, "b", "typed");
            }
            delete(&mut n, "a");
            if !at_once {
                settle(&mut n, &mut s);
            } else {
                forget(&mut n, "a");
                settle(&mut n, &mut s);
                assert!(n.said.is_some(), "told");
            }
            assert_eq!(stored(&s, "a"), is("binned", "theirs"), "at once {at_once}, typed {typed}");
            let shown = n.book.as_ref().unwrap().get("a").expect("in the Bin here too");
            assert_eq!((shown.state, shown.text.as_str()), (State::Binned, "theirs"));
            // Seen now: gone when asked for.
            forget(&mut n, "a");
            settle(&mut n, &mut s);
            assert_eq!(stored(&s, "a"), None);
        }
    }
}

/// `n` with note `id` open.
pub(super) fn open_note(n: &mut Notes, id: &str) {
    n.editor = Some(Editor::of(n.book.as_ref().unwrap().get(id).unwrap()));
}

pub(super) fn done(n: &mut Notes, s: &mut Server) {
    assert!(n.close_note(Closing::Done));
    settle(n, s);
    assert!(n.problem().is_none() && !n.unsaved_work(), "{:?}", n.problem());
}

/// The tab is shown again: the page reads the notebook, if it may now.
pub(super) fn look(n: &mut Notes, s: &Server) {
    if !n.pending && !n.op_out {
        n.looking = true;
        let (bytes, version) = if n.version == s.book { Default::default() } else { (s.book.clone().into_bytes(), s.book.clone()) };
        let asked = n.version.clone();
        answer(n, Response::Seen { bytes, version, asked });
    }
}

/// The note that is open while both notebooks become one.
#[test]
fn notes_two_pages_the_open_note_keeps_what_is_typed() {
    // Open, nothing typed: it shows theirs, and Done changes nothing.
    let (mut n, mut s) = page();
    open_note(&mut n, "a");
    s.other(|b| b.notes[0].text = "theirs".into());
    type_in(&mut n, "b", "typed");
    settle(&mut n, &mut s);
    assert_eq!(n.editor.as_ref().unwrap().text, "theirs");
    done(&mut n, &mut s);
    assert_eq!((s.text("a").as_deref(), s.text("b").as_deref(), s.notes().len()), (Some("theirs"), Some("typed"), 2));

    // Typed in the title, they in the text: one note.
    let (mut n, mut s) = page();
    open_note(&mut n, "a");
    n.editor.as_mut().unwrap().title = "Oat milk".into();
    s.other(|b| b.notes[0].text = "theirs".into());
    type_in(&mut n, "b", "typed");
    settle(&mut n, &mut s);
    let e = n.editor.as_ref().unwrap();
    assert_eq!((e.id.as_str(), e.title.as_str(), e.text.as_str()), ("a", "Oat milk", "theirs"));
    done(&mut n, &mut s);
    assert_eq!((s.notes()[0]["title"].as_str(), s.text("a").as_deref(), s.notes().len()), (Some("Oat milk"), Some("theirs"), 2));

    // Both in the text: the dialog goes on in the copy.
    let (mut n, mut s) = page();
    open_note(&mut n, "a");
    n.editor.as_mut().unwrap().text = "typed here ".into();
    s.other(|b| b.notes[0].text = "theirs".into());
    type_in(&mut n, "b", "typed");
    settle(&mut n, &mut s);
    let e = n.editor.as_mut().unwrap();
    assert!(e.id != "a" && e.text == "typed here ", "the cursor's space stays: {:?}", e.text);
    e.text.push_str("on");
    done(&mut n, &mut s);
    let texts: Vec<_> = s.notes().iter().map(|x| x["text"].as_str().unwrap().to_string()).collect();
    assert_eq!(texts, ["theirs", "typed here on", "typed"]);
}

/// The tab is shown again: what somebody else changed is there, nothing is saved for it, and an answer that comes late or
/// empty changes nothing.
#[test]
fn notes_two_pages_a_tab_shown_again_shows_what_changed() {
    let seen = |s: &Server, asked: &str| Response::Seen { bytes: s.book.clone().into_bytes(), version: s.book.clone(), asked: asked.into() };
    let (mut n, mut s) = page();
    assert!(!n.may_look(), "not asked for");
    n.look = true;
    assert!(n.may_look());
    let asked = n.version.clone();
    s.other(|b| b.notes[0].text = "theirs".into());
    n.looking = true;
    assert!(!n.may_look(), "one at a time");
    answer(&mut n, seen(&s, &asked));
    assert_eq!((n.book.as_ref().unwrap().get("a").unwrap().text.as_str(), n.looking), ("theirs", false));
    assert!(!n.dirty && n.said.is_none() && n.problem().is_none());
    all_well(&mut n, &mut s);
    // No change, or no answer.
    n.looking = true;
    let asked = n.version.clone();
    answer(&mut n, Response::Seen { bytes: vec![], version: String::new(), asked });
    assert!(!n.looking && n.problem().is_none());
    // Saved meanwhile: that answer is older than what is here. While a save is out it isn't taken either.
    let (asked, old) = (n.version.clone(), seen(&s, &n.version));
    type_in(&mut n, "b", "typed");
    settle(&mut n, &mut s);
    answer(&mut n, old);
    assert_eq!(n.book.as_ref().unwrap().get("b").unwrap().text, "typed");
    let old = seen(&s, &n.version);
    assert_ne!(asked, n.version);
    type_in(&mut n, "b", "typed on");
    let version = n.version.clone();
    let bytes = n.sends_now(0.0).1.unwrap();
    answer(&mut n, old);
    assert!(n.pending, "the save is still out");
    let a = s.put(&version, bytes);
    answer(&mut n, a);
    assert_eq!((s.text("b").as_deref(), n.problem(), n.unsaved_work()), (Some("typed on"), None, false));
    // Typed and not saved yet: both.
    let asked = n.version.clone();
    s.other(|b| b.notes[0].text = "theirs again".into());
    type_in(&mut n, "b", "typed last");
    answer(&mut n, seen(&s, &asked));
    settle(&mut n, &mut s);
    assert_eq!((s.text("a").as_deref(), s.text("b").as_deref()), (Some("theirs again"), Some("typed last")));
}

/// Somebody is in the middle of a drag or a question: the notebook under it changes only after that.
#[test]
fn notes_two_pages_nothing_changes_under_the_pointer() {
    let (mut n, mut s) = page();
    s.other(|b| b.notes[0].text = "theirs".into());
    type_in(&mut n, "b", "typed");
    n.busy = true;
    assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "save");
    assert!(n.pending && n.arrived.is_some() && n.book.as_ref().unwrap().get("a").unwrap().text == "words");
    assert_eq!(n.sends_now(500.0), (None, None), "nothing goes meanwhile");
    n.busy = false;
    answer(&mut n, Response::Seen { bytes: vec![], version: String::new(), asked: String::new() });
    assert!(!n.pending && n.book.as_ref().unwrap().get("a").unwrap().text == "theirs");
    settle(&mut n, &mut s);
    all_well(&mut n, &mut s);
}

/// The other page's notebook can't be read here: nothing is written over it, and that is said.
#[test]
fn notes_two_pages_a_newer_format_is_left_alone() {
    let (mut n, mut s) = page();
    s.other(|b| b.format += 1);
    let theirs = s.book.clone();
    type_in(&mut n, "a", "typed");
    for _ in 0..2 {
        settle(&mut n, &mut s);
        assert!(n.problem().is_some_and(|e| e.contains("saved elsewhere")) && n.unsaved_work());
        assert_eq!((&s.book, n.book.as_ref().unwrap().get("a").unwrap().text.as_str()), (&theirs, "typed"));
        n.retry = true;
    }
}

/// A checklist that is open: rows keep their fields, whoever adds or moves one.
#[test]
fn notes_two_pages_rows_of_the_open_checklist_keep_their_fields() {
    let rows = |s: &str| s.split(' ').map(|w| (w.starts_with('+'), w.trim_start_matches('+').to_string())).collect::<Vec<_>>();
    let (mut n, mut s) = page();
    assert!(n.book.as_mut().unwrap().add_list("l", "Shop", &rows("milk eggs"), "t1"));
    n.dirty = true;
    settle(&mut n, &mut s);
    open_note(&mut n, "l");
    let e = n.editor.as_mut().unwrap();
    e.count_rows();
    e.items[1].1 = "eggs, six ".into();
    let ids = e.row_ids.clone();
    s.other(|b| b.notes[0].items = rows("bread +milk eggs"));
    type_in(&mut n, "b", "typed");
    settle(&mut n, &mut s);
    let e = n.editor.as_ref().unwrap();
    assert_eq!(e.items, [(false, "bread".into()), (true, "milk".into()), (false, "eggs, six ".into())]);
    assert_eq!(e.row_ids[1..], ids[..]);
    assert!(!ids.contains(&e.row_ids[0]));
    done(&mut n, &mut s);
    assert_eq!(s.notes()[0]["items"].as_array().unwrap().len(), 3);
    assert_eq!(s.notes().len(), 3, "no copy");
}

/// "Edit labels" is open: a name being typed stays, a label somebody else made is there, and one they deleted is not.
#[test]
fn notes_two_pages_edit_labels_shows_theirs_and_keeps_a_name_being_typed() {
    let (mut n, mut s) = page();
    let b = n.book.as_mut().unwrap();
    assert!(b.add_label("Home") && b.add_label("Work"));
    n.dirty = true;
    settle(&mut n, &mut s);
    let row = |a: &str, b: &str| (a.to_string(), b.to_string());
    n.labels_ui =
        Some(super::state::LabelsUi { rows: vec![row("Home", "Hom"), row("Work", "Work")], asks: Some("Work".into()), ..Default::default() });
    s.other(|b| assert!(b.delete_label("Work", "t3") && b.add_label("Shop")));
    type_in(&mut n, "b", "typed");
    settle(&mut n, &mut s);
    let ui = n.labels_ui.as_ref().unwrap();
    assert_eq!((&ui.rows, &ui.asks), (&vec![row("Home", "Hom"), row("Shop", "Shop")], &None));
}

/// All that is written in a note, as text or as rows.
fn all_words(text: &str, items: &[super::book::Item]) -> String {
    items.iter().fold(text.to_string(), |all, i| format!("{all} {}", i.1))
}

/// Three pages of one notebook, a line that fails at random. Every word typed, on the wall or in the open note, is on the
/// server in the end: in a note, in a copy or in the Bin, unless somebody pressed "Delete forever" on a note that showed
/// it, or took it out of the note that was open.
#[test]
fn notes_two_pages_at_random_every_word_stays() {
    random_pages(700);
}

/// Page `who` deleted note `id`, or brought it back.
fn clicked_last(bins: &mut Vec<(String, Vec<(usize, bool)>)>, id: &str, who: usize, binned: bool) {
    match bins.iter_mut().find(|b| b.0 == id) {
        Some(b) => b.1.push((who, binned)),
        None => bins.push((id.into(), vec![(who, binned)])),
    }
}

fn random_pages(first_seed: u64) {
    let mut seed = first_seed;
    let mut dice = move |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    let (mut copies, mut stayed, mut held) = (0, 0, 0);
    for round in 0..2_000 {
        let (mut first, mut s) = page();
        let list = ["milk", "eggs", "ham"].map(|w| (false, w.to_string()));
        assert!(first.book.as_mut().unwrap().add_list("c", "List", &list, "t1"));
        first.dirty = true;
        settle(&mut first, &mut s);
        let start = first.book.clone().unwrap();
        let mut pages = vec![first];
        for _ in 0..2 {
            let mut n = Notes { id: "f1".into(), writable: true, ..Notes::default() };
            answer(&mut n, Response::Opened(start.clone(), s.book.clone()));
            pages.push(n);
        }
        let (mut now, mut log) = (0.0, vec![]);
        let mut words: Vec<String> = ["words", "six", "milk", "eggs", "ham"].map(String::from).into();
        // Who deleted a note (true) or brought it back, in that order.
        let mut bins: Vec<(String, Vec<(usize, bool)>)> = vec![];
        let mut forgotten = vec![];
        for step in 0..45 {
            // A copy of a note deleted here goes to the Bin by itself: that delete is this page's too.
            for (page, n) in pages.iter().enumerate() {
                for op in n.ops.iter().filter(|o| o.what == "bin") {
                    if let Some(b) = bins.iter_mut().find(|b| b.0 == op.note && b.1.iter().all(|c| c.0 != page)) {
                        // Before what is there: only who did it counts, not when.
                        b.1.insert(0, (page, true));
                    }
                }
            }
            let who = dice(3);
            let n = &mut pages[who];
            let what = dice(18);
            let in_bin = |n: &Notes| -> Vec<_> { n.book.as_ref().unwrap().notes.iter().map(|x| (x.id.clone(), x.state == State::Binned)).collect() };
            let before = in_bin(n);
            let mut clicked = |n: &Notes| {
                for (id, binned) in in_bin(n) {
                    if before.iter().all(|b| b.0 != id || b.1 == binned) {
                        continue;
                    }
                    clicked_last(&mut bins, &id, who, binned);
                }
            };
            if let Some(e) = n.editor.as_mut().filter(|_| what < 14) {
                let word = format!("<{who}.{step}>");
                let all = format!("{} {}", all_words(&e.text, &e.items), e.new_item);
                log.push(format!("{who} in {}: {what} {word}", e.id));
                match what {
                    0..=2 if e.list => e.items.push((false, word.clone())),
                    0..=2 => e.text.push_str(&word),
                    3 | 4 if e.list => e.new_item.push_str(&word),
                    // Everything taken out, perhaps to write it anew.
                    5 | 6 => {
                        (e.title, e.text, e.new_item) = Default::default();
                        e.items.clear();
                        words.retain(|w| !all.contains(w));
                    }
                    7 => {
                        e.turn();
                    }
                    8 => assert!(n.close_note(Closing::Delete)),
                    9 => assert!(n.close_note(Closing::Archive)),
                    10 | 11 if !e.items.is_empty() => {
                        let i = step % e.items.len();
                        e.items[i].0 ^= true;
                    }
                    _ => assert!(n.close_note(Closing::Done)),
                }
                if what < 3 || (what < 5 && n.editor.as_ref().is_some_and(|e| e.new_item.contains(&word))) {
                    words.push(word);
                }
                clicked(n);
                continue;
            }
            let notes = &n.book.as_ref().unwrap().notes;
            if notes.is_empty() {
                continue;
            }
            let (id, state, text) = {
                let x = &notes[dice(notes.len())];
                (x.id.clone(), x.state, all_words(&x.text, &x.items))
            };
            let act = if n.editor.is_some() { 12 + dice(4) } else { dice(16) };
            match (act, state) {
                (0 | 1, State::Active | State::Archived) => {
                    open_note(n, &id);
                    log.push(format!("{who} opens {id}"));
                }
                (13, _) => {
                    look(n, &s);
                    log.push(format!("{who} looks"));
                }
                (2 | 3, State::Active) if n.book.as_ref().unwrap().get(&id).unwrap().items.is_empty() => {
                    let word = format!("<{who}.{step}>");
                    type_in(n, &id, &format!("{text}{word}"));
                    log.push(format!("{who} types {word} in {id}"));
                    words.push(word);
                }
                (4, State::Active) => {
                    delete(n, &id);
                    log.push(format!("{who} deletes {id}"));
                }
                // Tick a row on the wall.
                (7, State::Active) if n.book.as_ref().unwrap().get(&id).unwrap().is_list() => {
                    let book = n.book.as_mut().unwrap();
                    let i = step % book.get(&id).unwrap().items.len();
                    n.dirty |= book.tick(&id, i, "t4");
                    log.push(format!("{who} ticks row {i} of {id}"));
                }
                // Deleted, undone while nobody answers, and deleted again.
                (7, State::Active) => {
                    delete(n, &id);
                    now += 40.0;
                    let went = [frame(n, &mut s, Line::Fine, now), frame(n, &mut s, Line::Fine, now + 1.0)];
                    if n.book.as_ref().unwrap().get(&id).is_some_and(|x| x.state == State::Binned) {
                        undo(n, &id);
                        n.dirty = true;
                        let then = frame(n, &mut s, Line::Away, now + 2.0);
                        delete(n, &id);
                        log.push(format!("{who} deletes {id}, undoes that and deletes it again: {went:?} {then}"));
                    }
                    // Not what the answers meanwhile changed on the page: only what was clicked.
                    clicked_last(&mut bins, &id, who, true);
                    continue;
                }
                (4 | 5, State::Binned) => {
                    undo(n, &id);
                    n.dirty = true;
                    log.push(format!("{who} undoes {id}"));
                }
                (6, State::Binned) => {
                    forget(n, &id);
                    log.push(format!("{who} forgets {id}: {text}"));
                    forgotten.push(id.clone());
                    words.retain(|w| !text.contains(w));
                }
                (6, State::Active) => {
                    let (id, word) = (format!("n{who}.{step}"), format!("<new {who}.{step}>"));
                    add(n, &id, &word);
                    log.push(format!("{who} adds {id}"));
                    words.push(word);
                }
                _ => {
                    now += [0.1, 3.0, 40.0][dice(3)];
                    let line = [Line::Fine, Line::Fine, Line::Fine, Line::Away, Line::Lost][dice(5)];
                    let went = frame(n, &mut s, line, now);
                    log.push(format!("{who}: {went} {}", ["fine", "away", "lost"][line as usize]));
                    continue;
                }
            }
            if act != 13 {
                clicked(n);
            }
        }
        for _ in 0..2 {
            for (who, n) in pages.iter_mut().enumerate() {
                look(n, &s);
                // Done with a note that was emptied deletes it.
                let open = n.editor.as_ref().map(|e| e.id.clone());
                let binned = |n: &Notes| open.as_ref().and_then(|id| n.book.as_ref()?.get(id)).is_some_and(|x| x.state == State::Binned);
                let before = binned(n);
                assert!(n.close_note(Closing::Done));
                if let Some(id) = open.as_ref().filter(|_| !before && binned(n)) {
                    clicked_last(&mut bins, id, who, true);
                }
                settle(n, &mut s);
            }
        }
        for (who, n) in pages.iter().enumerate() {
            assert!(n.problem().is_none() && !n.unsaved_work(), "seed {first_seed}, round {round}, page {who}: {:?} {log:?}", n.problem());
        }
        let notes = s.notes();
        let all: Vec<_> = notes.iter().map(|x| format!("{} {}", x["text"], x["items"])).collect();
        let there = |w: &str| all.iter().any(|x| x.contains(w));
        for w in &words {
            assert!(there(w), "seed {first_seed}, round {round}: {w} is lost {log:?} {notes:?}");
        }
        // Where the last click put it, unless one page brought it back and another deleted it: either may be the last to
        // arrive. (Deleted for good, it comes back with what somebody else typed in it.)
        for (id, clicks) in bins.iter().filter(|b| !forgotten.contains(&b.0)) {
            let (who, binned) = clicks[clicks.len() - 1];
            if clicks.iter().any(|c| c.0 != who) && clicks.iter().any(|c| !c.1) {
                continue;
            }
            if let Some(x) = notes.iter().find(|x| x["id"] == id.as_str()) {
                assert_eq!(x["state"] == "binned", binned, "seed {first_seed}, round {round}: {id} of {clicks:?} {log:?} {notes:?}");
                held += 1;
            }
        }
        let mut ids: Vec<_> = notes.iter().map(|x| x["id"].to_string()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), notes.len(), "seed {first_seed}, round {round}: one id, one note");
        copies += notes.iter().filter(|x| x["title"].as_str().unwrap().contains("(copy)")).count();
        stayed += notes.iter().filter(|x| x["state"] == "binned").count();
    }
    assert!(copies > 100 && stayed > 100 && held > 100, "all are reached: {copies} {stayed} {held}");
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

/// A refused rename is said once; it stops no save, and doesn't take the place of what the bar says about one.
#[test]
fn notes_unsaved_a_refused_rename_does_not_stop_the_saves() {
    let rename = |status| Response::Reply("rename", status, serde_json::json!({ "error": "That name can't be used." }));
    for status in [400, 403, 500] {
        let (mut n, mut s) = page();
        answer(&mut n, rename(status));
        assert_eq!(n.said.take().as_deref(), Some("That name can't be used."));
        type_in(&mut n, "a", "typed");
        assert_eq!(settle(&mut n, &mut s), ["save"], "{status}");
        all_well(&mut n, &mut s);
        type_in(&mut n, "a", "typed more");
        assert!(n.sends_now(0.0).1.is_some());
        answer(&mut n, Response::Failed("The disk is full.".into()));
        answer(&mut n, rename(status));
        assert_eq!(n.problem(), Some("The disk is full."));
        assert!(settle(&mut n, &mut s).is_empty() && n.unsaved_work(), "a refused save still waits for Try again");
    }
}

/// Somebody else typed in a note that this page then deletes, and takes out of the Bin again.
#[test]
fn notes_two_pages_words_in_a_note_deleted_here_come_back_with_it() {
    for refused_first in [false, true] {
        let (mut n, mut s) = page();
        s.other(|b| b.notes[0].text = "theirs".into());
        if refused_first {
            type_in(&mut n, "b", "typed");
            settle(&mut n, &mut s);
        }
        delete(&mut n, "a");
        settle(&mut n, &mut s);
        type_in(&mut n, "b", "typed after");
        settle(&mut n, &mut s);
        assert_eq!(stored(&s, "a"), is("binned", "theirs"));
        undo(&mut n, "a");
        settle(&mut n, &mut s);
        assert_eq!((stored(&s, "a"), n.book.as_ref().unwrap().get("a").unwrap().text.as_str()), (is("active", "theirs"), "theirs"));
        assert_eq!((s.text("b").as_deref(), s.notes().len()), (Some("typed after"), 2));
        all_well(&mut n, &mut s);
    }
}

fn listed(n: &mut Notes, s: &mut Server, rows: &[(bool, &str)]) {
    let rows: Vec<_> = rows.iter().map(|(on, w)| (*on, w.to_string())).collect();
    assert!(n.book.as_mut().unwrap().edit_list("a", "Milk", &rows, "t5"));
    n.dirty = true;
    settle(n, s);
}

/// A row and labels that are only in a save nobody answered: not deleted by whoever ticks the same row or puts the same
/// label on it. Also if that save did arrive, and they then deleted them: better back than gone.
#[test]
fn notes_two_pages_what_nobody_answered_for_is_not_deleted_by_them() {
    for arrived in [false, true] {
        let (mut n, mut s) = page();
        listed(&mut n, &mut s, &[(false, "milk"), (false, "eggs")]);
        open_note(&mut n, "a");
        let e = n.editor.as_mut().unwrap();
        e.items = vec![(true, "milk".into()), (false, "eggs".into()), (false, "bread".into())];
        e.labels = vec!["Home".into(), "Shop".into()];
        e.created.clone_from(&e.labels);
        assert!(n.close_note(Closing::Done));
        assert_eq!(frame(&mut n, &mut s, if arrived { Line::Lost } else { Line::Away }, 0.0), "save");
        s.other(|b| {
            b.notes[0].items = vec![(true, "milk".into()), (false, "eggs".into())];
            (b.notes[0].labels, b.labels) = (vec!["Home".into()], vec!["Home".into()]);
        });
        settle(&mut n, &mut s);
        let a = &s.notes()[0];
        assert_eq!(a["items"], serde_json::json!([[true, "milk"], [false, "eggs"], [false, "bread"]]), "arrived: {arrived}");
        let all: serde_json::Value = serde_json::from_str(&s.book).unwrap();
        assert_eq!((&a["labels"], &all["labels"]), (&serde_json::json!(["Home", "Shop"]), &serde_json::json!(["Home", "Shop"])));
        assert_eq!(s.notes().len(), 2, "no copy");
        all_well(&mut n, &mut s);
    }
}

/// Deleted, undone while nobody answers, and deleted again; the tab is left and shown again before the Undo goes: it is
/// deleted, with what was typed in between.
#[test]
fn notes_typed_then_deleted_twice_and_the_tab_shown_again() {
    for typed in [false, true] {
        let (mut n, mut s) = page();
        delete(&mut n, "a");
        settle(&mut n, &mut s);
        undo(&mut n, "a");
        n.dirty = true;
        assert_eq!(frame(&mut n, &mut s, Line::Away, 2000.0), "restore");
        if typed {
            type_in(&mut n, "a", "typed");
        }
        delete(&mut n, "a");
        s.other(|b| b.notes[1].text = "theirs".into());
        look(&mut n, &s);
        settle(&mut n, &mut s);
        assert_eq!(stored(&s, "a"), is("binned", if typed { "typed" } else { "words" }));
        assert_eq!((s.text("b").as_deref(), s.notes().len(), n.said.as_deref()), (Some("theirs"), 2, None));
        all_well(&mut n, &mut s);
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

/// Typed in a note and deleted before that was saved: the save goes first, and the page knows all of it as its own.
#[test]
fn notes_without_an_answer_a_note_typed_in_and_deleted_at_once_is_the_pages_own() {
    for undo_lost in [false, true] {
        let (mut n, mut s) = page();
        type_in(&mut n, "b", "typed");
        delete(&mut n, "b");
        assert_eq!(settle(&mut n, &mut s), ["save", "bin", "save"]);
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

/// Where a note is on the server and what it says there: what a reload or another tab shows.
pub(super) fn stored(s: &Server, id: &str) -> Option<(String, String)> {
    let word = |v: &serde_json::Value| v.as_str().unwrap().to_string();
    s.notes().iter().find(|n| n["id"] == id).map(|n| (word(&n["state"]), word(&n["text"])))
}

pub(super) fn is(state: &str, text: &str) -> Option<(String, String)> {
    Some((state.into(), text.into()))
}

fn add(n: &mut Notes, id: &str, text: &str) {
    assert!(n.book.as_mut().unwrap().add(id, "", text, "t1"));
    n.dirty = true;
}

/// Typed in a note and deleted at once: the Bin holds the words, whatever happens to the first tries. Also a note the
/// server never had, and two notes.
#[test]
fn notes_typed_then_deleted_the_bin_holds_the_words() {
    use Line::{Away, Fine, Lost};
    for new in [false, true] {
        for two in [false, true] {
            for lines in [vec![], vec![Away], vec![Lost], vec![Away, Lost], vec![Fine, Lost], vec![Fine, Away], vec![Lost, Fine, Lost]] {
                let (mut n, mut s) = page();
                let mut ids = vec!["a"];
                type_in(&mut n, "a", "typed");
                if new {
                    add(&mut n, "c", "typed");
                    ids = vec!["c"];
                }
                if two {
                    type_in(&mut n, "b", "typed");
                    ids.push("b");
                }
                for id in &ids {
                    delete(&mut n, id);
                    n.dirty = true;
                }
                for (i, line) in lines.iter().enumerate() {
                    frame(&mut n, &mut s, *line, 100.0 * i as f64);
                    if *line != Fine {
                        n.sends_now(100.0 * i as f64);
                    }
                }
                settle(&mut n, &mut s);
                for id in ids {
                    assert_eq!(stored(&s, id), is("binned", "typed"), "{id} new {new} two {two}");
                }
                assert!(n.problem().is_none() && !n.unsaved_work() && n.said.is_none(), "{:?} {:?}", n.problem(), n.said);
            }
        }
    }
}

/// The save was on its way already when the note was typed in again and deleted.
#[test]
fn notes_typed_then_deleted_while_an_older_save_is_on_its_way() {
    let (mut n, mut s) = page();
    type_in(&mut n, "a", "first");
    let version = n.version.clone();
    let bytes = n.sends_now(0.0).1.unwrap();
    type_in(&mut n, "a", "first and last");
    delete(&mut n, "a");
    n.dirty = true;
    let a = s.put(&version, bytes);
    answer(&mut n, a);
    settle(&mut n, &mut s);
    assert_eq!(stored(&s, "a"), is("binned", "first and last"));
}

/// The save is refused: the note isn't deleted without its words, that is said, and "Try again" does both.
#[test]
fn notes_typed_then_deleted_a_refused_save_deletes_nothing() {
    for refusal in [Response::Failed("The disk is full.".into()), Response::SignIn(OTHER.into())] {
        let (mut n, mut s) = page();
        type_in(&mut n, "a", "typed");
        delete(&mut n, "a");
        n.dirty = true;
        assert!(n.sends_now(0.0).1.is_some(), "the words go first");
        answer(&mut n, refusal);
        assert!(settle(&mut n, &mut s).is_empty() && n.problem().is_some() && n.unsaved_work());
        assert_eq!(stored(&s, "a"), is("active", "words"));
        n.retry = true;
        settle(&mut n, &mut s);
        assert_eq!(stored(&s, "a"), is("binned", "typed"));
        assert!(n.problem().is_none() && !n.unsaved_work());
    }
    // Somebody else typed in the note: both versions are in the Bin.
    let (mut n, mut s) = page();
    s.other(|b| b.notes[0].text = "theirs".into());
    type_in(&mut n, "a", "typed");
    delete(&mut n, "a");
    n.dirty = true;
    settle(&mut n, &mut s);
    assert_eq!(stored(&s, "a"), is("binned", "theirs"));
    let copy = s.notes().iter().find(|x| x["text"] == "typed").expect("mine").clone();
    assert_eq!((copy["state"].as_str(), copy["title"].as_str()), (Some("binned"), Some("Milk (copy)")));
    assert_eq!(n.said.take().as_deref(), Some("“Milk” was also changed somewhere else. Both versions go to the Bin."));
    all_well(&mut n, &mut s);
}

/// Undo at whatever moment brings back exactly what was typed, to where the note was; also typed in after it.
#[test]
fn notes_typed_then_deleted_undo_brings_the_words_back() {
    for archived in [false, true] {
        for before in 0..4 {
            for more in [false, true] {
                let (mut n, mut s) = page();
                type_in(&mut n, "a", "typed");
                if archived {
                    assert!(n.book.as_mut().unwrap().archive("a", "t1"));
                }
                delete(&mut n, "a");
                n.dirty = true;
                for i in 0..before {
                    frame(&mut n, &mut s, Line::Fine, i.into());
                }
                undo(&mut n, "a");
                n.dirty = true;
                let state = if archived { "archived" } else { "active" };
                assert_eq!(serde_json::to_value(n.book.as_ref().unwrap().get("a").unwrap().state).unwrap(), state, "at once");
                let text = if more { "typed, and more" } else { "typed" };
                type_in(&mut n, "a", text);
                settle(&mut n, &mut s);
                assert_eq!(stored(&s, "a"), is(state, text), "after {before}");
                assert!(n.problem().is_none() && !n.unsaved_work() && n.said.is_none());
            }
        }
    }
}

/// Deleted, undone, typed in and deleted again while the server is away: the answers to the first two don't bring the
/// note back on the wall, and pressing Delete again (or the Undo) does what it says.
#[test]
fn notes_typed_then_deleted_twice_the_bin_holds_the_words() {
    let again = |line| {
        let (mut n, mut s) = page();
        delete(&mut n, "a");
        assert_eq!(frame(&mut n, &mut s, Line::Away, 0.0), "bin");
        undo(&mut n, "a");
        n.dirty = true;
        type_in(&mut n, "a", "typed");
        delete(&mut n, "a");
        n.dirty = true;
        n.sends_now(50.0); // the pause before the next try begins
        for (now, went) in [(100.0, "bin"), (101.0, "restore")] {
            assert_eq!(frame(&mut n, &mut s, Line::Fine, now), went);
        }
        assert_eq!(frame(&mut n, &mut s, line, 102.0), "save");
        (n, s)
    };
    for line in [Line::Away, Line::Lost, Line::Fine] {
        let (mut n, mut s) = again(line);
        let shows = n.book.as_ref().unwrap().get("a").unwrap().state;
        if shows != State::Binned {
            // On the wall again: the person deletes it once more.
            delete(&mut n, "a");
        }
        settle(&mut n, &mut s);
        assert_eq!(stored(&s, "a"), is("binned", "typed"));
        assert_eq!(shows, State::Binned, "it was deleted");
        all_well(&mut n, &mut s);
        let (mut n, mut s) = again(line);
        undo(&mut n, "a");
        n.dirty = true;
        settle(&mut n, &mut s);
        assert_eq!(stored(&s, "a"), is("active", "typed"));
        all_well(&mut n, &mut s);
    }
    // The page asks a second time for a delete that waits: that is no reason to send it without the words.
    let (mut n, mut s) = page();
    type_in(&mut n, "a", "typed");
    delete(&mut n, "a");
    n.queue_op("a", "bin");
    n.dirty = true;
    settle(&mut n, &mut s);
    assert_eq!(stored(&s, "a"), is("binned", "typed"));
}

/// The same, and somebody else deleted the note forever meanwhile: the words typed here are in the Bin.
#[test]
fn notes_typed_then_deleted_twice_and_gone_on_the_server() {
    let (mut n, mut s) = page();
    delete(&mut n, "a");
    assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "bin");
    undo(&mut n, "a");
    n.dirty = true;
    type_in(&mut n, "a", "typed");
    delete(&mut n, "a");
    n.dirty = true;
    s.other(|b| b.notes.retain(|x| x.id != "a"));
    settle(&mut n, &mut s);
    assert_eq!(stored(&s, "a"), is("binned", "typed"));
    all_well(&mut n, &mut s);
}

/// Undone: the answer to the delete doesn't show the note in the Bin again (card 680), so there is nothing to undo there. A
/// second restore sent all the same: no refusal, no stop.
#[test]
fn notes_typed_then_deleted_undone_twice_is_undone_once() {
    let (mut n, mut s) = page();
    delete(&mut n, "a");
    undo(&mut n, "a");
    n.dirty = true;
    assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "bin");
    assert!(!n.book.as_mut().unwrap().restore("a", "t3"), "it isn't in the Bin");
    n.queue_op("a", "restore");
    type_in(&mut n, "a", "typed");
    assert_eq!(settle(&mut n, &mut s), ["restore", "save"]);
    assert_eq!((stored(&s, "a"), n.said.as_ref()), (is("active", "typed"), None));
    all_well(&mut n, &mut s);
}

/// "Delete forever" straight after the delete: gone, and nothing is said about it.
#[test]
fn notes_typed_then_deleted_forever_is_gone() {
    for before in 0..4 {
        let (mut n, mut s) = page();
        type_in(&mut n, "a", "typed");
        delete(&mut n, "a");
        n.dirty = true;
        for i in 0..before {
            frame(&mut n, &mut s, Line::Fine, i.into());
        }
        forget(&mut n, "a");
        settle(&mut n, &mut s);
        assert_eq!((stored(&s, "a"), stored(&s, "b")), (None, is("active", "six")));
        all_well(&mut n, &mut s);
    }
}

pub(super) fn forget(n: &mut Notes, id: &str) {
    n.queue_op(id, "forget");
    assert!(n.book.as_mut().unwrap().delete_forever(id));
    n.dirty = true;
}

/// A label renamed or deleted while a note with it is in the Bin: the server keeps that note as it is, so the page's
/// next save is still known as its own.
#[test]
fn notes_labels_changed_with_a_note_in_the_bin_are_the_pages_own() {
    for cut in [false, true] {
        let (mut n, mut s) = page();
        let book = n.book.as_mut().unwrap();
        assert!(book.add_label("Home") && book.set_label("b", "Home", true, "t1"));
        n.dirty = true;
        settle(&mut n, &mut s);
        delete(&mut n, "b");
        settle(&mut n, &mut s);
        let book = n.book.as_mut().unwrap();
        assert!(if cut { book.delete_label("Home", "t2") } else { book.rename_label("Home", "House", "t2") });
        n.dirty = true;
        settle(&mut n, &mut s);
        type_in(&mut n, "a", "typed");
        assert_eq!(frame(&mut n, &mut s, Line::Lost, 0.0), "save");
        type_in(&mut n, "a", "typed more");
        settle(&mut n, &mut s);
        assert_eq!(s.text("a").as_deref(), Some("typed more"));
        all_well(&mut n, &mut s);
    }
}

/// A person at random, a line that fails at random, and sometimes somebody else. Once everything is quiet the server has
/// every note as the person left it, and somebody else's notes.
#[test]
fn notes_typed_then_deleted_at_random() {
    let mut seed = 419_u64;
    let mut dice = move |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    let mut stayed = 0;
    // Whether the answer to a delete, or to a save that left the note out, was lost.
    let lost = |log: &[String]| log.iter().any(|l| l == "bin lost" || l == "save lost");
    for round in 0..600 {
        let (mut n, mut s) = page();
        let others = round % 4 == 3;
        // (id, state, words) as the person left them; no state: deleted forever.
        let mut want: Vec<(String, Option<State>, String)> =
            vec![("a".into(), Some(State::Active), "words".into()), ("b".into(), Some(State::Active), "six".into())];
        let (mut theirs, mut now, mut log) = (vec![], 0.0, vec![]);
        for step in 0..30 {
            let i = dice(want.len());
            let (id, state) = (want[i].0.clone(), want[i].1);
            // Clicks go by what the page shows. For a moment an answer can show a note in the Bin that was undone.
            let seen = n.book.as_ref().unwrap().get(&id).map(|x| x.state);
            let live = |s: Option<State>| matches!(s, Some(State::Active | State::Archived));
            assert!(live(state) || !live(seen), "round {round}: {id} was deleted and is back on the wall: {log:?}");
            match dice(12) {
                0..=2 if live(state) => {
                    want[i].2 = format!("typed {step}");
                    type_in(&mut n, &id, &want[i].2);
                    log.push(format!("type {id} {step}"));
                }
                3 | 4 if live(seen) => {
                    delete(&mut n, &id);
                    n.dirty = true;
                    want[i].1 = Some(State::Binned);
                    log.push(format!("delete {id}"));
                }
                3..=5 if seen == Some(State::Binned) => {
                    undo(&mut n, &id);
                    n.dirty = true;
                    want[i].1 = Some(n.book.as_ref().unwrap().get(&id).unwrap().state);
                    log.push(format!("undo {id}"));
                }
                // Not while an Undo of it waits: the server refuses that, and the note goes to the Bin.
                6 if state == Some(State::Binned) && seen == state => {
                    forget(&mut n, &id);
                    want[i].1 = None;
                    log.push(format!("forget {id}"));
                }
                // Not while an Undo of it waits: its answer puts the note back where the server has it.
                6 if state == Some(State::Active) && seen == state && n.ops.iter().all(|o| o.note != id) => {
                    assert!(n.book.as_mut().unwrap().archive(&id, "t5"));
                    n.dirty = true;
                    want[i].1 = Some(State::Archived);
                    log.push(format!("archive {id}"));
                }
                7 if want.len() < 5 => {
                    let id = format!("n{step}");
                    add(&mut n, &id, "new");
                    log.push(format!("add {id}"));
                    want.push((id, Some(State::Active), "new".into()));
                }
                8 if others && dice(6) == 0 => {
                    let id = format!("theirs{step}");
                    s.other(|b| assert!(b.add(&id, "", "theirs", "t1")));
                    log.push(format!("add {id}"));
                    theirs.push(id);
                }
                _ => {
                    now += [0.1, 3.0, 40.0][dice(3)];
                    let line = [Line::Fine, Line::Fine, Line::Away, Line::Lost][dice(4)];
                    let went = frame(&mut n, &mut s, line, now);
                    log.push(format!("{went} {}", ["fine", "away", "lost"][line as usize]));
                    // A note deleted forever may stay in the Bin after a lost answer: the person sees it there again.
                    for (id, state, words) in want.iter_mut().filter(|w| w.1.is_none()) {
                        if let Some(x) = n.book.as_ref().unwrap().get(id) {
                            assert!(x.state == State::Binned && lost(&log), "round {round}: {id} {log:?}");
                            (*state, *words) = (Some(State::Binned), x.text.clone());
                            stayed += 1;
                        }
                    }
                }
            }
        }
        settle(&mut n, &mut s);
        for id in theirs {
            assert_eq!(stored(&s, &id), is("active", "theirs"), "round {round}: {log:?}");
        }
        assert!(n.problem().is_none() && !n.unsaved_work(), "round {round}: {:?} {log:?}", n.problem());
        for (id, state, words) in want {
            let there = stored(&s, &id).map(|(st, t)| (serde_json::from_value::<State>(st.into()).unwrap(), t));
            let shown = n.book.as_ref().unwrap().get(&id).map(|x| (x.state, x.text.clone()));
            // Deleted forever after a delete of which the answer was lost: it stays in the Bin, and is shown there as
            // the server has it (words typed right before went with "Delete forever").
            if state.is_none() && shown.as_ref().is_some_and(|(st, _)| *st == State::Binned) && there == shown {
                assert!(lost(&log), "round {round}: {id} {log:?}");
                stayed += 1;
            } else {
                assert_eq!(there, state.map(|st| (st, words)), "round {round}: {id} {log:?}");
            }
        }
    }
    assert!(stayed > 0, "a lost answer to a delete is reached");
}

/// A save that never gets an answer is given up; a large notebook gets the time it needs on a slow line.
#[test]
fn notes_without_an_answer_a_request_ends_by_itself() {
    use super::state::time_for;
    assert_eq!((time_for(0, 0), time_for(25 << 20, 0)), (15_000, 15_000 + 262_144));
    // Longer at every try, so that it gets through in the end; a small one is never kept waiting for that.
    assert_eq!([1, 2, 4, 99].map(|tries| time_for(25 << 20, tries) - 15_000), [2, 4, 16, 16].map(|x| x * 262_144));
    assert_eq!((time_for(0, 99), time_for(usize::MAX >> 5, 99) > 0), (15_000, true));
}

/// Delete and Undo at once, and the answer to the Undo is lost: the note stays out of the Bin.
#[test]
fn notes_without_an_answer_an_undo_right_after_the_delete_holds() {
    for archived in [false, true] {
        let (mut n, mut s) = page();
        if archived {
            assert!(n.book.as_mut().unwrap().archive("b", "t1"));
            n.dirty = true;
            settle(&mut n, &mut s);
        }
        delete(&mut n, "b");
        undo(&mut n, "b");
        n.dirty = true;
        assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "bin");
        assert_eq!(frame(&mut n, &mut s, Line::Lost, 0.0), "restore");
        settle(&mut n, &mut s);
        assert_eq!(stored(&s, "b"), is(if archived { "archived" } else { "active" }, "six"));
        all_well(&mut n, &mut s);
    }
}

/// Somebody else's words in a note deleted here are the only thing the page doesn't have: it has them after its next save.
#[test]
fn notes_two_pages_a_deleted_notes_other_words_are_shown() {
    let (mut n, mut s) = page();
    s.other(|b| b.notes[0].text = "theirs".into());
    delete(&mut n, "a");
    settle(&mut n, &mut s);
    // Typed and taken back: the save carries what the server has in every other note.
    type_in(&mut n, "b", "six");
    settle(&mut n, &mut s);
    assert_eq!((n.problem(), n.unsaved_work()), (None, false));
    undo(&mut n, "a");
    type_in(&mut n, "b", "typed");
    settle(&mut n, &mut s);
    assert_eq!((stored(&s, "a"), stored(&s, "b")), (is("active", "theirs"), is("active", "typed")));
    all_well(&mut n, &mut s);
}
