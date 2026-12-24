//! Card 545: every way out of an open note saves what was typed, exactly as Done does. When it can't be
//! saved the person stays or is asked, and the text is still there.

use egui_kittest::{Harness, kittest::Queryable};

use super::book::{Notebook, State};
use super::state::{Editor, Leave, Notes, Response, ShelfRow};

const TYPED: &str = "words typed just now";

fn row(id: &str) -> ShelfRow {
    ShelfRow { id: id.into(), name: format!("{id}.notes"), count: Some(1), role: "owner".into(), owner: "me".into(), state: "ok".into() }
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

/// The bytes that go to the server now hold the text, once.
fn sends_it(n: &mut Notes) {
    assert_eq!(n.next_send(false), (None, true), "a save goes");
    let sent = String::from_utf8(n.begin_save().unwrap()).unwrap();
    assert_eq!(sent.matches(TYPED).count(), 1, "{sent}");
    (n.pending, n.error) = (true, None);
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
    n.draft_text = TYPED.into();
    assert!(!leave(&mut n, Leave::Drive));
    assert!(n.draft_text.is_empty());
    sends_it(&mut n);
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
            assert!(n.editor.is_none() && n.said.is_some());
            let new: Vec<_> = n.book.as_ref().unwrap().notes.iter().filter(|x| x.id != "a").collect();
            assert_eq!(new.iter().map(|x| (x.title.as_str(), x.text.as_str(), x.state)).collect::<Vec<_>>(), [("Milk", TYPED, State::Active)]);
            sends_it(&mut n);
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
    n.draft_text = TYPED.into();
    assert!(!leave(&mut n, Leave::Drive) && n.confirm_close.is_some());
    assert_eq!(n.draft_text, TYPED);
    let mut n = full();
    assert!(n.book.as_mut().unwrap().bin("a", "t2"));
    assert!(!leave(&mut n, Leave::Drive) && n.confirm_close.is_some());
    assert_eq!(n.editor.as_ref().map(|e| e.text.as_str()), Some(TYPED));
}
