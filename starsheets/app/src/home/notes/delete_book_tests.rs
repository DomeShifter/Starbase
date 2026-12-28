//! Card 700: "Delete notebook" moves the notebook to the Notes Bin with everything that was typed in it.

use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

use super::state::{Leave, Notes, Response, ShelfRow, Todo};
use super::unsaved_tests::{Line, Server, frame, page, settle, type_in};

fn mine() -> (Notes, Server) {
    let (mut n, s) = page();
    n.shelf.rows =
        vec![ShelfRow { id: "f1".into(), name: "Work".into(), count: None, role: "owner".into(), owner: String::new(), state: String::new() }];
    (n, s)
}

/// "Delete notebook" is pressed in the Notebook menu.
fn press(n: Notes) -> Harness<'static, Notes> {
    let mut h = Harness::builder().with_size(egui::vec2(900.0, 700.0)).build_ui_state(
        |ui, n: &mut Notes| {
            n.body(ui, &[], true, false);
        },
        n,
    );
    h.run_steps(3);
    h.get_by_label("Notebook").click();
    h.run_steps(3);
    h.get_by_label("Delete notebook").click();
    h.run_steps(3);
    h
}

fn asked(n: &Notes) -> bool {
    n.todo.contains(&Todo::Delete("f1".into()))
}

fn reply(n: &mut Notes, status: u16, v: serde_json::Value) {
    n.todo.clear();
    n.take_answers(vec![("f1".into(), Response::Reply("delete", status, v))]);
}

/// Words that aren't saved yet, in a note or in the "Take a note" box, or in a save that is on its way: the notebook is
/// deleted once the server has them, so the Bin has them too.
#[test]
fn notes_delete_notebook_waits_for_what_was_typed() {
    for case in 0..3 {
        let (mut n, mut s) = mine();
        let mut out = None;
        match case {
            0 => type_in(&mut n, "a", "typed"),
            1 => n.draft_text = "typed".into(),
            _ => {
                type_in(&mut n, "a", "typed");
                out = Some((n.version.clone(), n.sends_now(1.0).1.unwrap()));
            }
        }
        let mut h = press(n);
        let n = h.state_mut();
        assert!(!asked(n), "case {case}: not before the words are saved");
        if let Some((version, bytes)) = out {
            let saved = s.put(&version, bytes);
            n.take_answers(vec![("f1".into(), saved)]);
        }
        settle(n, &mut s);
        assert!(asked(n), "case {case}: then it goes");
        assert_eq!(n.todo.iter().filter(|t| matches!(t, Todo::Delete(_))).count(), 1, "once");
        assert!(s.notes().iter().any(|x| x["text"] == "typed"), "case {case}");
        reply(n, 200, serde_json::json!({ "bin": "k9" }));
        assert!(n.book.is_none() && n.book_undo.is_some() && !n.unsaved_work());
    }
}

/// Between the click and the answer nothing can be typed that the Bin wouldn't have. Refused, or no answer: the notebook
/// is there again.
#[test]
fn notes_delete_notebook_takes_no_words_while_it_is_out() {
    for status in [403, 500, 0] {
        let (n, mut s) = mine();
        let mut h = press(n);
        assert!(asked(h.state()), "nothing unsaved: at once");
        assert!(h.query_by_label("Notebook").is_none());
        assert_eq!(h.query_all_by(|n| n.role() == Role::MultilineTextInput).count(), 0, "no box for a new note");
        h.get_by_label_contains("Deleting");
        reply(h.state_mut(), status, serde_json::json!({ "error": "Not allowed." }));
        h.run_steps(3);
        h.get_by_label("Notebook");
        assert_eq!(h.query_all_by(|n| n.role() == Role::MultilineTextInput).count(), 1);
        assert!(h.state().book.is_some() && !h.state().unsaved_work());
        type_in(h.state_mut(), "a", "typed after");
        settle(h.state_mut(), &mut s);
        assert_eq!(s.text("a").as_deref(), Some("typed after"));
    }
}

/// The words can't be saved: the notebook is not deleted, now or later, and that is said.
#[test]
fn notes_delete_notebook_is_given_up_when_the_words_cannot_be_saved() {
    for line in [Line::Fine, Line::Away] {
        let (mut n, mut s) = mine();
        s.says = Some(500);
        s.other(|b| b.notes[0].text = "theirs".into());
        type_in(&mut n, "a", "typed");
        let mut h = press(n);
        let n = h.state_mut();
        n.said = None;
        assert_eq!(frame(n, &mut s, line, 1.0), "save");
        n.sends_now(1.5);
        assert!(n.said.take().is_some_and(|w| w.contains("wasn't deleted")));
        h.run_steps(3);
        h.get_by_label("Notebook");
        assert_eq!(h.query_all_by(|n| n.role() == Role::MultilineTextInput).count(), 1);
        let n = h.state_mut();
        s.says = None;
        n.retry = true;
        settle(n, &mut s);
        assert!(!asked(n) && !n.unsent(), "saved later: still not deleted");
        assert!(s.notes().iter().any(|x| x["text"] == "typed"));
    }
}

/// Leaving Notes right after the click: the page goes once the words are saved and the delete was sent.
#[test]
fn notes_delete_notebook_then_leaving_still_deletes_it() {
    let (mut n, mut s) = mine();
    type_in(&mut n, "a", "typed");
    let mut h = press(n);
    let n = h.state_mut();
    let mut exit = Some(Leave::Drive);
    assert!(n.hold_leave(&mut exit).is_none() && exit.is_none(), "waits");
    assert_eq!(frame(n, &mut s, Line::Fine, 1.0), "save");
    assert!(n.hold_leave(&mut None).is_none() || asked(n), "not before the delete goes");
    frame(n, &mut s, Line::Fine, 2.0);
    assert!(asked(n));
    assert!(n.hold_leave(&mut None).is_none(), "asked for, not sent yet");
    n.todo.clear();
    assert!(n.hold_leave(&mut None).is_some());
}
