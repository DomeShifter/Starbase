//! Card 605: Ctrl+Z and Ctrl+Y in a note bring back what was typed in that note, never another note's words.
//! Notes are saved while somebody types, so the other note's words would be kept. Real clicks and keys on the page.

use super::book::Item;
use super::clicks_tests::{draw, press};
use super::state::Notes;
use super::typing_tests::{all, run};
use super::unsaved_tests::{Server, look, page, settle};
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;

type H = Harness<'static, Notes>;

const TITLE: &str = "notes:note-title";
const TEXT: &str = "notes:note-text";

/// Letters from the keyboard, and then the pause after which they are one step to undo.
fn keys(h: &mut H, words: &str) {
    for c in words.chars() {
        h.input_mut().events.push(Event::Text(c.into()));
        h.run_steps(2);
    }
    h.run_steps(12);
}
/// A click in the field, and `words` at its end.
fn write(h: &mut H, field: &str, words: &str) {
    press(h, field);
    h.key_press_modifiers(Modifiers::COMMAND, Key::End);
    h.run_steps(2);
    keys(h, words);
}
fn undo(h: &mut H, times: usize) {
    for _ in 0..times {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
    }
}
fn redo(h: &mut H, times: usize) {
    for _ in 0..times {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
        h.run_steps(3);
    }
}
/// The card of note `id` is clicked.
fn open(h: &mut H, id: &str) {
    let at = h.state().book.as_ref().unwrap().notes.iter().position(|n| n.id == id).unwrap();
    press(h, &format!("notes:card:{at}"));
    assert_eq!(h.state().editor.as_ref().map(|e| e.id.as_str()), Some(id), "the note is open");
}
fn done(h: &mut H) {
    press(h, "notes:note-done");
    assert!(h.state().editor.is_none(), "the note is closed");
}
/// What the open note, or the box, shows: title, text or rows, "List item" and "New label".
fn shows(h: &H) -> String {
    let e = h.state().editor.as_ref().expect("a note is open");
    format!("{}: {} [{}] [{}]", e.title, e.lines().replace('\n', "|"), e.new_item, e.new_label)
}
/// Every note as the server has it after the page's saves.
fn stored(h: &mut H, s: &mut Server) -> Vec<String> {
    settle(h.state_mut(), s);
    all(s)
}
fn rows(words: &[&str]) -> Vec<Item> {
    words.iter().map(|w| (false, w.to_string())).collect()
}
/// "a" (Milk) and "b" (Eggs) as checklists.
fn lists(a: &[&str], b: &[&str]) -> (H, Server) {
    let (mut n, mut s) = page();
    let book = n.book.as_mut().unwrap();
    assert!(book.edit_list("a", "Milk", &rows(a), "t2") && book.edit_list("b", "Eggs", &rows(b), "t2"));
    n.dirty = true;
    settle(&mut n, &mut s);
    (draw(n), s)
}

/// In `field` of the open note: nothing to undo or redo, and after one letter only that letter.
fn own_steps_only(h: &mut H, field: &str) {
    let was = shows(h);
    press(h, field);
    undo(h, 3);
    assert_eq!(shows(h), was, "Ctrl+Z in {field}");
    redo(h, 3);
    assert_eq!(shows(h), was, "Ctrl+Y in {field}");
    write(h, field, "q");
    assert_ne!(shows(h), was);
    undo(h, 3);
    assert_eq!(shows(h), was, "Ctrl+Z after a letter in {field}");
}

/// Seen in the browser: note Beta had Alpha's title and text after Done and a reload.
#[test]
fn notes_undo_stays_in_its_note() {
    let (n, mut s) = page();
    let mut h = draw(n);
    open(&mut h, "a");
    write(&mut h, TITLE, " one");
    write(&mut h, TEXT, " two");
    assert_eq!(shows(&h), "Milk one: words two [] []");
    done(&mut h);
    open(&mut h, "b");
    own_steps_only(&mut h, TITLE);
    own_steps_only(&mut h, TEXT);
    done(&mut h);
    assert_eq!(stored(&mut h, &mut s), ["Milk one: words two", "Eggs: six"]);
}

/// Two notes with the same title: what was undone in one is not redone in the other.
#[test]
fn notes_undo_redo_stays_in_its_note() {
    let (mut n, mut s) = page();
    assert!(n.book.as_mut().unwrap().edit("b", "Milk", "words", "t2"));
    n.dirty = true;
    settle(&mut n, &mut s);
    let mut h = draw(n);
    open(&mut h, "a");
    for field in [TITLE, TEXT] {
        write(&mut h, field, " one");
        undo(&mut h, 3);
    }
    assert_eq!(shows(&h), "Milk: words [] []");
    done(&mut h);
    open(&mut h, "b");
    for field in [TITLE, TEXT] {
        press(&mut h, field);
        redo(&mut h, 3);
    }
    assert_eq!(shows(&h), "Milk: words [] []");
    done(&mut h);
    assert_eq!(stored(&mut h, &mut s), ["Milk: words", "Milk: words"]);
}

#[test]
fn notes_undo_stays_in_its_checklist() {
    let (mut h, mut s) = lists(&["one", "two"], &["six", "ten"]);
    open(&mut h, "a");
    write(&mut h, "notes:item:0:text", "XY");
    write(&mut h, "notes:item:1:text", "Z");
    write(&mut h, "notes:item-new", "new");
    h.key_press(Key::Enter);
    h.run_steps(3);
    write(&mut h, "notes:note-label-new", "home");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(shows(&h), "Milk: oneXY|twoZ|new [] []");
    done(&mut h);
    open(&mut h, "b");
    for field in ["notes:item:0:text", "notes:item:1:text", "notes:item-new", "notes:note-label-new"] {
        own_steps_only(&mut h, field);
    }
    done(&mut h);
    assert_eq!(stored(&mut h, &mut s), ["Milk: oneXY|twoZ|new", "Eggs: six|ten"]);
}

/// A new row comes in the place of a removed one: it has none of its steps.
#[test]
fn notes_undo_a_new_row_has_no_old_steps() {
    let (mut h, _) = lists(&["one", "two"], &["six"]);
    open(&mut h, "a");
    write(&mut h, "notes:item:1:text", "XY");
    press(&mut h, "notes:item:1:remove");
    write(&mut h, "notes:item-new", "new");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(shows(&h), "Milk: one|new [] []");
    own_steps_only(&mut h, "notes:item:1:text");
}

#[test]
fn notes_undo_lines_made_rows_again_have_no_old_steps() {
    let (mut h, _) = lists(&["one", "two"], &["six"]);
    open(&mut h, "a");
    write(&mut h, "notes:item:0:text", "XY");
    press(&mut h, "notes:note-list");
    press(&mut h, TEXT);
    for _ in 0..4 {
        h.key_press(Key::ArrowUp);
        h.run_steps(2);
    }
    keys(&mut h, "top");
    h.key_press(Key::Enter);
    h.run_steps(12);
    press(&mut h, "notes:note-list");
    assert_eq!(shows(&h), "Milk: top|oneXY|two [] []");
    own_steps_only(&mut h, "notes:item:0:text");
}

#[test]
fn notes_undo_the_next_note_in_the_box_is_a_new_one() {
    let (n, mut s) = page();
    let mut h = draw(n);
    write(&mut h, "notes:new-text", "first");
    write(&mut h, "notes:new-title", "One");
    press(&mut h, "notes:add");
    assert!(h.state().editor.is_none());
    press(&mut h, "notes:new-text");
    // Looked at after every step: in an empty box a second Undo takes the wrong words away again.
    for step in [undo, undo, undo, redo, redo, redo] {
        step(&mut h, 1);
        assert!(h.state().editor.as_ref().is_none_or(|e| e.text.is_empty() && e.title.is_empty()), "{}", shows(&h));
    }
    write(&mut h, "notes:new-text", "second");
    press(&mut h, "notes:new-title");
    undo(&mut h, 3);
    assert_eq!(shows(&h), ": second [] []");
    press(&mut h, "notes:add");
    assert_eq!(stored(&mut h, &mut s), [": second", "One: first", "Milk: words", "Eggs: six"]);
}

/// Ctrl+Enter adds the note, and what is typed right after it goes into the next one, from the first letter.
#[test]
fn notes_undo_typing_on_after_ctrl_enter_loses_no_letter() {
    let (n, mut s) = page();
    let mut h = draw(n);
    for words in ["first", "second", "third"] {
        if words == "first" {
            press(&mut h, "notes:new-text");
        }
        for c in words.chars() {
            h.input_mut().events.push(Event::Text(c.into()));
            h.run_steps(1);
        }
        h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
        h.run_steps(1);
    }
    for _ in 0..3 {
        undo(&mut h, 1);
        assert!(h.state().editor.as_ref().is_none_or(|e| e.text.is_empty()), "{}", shows(&h));
    }
    assert_eq!(stored(&mut h, &mut s)[..3], [": third", ": second", ": first"]);
}

/// A note of the box is in the notebook at the first pause and gets its id there: the keyboard and the steps stay.
#[test]
fn notes_undo_goes_on_when_a_new_note_is_saved() {
    let (n, mut s) = page();
    let mut h = draw(n);
    write(&mut h, "notes:new-text", "one");
    assert!(h.state().editor.as_ref().unwrap().id.is_empty());
    run(h.state_mut(), &mut s, 0.0, 4);
    assert!(!h.state().editor.as_ref().unwrap().id.is_empty() && all(&s)[0] == ": one", "{:?}", all(&s));
    h.run_steps(2);
    keys(&mut h, " two");
    assert_eq!(shows(&h), ": one two [] []", "the keyboard stayed");
    undo(&mut h, 1);
    assert_eq!(shows(&h), ": one [] []", "one step");
    redo(&mut h, 1);
    assert_eq!(shows(&h), ": one two [] []");
}

/// Undo inside one note is as it was, over saves, the other field and somebody else's new title.
#[test]
fn notes_undo_steps_of_one_note() {
    let (n, mut s) = page();
    let mut h = draw(n);
    open(&mut h, "a");
    write(&mut h, TEXT, " one");
    run(h.state_mut(), &mut s, 0.0, 4);
    h.run_steps(2);
    keys(&mut h, " two");
    assert_eq!(shows(&h), "Milk: words one two [] []", "the keyboard stayed over the save");
    write(&mut h, TITLE, "!");
    run(h.state_mut(), &mut s, 10.0, 4);
    s.other(|b| b.notes[0].title = "Oat".into());
    look(h.state_mut(), &s);
    h.run_steps(3);
    assert_eq!(shows(&h), "Oat: words one two [] []");
    press(&mut h, TEXT);
    undo(&mut h, 1);
    assert_eq!(shows(&h), "Oat: words one [] []");
    redo(&mut h, 1);
    assert_eq!(shows(&h), "Oat: words one two [] []");
    undo(&mut h, 3);
    assert_eq!(shows(&h), "Oat: words [] []");
}

/// The note was closed, and somebody else wrote in it: opened again, Ctrl+Z doesn't put my old words over theirs.
#[test]
fn notes_undo_not_over_somebody_elses_words_after_opening_again() {
    let (n, mut s) = page();
    let mut h = draw(n);
    open(&mut h, "a");
    write(&mut h, TEXT, " one");
    done(&mut h);
    settle(h.state_mut(), &mut s);
    s.other(|b| b.notes[0].text = "theirs".into());
    look(h.state_mut(), &s);
    h.run_steps(3);
    open(&mut h, "a");
    own_steps_only(&mut h, TEXT);
    done(&mut h);
    assert_eq!(stored(&mut h, &mut s)[0], "Milk: theirs");
}

/// Any order of opening, typing, undoing and closing: a note holds only its own letters. Notes "a" and "b" and the box.
#[test]
fn notes_undo_in_any_order_keeps_each_notes_letters() {
    for seed in 1..=12u64 {
        let (mut n, mut s) = page();
        let book = n.book.as_mut().unwrap();
        assert!(book.edit("a", "a", "aa", "t2") && book.edit("b", "b", "bb", "t2"));
        n.dirty = true;
        settle(&mut n, &mut s);
        let mut h = draw(n);
        let (mut state, mut steps) = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15), vec![]);
        let mut roll = |upto: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % upto
        };
        let mut note = "a";
        open(&mut h, note);
        for _ in 0..25 {
            let field = [TITLE, TEXT][roll(2) as usize];
            match roll(6) {
                0 | 1 => write(&mut h, field, &note.repeat(1 + roll(3) as usize)),
                2 | 3 => {
                    press(&mut h, field);
                    undo(&mut h, 1 + roll(3) as usize);
                }
                4 => {
                    press(&mut h, field);
                    redo(&mut h, 1 + roll(3) as usize);
                }
                _ => {
                    done(&mut h);
                    note = if note == "a" { "b" } else { "a" };
                    open(&mut h, note);
                }
            }
            let e = h.state().editor.as_ref().unwrap();
            steps.push(format!("{note} {field} {}: {}", e.title, e.text));
            assert!(format!("{}{}", e.title, e.text).chars().all(|c| note.contains(c)), "seed {seed}: {steps:#?}");
        }
    }
}
