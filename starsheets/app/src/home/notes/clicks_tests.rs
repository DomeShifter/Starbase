//! Card 700: a refusal stops no save; "Delete forever" is the owner's, names the note and reaches only what was in the
//! Bin when it asked; a label on notes is not deleted in one click; and nothing typed after Create lands in the
//! notebook that is being left.

use super::book::{MAX_NOTES, Notebook, State, View};
use super::state::{ItemOp, LabelsUi, NOT_LISTED, Notes, Response, Todo, UNREACHABLE, Words};
use super::unsaved_tests::{Line, Server, all_well, answer, delete, frame, page, settle, type_in, undo};
use crate::house;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::{Value, json};

type H = Harness<'static, Notes>;

/// The notebook as the app draws it (app.rs is the browser's).
pub(super) fn draw(n: Notes) -> H {
    let mut h = Harness::builder().with_size(egui::vec2(900.0, 1400.0)).with_accessibility_check(false).build_ui_state(
        |ui, n: &mut Notes| {
            let books = n.shelf.mine();
            n.body(ui, &books, true, false);
            n.edit_ui(ui.ctx());
            n.labels_ui(ui.ctx());
        },
        n,
    );
    h.run_steps(4);
    h
}

pub(super) fn drawn(h: &H, target: &str) -> bool {
    house::target_drawn(&h.ctx, target).is_some()
}

pub(super) fn press(h: &mut H, target: &str) {
    let pos = house::target_drawn(&h.ctx, target).unwrap_or_else(|| panic!("{target} is not on the page")).center();
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false] {
        let button = egui::PointerButton::Primary;
        h.input_mut().events.push(egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() });
        h.run_steps(3);
    }
}

fn row(id: &str, role: &str) -> Value {
    json!({ "id": id, "name": format!("{id}.notes"), "role": role, "owner": "", "state": "ok", "notes": 2 })
}

fn list(n: &mut Notes, rows: &[Value]) {
    n.reply("list", 200, &json!({ "state": "ok", "rows": rows }));
}

/// The page and its server, with `role` in the notebook and "b" in the Bin, which is on screen.
fn bin_page(role: &str) -> (Notes, Server) {
    let (mut n, mut s) = page();
    list(&mut n, &[row("f1", role)]);
    delete(&mut n, "b");
    settle(&mut n, &mut s);
    n.view = View::Bin;
    (n, s)
}

/// Another tab: `id` is restored (if it is in the Bin) and deleted (again).
fn deleted_elsewhere(s: &mut Server, id: &str) {
    for what in ["restore", "bin"] {
        s.op(&ItemOp { note: id.into(), what, binned: None, words: Words::Saved });
    }
}

#[test]
fn notes_clicks_a_refusal_is_said_and_stops_no_save() {
    for (what, status) in [("restore", 409), ("restore", 500), ("create", 403), ("delete", 403), ("delete", 500), ("forever", 403), ("rename", 409)] {
        let (mut n, mut s) = page();
        n.reply(what, status, &json!({ "error": "Not allowed." }));
        assert_eq!(n.said.as_deref(), Some("Not allowed."), "{what} {status}");
        type_in(&mut n, "a", "typed");
        assert_eq!(settle(&mut n, &mut s), ["save"], "{what} {status}");
        assert_eq!(s.text("a").as_deref(), Some("typed"));
        all_well(&mut n, &mut s);
    }
}

/// A refusal doesn't take away the words of a save that failed.
#[test]
fn notes_clicks_a_refusal_leaves_a_failed_save_said() {
    let (mut n, mut s) = page();
    s.says = Some(500);
    type_in(&mut n, "a", "typed");
    n.sends_now(0.0);
    answer(&mut n, Response::Failed("The disk is full.".into()));
    n.reply("delete", 403, &json!({ "error": "Not allowed." }));
    assert_eq!((n.problem(), n.said.as_deref()), (Some("The disk is full."), Some("Not allowed.")));
}

#[test]
fn notes_clicks_delete_forever_is_only_there_for_the_owner() {
    for (role, owner) in [("owner", true), ("edit", false)] {
        let h = draw(bin_page(role).0);
        assert!(drawn(&h, "notes:card:0:restore"), "{role}");
        assert_eq!((drawn(&h, "notes:card:0:forever"), drawn(&h, "notes:empty-bin")), (owner, owner), "{role}");
    }
}

/// The notebook is somebody else's by the time of the answer: said, nothing deleted, and typing is still saved.
#[test]
fn notes_clicks_no_longer_the_owner_stops_no_save() {
    let (n, mut s) = bin_page("owner");
    let mut h = draw(n);
    press(&mut h, "notes:card:0:forever");
    list(h.state_mut(), &[row("f1", "edit")]);
    h.run_steps(2);
    press(&mut h, "notes:confirm:ok");
    let says = starbase_design::ui::message_bar::current(&h.ctx).map(|m| m.text);
    assert_eq!(says.as_deref(), Some("Only the owner of this notebook can delete it forever."));
    let mut n = h.into_state();
    assert_eq!(n.error, None);
    type_in(&mut n, "a", "typed");
    assert_eq!(settle(&mut n, &mut s), ["save"]);
    assert!(s.binned("b"));
    all_well(&mut n, &mut s);
}

/// Deleted again elsewhere since this page saw it: that later delete stays, and the note is in the Bin here again.
#[test]
fn notes_clicks_delete_forever_does_not_reach_a_later_delete() {
    for button in ["notes:card:0:forever", "notes:empty-bin"] {
        let (n, mut s) = bin_page("owner");
        deleted_elsewhere(&mut s, "b");
        let mut h = draw(n);
        press(&mut h, button);
        press(&mut h, "notes:confirm:ok");
        let mut n = h.into_state();
        assert!(n.book.as_ref().unwrap().get("b").is_none(), "gone here at once");
        assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "forget");
        assert!(s.binned("b"), "{button}: the later delete is kept");
        assert!(n.said.is_some(), "and that is said");
        let back = n.book.as_ref().unwrap().get("b").expect("shown again");
        assert_eq!((back.state, back.text.as_str(), back.extra["binned"].as_str()), (State::Binned, "six", Some("delete 2")));
    }
}

/// This page is offline while the note is deleted forever here, and written in and deleted on another page: `clicks`
/// (after "b" was deleted and seen in the Bin, if they begin with its Undo) never reach that later delete.
#[test]
fn notes_clicks_delete_forever_offline_does_not_reach_a_later_delete() {
    let clicks: [&[&str]; 4] = [&["bin", "forget"], &["restore", "bin", "forget"], &["bin", "restore", "bin", "forget"], &["bin"]];
    for clicks in clicks {
        for still_there in [false, true] {
            let shown = clicks[0] == "restore";
            let (mut n, mut s) = if shown { bin_page("owner") } else { page() };
            // The other page: out of the Bin, written in, and deleted (or not yet).
            let op = |what| ItemOp { note: "b".into(), what, binned: None, words: Words::Saved };
            if shown {
                s.op(&op("restore"));
            }
            s.other(|b| b.notes.iter_mut().find(|x| x.id == "b").unwrap().text = "theirs".into());
            if !still_there {
                s.op(&op("bin"));
            } else if !shown {
                continue; // a delete made here is this page's own
            }
            for what in clicks {
                match *what {
                    "bin" => delete(&mut n, "b"),
                    "restore" => undo(&mut n, "b"),
                    _ => {
                        n.queue_op("b", "forget");
                        assert!(n.book.as_mut().unwrap().delete_forever("b"));
                        n.dirty = true;
                    }
                }
            }
            settle(&mut n, &mut s);
            let when = format!("{clicks:?}, still there: {still_there}");
            assert!(s.binned("b") && s.book.contains("theirs"), "{when}: {}", s.book);
            let b = n.book.as_ref().unwrap().get("b").unwrap_or_else(|| panic!("{when}: not shown"));
            assert_eq!((b.state, b.text.as_str()), (State::Binned, "theirs"), "{when}: as the server has it");
            assert!(n.ops.is_empty() && (n.said.is_some() || clicks == ["bin"]), "{when}: and that is said");
        }
    }
}

/// The answer to this page's own delete was lost: whose it was can't be told, so the note stays in the Bin, and a second
/// "Delete forever" takes it.
#[test]
fn notes_clicks_delete_forever_after_a_lost_answer_stays_in_the_bin() {
    let (mut n, mut s) = page();
    for again in [false, true] {
        if !again {
            delete(&mut n, "b");
            assert_eq!(frame(&mut n, &mut s, Line::Lost, 0.0), "bin");
        }
        n.queue_op("b", "forget");
        assert!(n.book.as_mut().unwrap().delete_forever("b"));
        n.dirty = true;
        settle(&mut n, &mut s);
        assert_eq!((s.binned("b"), n.book.as_ref().unwrap().get("b").is_some()), (!again, !again));
        assert_eq!(n.said.take().is_some(), !again);
        assert!(n.problem().is_none() && !n.unsaved_work(), "{:?}", n.problem());
    }
}

/// Straight after the delete: the time that its answer brings is the one that is named.
#[test]
fn notes_clicks_delete_forever_right_after_the_delete_goes() {
    let (mut n, mut s) = page();
    list(&mut n, &[row("f1", "owner")]);
    delete(&mut n, "b");
    n.view = View::Bin;
    let mut h = draw(n);
    press(&mut h, "notes:card:0:forever");
    press(&mut h, "notes:confirm:ok");
    let mut n = h.into_state();
    assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "bin");
    assert_eq!(n.ops, [ItemOp { note: "b".into(), what: "forget", binned: Some("delete 1".into()), words: Words::Saved }]);
    settle(&mut n, &mut s);
    assert!(!s.binned("b") && s.text("b").is_none() && n.said.is_none());
    all_well(&mut n, &mut s);
}

#[test]
fn notes_clicks_empty_bin_takes_what_was_there_when_it_asked() {
    let (n, mut s) = bin_page("owner");
    let mut h = draw(n);
    press(&mut h, "notes:empty-bin");
    delete(h.state_mut(), "a");
    h.run_steps(2);
    press(&mut h, "notes:confirm:ok");
    let mut n = h.into_state();
    settle(&mut n, &mut s);
    assert!(s.binned("a") && !s.binned("b") && s.text("b").is_none(), "{}", s.book);
    assert_eq!(n.book.as_ref().unwrap().count(State::Binned), 1);
}

#[test]
fn notes_clicks_delete_forever_names_the_note() {
    let long = "a very long first line which goes on and on and on, further than any title";
    for (title, text, asks) in [
        ("Eggs", "six", "Delete “Eggs” forever?".to_string()),
        ("", "six of them\nand milk", "Delete “six of them…” forever?".into()),
        ("", long, format!("Delete “{}…” forever?", &long[..40])),
    ] {
        let (mut n, _s) = bin_page("owner");
        let b = n.book.as_mut().unwrap().notes.iter_mut().find(|x| x.id == "b").unwrap();
        (b.title, b.text) = (title.into(), text.into());
        let mut h = draw(n);
        press(&mut h, "notes:card:0:forever");
        assert!(h.query_by_label(&asks).is_some(), "{asks}");
    }
}

/// The labels "Home" (on `notes` notes, one of them archived, and on one in the Bin) and "Spare" (on none).
fn labelled(notes: usize) -> Notes {
    let mut book = Notebook::default();
    assert!(book.add_label("Home") && book.add_label("Spare") && book.add("bin", "Old", "", "t1") && book.set_label("bin", "Home", true, "t1"));
    assert!(book.bin("bin", "t2"));
    for i in 0..notes {
        let id = format!("n{i}");
        assert!(book.add(&id, &id, "", "t1") && book.set_label(&id, "Home", true, "t1"));
    }
    assert!(book.archive("n0", "t2"));
    let rows = book.labels.iter().map(|l| (l.clone(), l.clone())).collect();
    Notes { id: "f1".into(), writable: true, book: Some(book), labels_ui: Some(LabelsUi { rows, ..LabelsUi::default() }), ..Notes::default() }
}

#[test]
fn notes_clicks_a_label_on_notes_asks_before_it_goes() {
    for (notes, line) in [(1, "It comes off 1 note. The note stays."), (3, "It comes off 3 notes. The notes stay.")] {
        for yes in [false, true] {
            let mut h = draw(labelled(notes));
            press(&mut h, "notes:label-row:0:delete");
            assert_eq!(h.state().book.as_ref().unwrap().labels, ["Home", "Spare"], "not in one click");
            assert!(h.query_by_label("Delete the label “Home”?").is_some() && h.query_by_label(line).is_some(), "{line}");
            press(&mut h, if yes { "notes:label-delete:ok" } else { "notes:label-delete:cancel" });
            let n = h.state();
            let book = n.book.as_ref().unwrap();
            let on = book.notes.iter().filter(|x| x.state != State::Binned && x.labels == ["Home"]).count();
            assert_eq!((book.labels.len(), on, n.dirty), if yes { (1, 0, true) } else { (2, notes, false) });
            assert_eq!(book.notes.len(), notes + 1, "every note stays");
            assert!(drawn(&h, "notes:labels-done"), "back in the list of labels");
        }
    }
}

#[test]
fn notes_clicks_a_label_on_no_note_goes_at_once() {
    let mut h = draw(labelled(1));
    // Spoken by name: every row has the same two.
    for name in ["Name of label Home", "Delete label Home", "Name of label Spare", "Delete label Spare"] {
        assert!(h.query_by_label(name).is_some(), "{name}");
    }
    press(&mut h, "notes:label-row:1:delete");
    assert_eq!(h.state().book.as_ref().unwrap().labels, ["Home"]);
}

const OPENING: &str = "Opening your notebook…";

/// From Create's (or Restore's) answer until the notebook is there, nothing can be typed in the old one.
#[test]
fn notes_clicks_a_made_notebook_takes_the_old_ones_place_at_once() {
    for what in ["create", "restore"] {
        let (mut n, mut s) = page();
        list(&mut n, &[row("f1", "owner")]);
        super::box_tests::type_box(&mut n, "typed before");
        n.reply(what, if what == "create" { 201 } else { 200 }, &json!({ "id": "f2" }));
        assert!(
            super::box_tests::box_says(&n).is_none() && n.book.as_ref().unwrap().notes[0].text == "typed before",
            "{what}: kept where it was typed"
        );
        let mut h = draw(n);
        let away = |h: &H| h.query_by_label(OPENING).is_some() && !drawn(h, "notes:new-text") && !drawn(h, "notes:card:0");
        assert!(away(&h), "{what}: while the list is asked for");
        list(h.state_mut(), &[row("f1", "owner"), row("f2", "owner")]);
        h.run_steps(2);
        assert!(h.state().todo.contains(&Todo::Open("f2".into())) && away(&h), "the list is here");
        // What the browser side does with it.
        h.state_mut().todo.clear();
        h.state_mut().pending_open = h.state().shelf.row("f2").cloned();
        h.run_steps(2);
        assert!(away(&h) && h.state_mut().take_open().is_none(), "what was typed is saved first");
        assert_eq!(settle(h.state_mut(), &mut s), ["save"]);
        assert_eq!(h.state_mut().take_open().map(|r| r.id).as_deref(), Some("f2"));
        assert!(s.book.contains("typed before"));
    }
}

/// A list asked for before Create (after a rename, say) is answered after it: the made notebook opens all the same. If
/// it is in no list, the one that is open stays: never another.
#[test]
fn notes_clicks_an_older_list_opens_no_other_notebook() {
    for listed in [true, false] {
        let (mut n, _s) = page();
        let rows = [row("f0", "owner"), row("f1", "owner"), row("f2", "owner")];
        list(&mut n, &rows[..2]);
        n.last_used = Some("f0".into());
        n.reply("create", 201, &json!({ "id": "f2" }));
        n.todo.clear();
        list(&mut n, &rows[..2]);
        assert!(n.opens_another() && n.todo == [Todo::List], "asked once more: {:?}", n.todo);
        n.todo.clear();
        list(&mut n, &rows[..if listed { 3 } else { 2 }]);
        let opens: Vec<_> = n.todo.iter().filter(|t| matches!(t, Todo::Open(_))).cloned().collect();
        assert_eq!(opens, if listed { vec![Todo::Open("f2".into())] } else { vec![] });
        assert_eq!((n.opens_another(), n.said.as_deref()), (listed, (!listed).then_some(NOT_LISTED)));
    }
}

/// The list can't be had, or the old notebook can't be saved: it is back, with what was typed, and stays.
#[test]
fn notes_clicks_the_old_notebook_is_back_if_the_new_one_cannot_open() {
    for case in ["list", "save"] {
        let (mut n, mut s) = page();
        let rows = [row("f1", "owner"), row("f2", "owner")];
        list(&mut n, &rows[..1]);
        super::box_tests::type_box(&mut n, "typed before");
        n.reply("create", 201, &json!({ "id": "f2" }));
        n.todo.clear();
        if case == "list" {
            // Perhaps that was the answer to an older call: asked once more.
            n.reply("list", 0, &Value::Null);
            assert!(n.said.is_none() && n.opens_another() && n.todo == [Todo::List]);
            n.todo.clear();
            n.reply("list", 503, &Value::Null);
            assert_eq!(n.said.as_deref(), Some(UNREACHABLE));
        } else {
            list(&mut n, &rows);
            n.todo.clear();
            n.pending_open = n.shelf.row("f2").cloned();
            assert!(n.sends_now(0.0).1.is_some());
            answer(&mut n, Response::Failed("The disk is full.".into()));
            assert!(n.take_open().is_none());
        }
        let mut h = draw(n);
        assert!(h.query_by_label(OPENING).is_none() && drawn(&h, "notes:new-text") && drawn(&h, "notes:card:0"), "{case}: the old one is back");
        let n = h.state_mut();
        // Later, somebody is typing here: the list no longer takes them away.
        list(n, &rows);
        assert!(!n.todo.iter().any(|t| matches!(t, Todo::Open(_))), "{case}");
        n.retry = true;
        settle(n, &mut s);
        assert!(s.book.contains("typed before"), "{case}");
    }
}

/// The old notebook is full: the words stay in the box, on screen, and no other notebook takes their place.
#[test]
fn notes_clicks_words_that_fit_nowhere_keep_their_notebook() {
    let (mut n, _s) = page();
    list(&mut n, &[row("f1", "owner")]);
    let one = n.book.as_ref().unwrap().notes[0].clone();
    n.book.as_mut().unwrap().notes = (0..MAX_NOTES).map(|i| super::book::Note { id: format!("n{i}"), ..one.clone() }).collect();
    super::box_tests::type_box(&mut n, "typed before");
    n.reply("create", 201, &json!({ "id": "f2" }));
    assert!(n.said.is_some() && super::box_tests::box_says(&n).as_deref() == Some("typed before"));
    assert!(n.todo.contains(&Todo::List), "the new one is in the side menu");
    list(&mut n, &[row("f1", "owner"), row("f2", "owner")]);
    assert!(!n.todo.iter().any(|t| matches!(t, Todo::Open(_))), "and this one stays");
}

/// Two windows side by side are never hidden: opening a note asks what others wrote in it.
#[test]
fn notes_clicks_opening_a_note_asks_for_the_notebook_again() {
    let (n, _) = page();
    let mut h = draw(n);
    assert!(!h.state().look);
    press(&mut h, "notes:card:0:title");
    assert!(h.state().editor.is_some() && h.state().may_look());
}
