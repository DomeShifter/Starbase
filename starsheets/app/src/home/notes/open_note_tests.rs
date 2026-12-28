//! Card 700: the note that is open while somebody else changes the notebook. What isn't put into the notebook then is
//! measured against the note as it was when it was typed: Done finds their words, and both are kept.

use super::book::{Item, MAX_TEXT, Notebook, State};
use super::state::{Closing, Editor, ItemOp, Notes, Response, Words};
use super::unsaved_tests::{Line, Server, all_well, answer, delete, done, forget, frame, is, look, open_note, page, settle, stored, type_in, undo};

/// Theirs reaches this page: its tab is shown again, or a save of it is refused.
fn theirs_arrive(n: &mut Notes, s: &mut Server, refused: bool) {
    if refused {
        type_in(n, "b", "typed");
        settle(n, s);
    } else {
        look(n, s);
    }
}

fn e(n: &mut Notes) -> &mut Editor {
    n.editor.as_mut().expect("the note is open")
}

/// Every note that isn't in the Bin: its text, or its rows with a slash between.
fn texts(s: &Server) -> Vec<String> {
    let b = Notebook::parse(s.book.as_bytes()).unwrap();
    let rows = |items: &[Item]| items.iter().map(|i| i.1.clone()).collect::<Vec<_>>().join("/");
    b.notes.iter().filter(|x| x.state != State::Binned).map(|x| if x.is_list() { rows(&x.items) } else { x.text.clone() }).collect()
}

fn has(s: &Server, all: &[&str]) {
    for w in all {
        assert!(texts(s).iter().any(|t| t == w), "{w} is there: {:?}", texts(s));
    }
}

fn told(n: &mut Notes) {
    let said = n.said.take();
    assert!(said.as_deref().is_some_and(|w| w.contains("Both are kept")), "{said:?}");
}

const LONG: usize = MAX_TEXT + 1;

/// The open note is empty for a moment, or too long to keep, when their line arrives: once or twice.
#[test]
fn notes_open_emptied_or_too_long_keeps_their_line() {
    for case in 0..8 {
        let (refused, long, twice) = (case & 1 != 0, case & 2 != 0, case & 4 != 0);
        let (mut n, mut s) = page();
        n.book.as_mut().unwrap().notes[0].title.clear();
        n.dirty = true;
        settle(&mut n, &mut s);
        open_note(&mut n, "a");
        e(&mut n).text = if long { "x".repeat(LONG) } else { String::new() };
        s.other(|b| b.notes[0].text = "words\ntheirs".into());
        theirs_arrive(&mut n, &mut s, refused);
        let left = e(&mut n).text.chars().count();
        assert_eq!((left, n.book.as_ref().unwrap().notes.len()), (if long { LONG } else { 0 }, 2), "case {case}: as typed, and no copy yet");
        e(&mut n).text = "mine".into();
        if twice {
            s.other(|b| b.notes.iter_mut().find(|x| x.id == "b").unwrap().colour = Some("green".into()));
            look(&mut n, &s);
        }
        done(&mut n, &mut s);
        has(&s, &["words\ntheirs", "mine"]);
        assert_eq!(texts(&s).len(), 3, "case {case}: {:?}", texts(&s));
        told(&mut n);
    }
}

/// Emptied and left like that: a note with their new line doesn't go to the Bin for it, and that is said.
#[test]
fn notes_open_emptied_and_done_leaves_their_line() {
    let (mut n, mut s) = page();
    open_note(&mut n, "a");
    (e(&mut n).title, e(&mut n).text) = Default::default();
    s.other(|b| b.notes[0].text = "words\ntheirs".into());
    look(&mut n, &s);
    done(&mut n, &mut s);
    assert_eq!(stored(&s, "a"), is("active", "words\ntheirs"));
    assert!(n.said.take().is_some_and(|w| w.contains("“Milk”")));
    all_well(&mut n, &mut s);
}

/// "eggs" stands in "List item", not entered, when they make the list a text, or add a row.
#[test]
fn notes_open_a_row_not_entered_stays() {
    for text in [true, false] {
        let (mut n, mut s) = page();
        assert!(n.book.as_mut().unwrap().add_list("l", "Shop", &[(false, "bread".into())], "t1"));
        n.dirty = true;
        settle(&mut n, &mut s);
        open_note(&mut n, "l");
        e(&mut n).new_item = "eggs".into();
        s.other(|b| {
            if text {
                assert!(b.edit("l", "Shop", "bread as text", "t2"));
            } else {
                b.notes[0].items.push((false, "butter".into()));
            }
        });
        look(&mut n, &s);
        assert_eq!(e(&mut n).new_item, "eggs");
        done(&mut n, &mut s);
        if text {
            has(&s, &["bread as text", "bread/eggs"]);
            told(&mut n);
        } else {
            assert_eq!(texts(&s).len(), 3, "one list: {:?}", texts(&s));
            let list = &texts(&s)[0];
            assert!(["bread", "butter", "eggs"].iter().all(|w| list.contains(w)), "{list}");
        }
    }
}

/// They delete the note that is open here and bring it back, perhaps with new words: what was typed meanwhile stays.
#[test]
fn notes_open_deleted_and_put_back_keeps_what_was_typed() {
    for case in 0..4 {
        let (refused, wrote) = (case & 1 != 0, case & 2 != 0);
        let (mut n, mut s) = page();
        open_note(&mut n, "a");
        s.other(|b| assert!(b.bin("a", "t2")));
        look(&mut n, &s);
        assert_eq!(n.book.as_ref().unwrap().get("a").unwrap().state, State::Binned);
        e(&mut n).text = "typed here".into();
        s.other(|b| {
            assert!(b.restore("a", "t3"));
            b.clear_bin_fields("a");
            if wrote {
                b.notes[0].text = "theirs".into();
            }
        });
        theirs_arrive(&mut n, &mut s, refused);
        assert_eq!(e(&mut n).text, "typed here", "case {case}");
        done(&mut n, &mut s);
        has(&s, if wrote { &["typed here", "theirs"] } else { &["typed here"] });
        assert_eq!(texts(&s).len(), if wrote { 3 } else { 2 }, "case {case}: {:?}", texts(&s));
    }
}

/// Deleted, or archived, in the dialog after their words came in under it: nothing of either is lost.
#[test]
fn notes_open_delete_and_archive_take_both() {
    for (how, state) in [(Closing::Delete, "binned"), (Closing::Archive, "archived")] {
        let (mut n, mut s) = page();
        open_note(&mut n, "a");
        (e(&mut n).title, e(&mut n).text) = Default::default();
        s.other(|b| b.notes[0].text = "theirs".into());
        look(&mut n, &s);
        e(&mut n).text = "mine".into();
        assert!(n.close_note(how));
        settle(&mut n, &mut s);
        let notes = s.notes();
        for w in ["theirs", "mine"] {
            assert!(notes.iter().any(|x| x["text"] == w && x["state"] == state), "{how:?} {w}: {notes:?}");
        }
        assert!(n.said.take().is_some());
        all_well(&mut n, &mut s);
    }
}

/// "Both are kept" is said when the server has both, not before.
#[test]
fn notes_open_a_copy_is_told_once_it_is_saved() {
    for lost in [false, true] {
        let (mut n, mut s) = page();
        s.other(|b| b.notes[0].text = "theirs".into());
        type_in(&mut n, "a", "typed");
        assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "save");
        assert!(n.said.is_none(), "refused, and the copy is only here");
        assert_eq!(frame(&mut n, &mut s, if lost { Line::Lost } else { Line::Away }, 1.0), "save");
        assert!(n.said.is_none(), "no answer");
        settle(&mut n, &mut s);
        told(&mut n);
        has(&s, &["theirs", "typed"]);
        all_well(&mut n, &mut s);
        assert!(n.said.is_none(), "once");
    }
}

/// Undone here and on the other page too: it is back, that is all.
#[test]
fn notes_open_undone_on_both_pages_makes_no_copy() {
    let (mut n, mut s) = page();
    delete(&mut n, "a");
    settle(&mut n, &mut s);
    undo(&mut n, "a");
    type_in(&mut n, "a", "typed");
    s.other(|b| {
        assert!(b.restore("a", "t3"));
        b.clear_bin_fields("a");
    });
    settle(&mut n, &mut s);
    assert_eq!((texts(&s), n.said.take()), (vec!["typed".to_string(), "six".into()], None));
    all_well(&mut n, &mut s);
}

/// Several notes at once: the words say where they are, and name them.
#[test]
fn notes_open_several_notes_are_told_as_they_are() {
    // Deleted here with words of theirs in both: "Delete forever" takes neither, and both are named.
    let (mut n, mut s) = page();
    s.other(|b| b.notes.iter_mut().for_each(|x| x.text = format!("theirs {}", x.id)));
    let (id, version) = (n.id.clone(), n.version.clone());
    for id in ["a", "b"] {
        delete(&mut n, id);
        forget(&mut n, id);
    }
    assert_eq!((n.id.clone(), n.version.clone()), (id, version));
    n.arrived = None;
    // The notebook comes in before the deletes are answered.
    look(&mut n, &s);
    let said = n.said.take().unwrap_or_default();
    assert!(said.contains("“Milk”") && said.contains("“Eggs”") && said.contains("in the Bin"), "{said}");

    // Typed in both, and both deleted there: they are in new notes. Deleted here as well: in the Bin.
    for binned in [false, true] {
        let (mut n, mut s) = page();
        s.other(|b| b.notes.iter_mut().for_each(|x| x.text = format!("theirs {}", x.id)));
        for id in ["a", "b"] {
            type_in(&mut n, id, "typed");
            if binned {
                delete(&mut n, id);
            }
        }
        settle(&mut n, &mut s);
        let said = n.said.take().unwrap_or_default();
        assert_eq!((said.contains("new notes"), said.contains("the Bin")), (!binned, binned), "{said}");
    }
}

/// The read after a sleep finds no network yet: it goes again by itself, without a word, until an answer comes.
#[test]
fn notes_open_a_read_without_an_answer_goes_again() {
    let (mut n, mut s) = page();
    n.look = true;
    assert!(n.looks_now(0.0) && !n.looks_now(100.0), "one at a time");
    answer(&mut n, Response::NotSeen);
    assert!(!n.looks_now(100.0) && !n.looks_now(101.0) && n.looks_now(102.0));
    answer(&mut n, Response::NotSeen);
    assert!(!n.looks_now(200.0) && !n.looks_now(203.0) && n.looks_now(204.0), "a longer pause");
    assert!(n.said.is_none() && n.problem().is_none() && !n.unsaved_work());
    s.other(|b| b.notes[0].text = "theirs".into());
    look(&mut n, &s);
    assert_eq!(n.book.as_ref().unwrap().get("a").unwrap().text, "theirs");
    assert!(!n.looks_now(999.0), "answered");
    all_well(&mut n, &mut s);
}

/// A save got no answer but arrived, and reading the notebook again shows that: nothing is left to say or to send.
#[test]
fn notes_open_a_read_shows_that_the_save_arrived() {
    let (mut n, mut s) = page();
    type_in(&mut n, "a", "typed");
    assert_eq!(frame(&mut n, &mut s, Line::Lost, 0.0), "save");
    assert!(n.problem().is_some() && n.unsaved_work());
    look(&mut n, &s);
    assert_eq!((n.problem(), n.unsaved_work(), n.said.as_deref()), (None, false, None));
    all_well(&mut n, &mut s);
}

/// "Delete forever" got no answer, and then the note turns out to have words this page never showed: it stays in the
/// Bin, that is said, and nothing waits any more.
#[test]
fn notes_open_a_delete_for_good_that_is_dropped_leaves_nothing_waiting() {
    let (mut n, mut s) = page();
    delete(&mut n, "a");
    settle(&mut n, &mut s);
    forget(&mut n, "a");
    assert_eq!(frame(&mut n, &mut s, Line::Away, 0.0), "forget");
    s.other(|b| b.notes.iter_mut().find(|x| x.id == "a").unwrap().text = "theirs".into());
    look(&mut n, &s);
    assert!(n.said.take().is_some_and(|w| w.contains("still in the Bin")));
    assert_eq!((n.problem(), n.unsaved_work()), (None, false));
    assert_eq!(stored(&s, "a"), is("binned", "theirs"));
}

/// Deleted here while its delete still waits for a save, and by somebody else: Undo then takes it out of the Bin on the
/// server too, and what is typed in it afterwards is saved.
#[test]
fn notes_open_undone_after_somebody_else_deleted_it_too() {
    for wrote in [false, true] {
        let (mut n, mut s) = page();
        type_in(&mut n, if wrote { "a" } else { "b" }, "typed");
        delete(&mut n, "a");
        s.op(&ItemOp { note: "a".into(), what: "bin", binned: None, words: Words::Saved });
        look(&mut n, &s);
        undo(&mut n, "a");
        settle(&mut n, &mut s);
        type_in(&mut n, "a", "typed after");
        settle(&mut n, &mut s);
        assert_eq!(stored(&s, "a"), is("active", "typed after"), "{wrote}");
        assert!(n.problem().is_none() && !n.unsaved_work());
        let all: String = s.notes().iter().map(|x| x["text"].to_string()).collect();
        assert!(all.contains("\"typed\""), "{all}");
    }
}
