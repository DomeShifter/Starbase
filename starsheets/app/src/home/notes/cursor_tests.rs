//! Card 700: somebody types in the open note while other people's words come in. The field keeps the keyboard, and the
//! cursor stays at its place in the words: real key events, nothing is clicked again.

use egui::{Event, ImeEvent, Key, Modifiers, accesskit::Role, vec2};
use egui_kittest::{Harness, kittest::Queryable};

use super::book::{Item, Notebook, State};
use super::state::Notes;
use super::unsaved_tests::{Server, all_well, done, look, open_note, page, settle};

fn dialog(n: Notes) -> Harness<'static, Notes> {
    let mut h =
        Harness::builder().with_size(vec2(700.0, 900.0)).with_accessibility_check(false).build_ui_state(|ui, n: &mut Notes| n.edit_ui(ui.ctx()), n);
    h.run_steps(2);
    h
}

/// The keyboard goes to field `i` of the dialog, from the top: title, then the text, or the rows and "List item".
fn focus(h: &mut Harness<'static, Notes>, i: usize) {
    h.get_all_by(|n| matches!(n.role(), Role::TextInput | Role::MultilineTextInput)).nth(i).unwrap().focus();
    h.run_steps(2);
}

fn write(h: &mut Harness<'static, Notes>, words: &str) {
    for c in words.chars() {
        h.event(Event::Text(c.into()));
        h.run_steps(1);
    }
}

fn rows(words: &[&str]) -> Vec<Item> {
    words.iter().map(|w| (false, w.to_string())).collect()
}

/// Note "a" ("Milk") as text (one string) or as a checklist.
fn put(b: &mut Notebook, words: &[&str]) {
    let title = b.get("a").unwrap().title.clone();
    let ok = if let [text] = words { b.edit("a", &title, text, "t5") } else { b.edit_list("a", &title, &rows(words), "t5") };
    assert!(ok);
}

fn as_put(n: &Notes) -> Vec<String> {
    let e = n.editor.as_ref().unwrap();
    if e.list { e.items.iter().map(|i| i.1.clone()).collect() } else { vec![e.text.clone()] }
}

fn starts(words: &[&str]) -> (Notes, Server) {
    let (mut n, mut s) = page();
    if words != ["words"] {
        put(n.book.as_mut().unwrap(), words);
        n.dirty = true;
        settle(&mut n, &mut s);
    }
    open_note(&mut n, "a");
    (n, s)
}

#[test]
fn notes_cursor_stays_in_its_words_when_theirs_come_in() {
    use Key::{ArrowLeft as L, Home};
    // The note, the field, keys pressed there, the note as they have it, and as it is after "XY".
    type Case = (&'static [&'static str], usize, &'static [Key], &'static [&'static str], &'static [&'static str]);
    let cases: &[Case] = &[
        // Text: a line above it, words after it, both.
        (&["eggs"], 1, &[], &["Shop\neggs"], &["Shop\neggsXY"]),
        (&["eggs"], 1, &[], &["eggs\nmilk"], &["eggsXY\nmilk"]),
        (&["eggs"], 1, &[], &["Shop\neggs and milk"], &["Shop\neggsXY and milk"]),
        (&["one\ntwo"], 1, &[L], &["zero\none\ntwo\nthree"], &["zero\none\ntwXYo\nthree"]),
        (&["one\ntwo"], 1, &[Home], &["zero\none\ntwo\nthree"], &["zero\none\nXYtwo\nthree"]),
        (&["äöü € one"], 1, &[L, L], &["ß\näöü € one!"], &["ß\näöü € oXYne!"]),
        // The same line more than once: the one it was in.
        (&["a\na\na"], 1, &[], &["b\na\na\na"], &["b\na\na\naXY"]),
        // Rows: moved, changed, another one before it.
        (&["milk", "eggs"], 2, &[], &["bread", "eggs, six", "milk"], &["bread", "eggsXY, six", "milk"]),
        (&["milk", "eggs"], 1, &[L], &["bread", "milk", "eggs"], &["bread", "milXYk", "eggs"]),
        // A list turned into text, and a text into a list.
        (&["milk", "eggs"], 2, &[], &["milk\neggs and ham"], &["milk\neggsXY and ham"]),
        (&["milk", "eggs"], 3, &[], &["milk and eggs"], &["milk and eggsXY"]),
        (&["milk\neggs"], 1, &[], &["bread", "milk", "eggs"], &["bread", "milk", "eggsXY"]),
        // Nothing was in it yet: after their words.
        (&[""], 1, &[], &["eggs"], &["eggsXY"]),
    ];
    for case in cases {
        let (words, field, keys, theirs, after) = case;
        let (n, mut s) = starts(words);
        let mut h = dialog(n);
        focus(&mut h, *field);
        for k in *keys {
            h.key_press(*k);
            h.run_steps(1);
        }
        s.other(|b| put(b, theirs));
        look(h.state_mut(), &s);
        write(&mut h, "XY");
        assert_eq!(as_put(h.state()), *after, "{case:?}");
        let mut n = h.into_state();
        done(&mut n, &mut s);
        assert_eq!(s.notes().len(), 2, "one note, no copy: {case:?}");
        all_well(&mut n, &mut s);
    }
}

#[test]
fn notes_cursor_stays_in_the_title_and_keeps_what_was_selected() {
    let (n, mut s) = starts(&["words"]);
    let mut h = dialog(n);
    focus(&mut h, 0);
    h.key_press(Key::ArrowLeft);
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    h.run_steps(1);
    s.other(|b| b.notes[0].title = "Oat Milk".into());
    look(h.state_mut(), &s);
    write(&mut h, "XY");
    assert_eq!(h.state().editor.as_ref().unwrap().title, "Oat MiXYk", "the l was selected");
}

/// What was selected is other words now: only the cursor stays, so the next letter replaces nobody's words.
#[test]
fn notes_cursor_selects_no_words_that_nobody_chose() {
    for title in [true, false] {
        let (n, mut s) = starts(&["one two"]);
        let mut h = dialog(n);
        focus(&mut h, usize::from(!title));
        for _ in 0..3 {
            h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
            h.run_steps(1);
        }
        let theirs = if title { "Mild cheese, silk" } else { "one t, x, y o" };
        s.other(|b| if title { b.notes[0].title = theirs.into() } else { put(b, &[theirs]) });
        look(h.state_mut(), &s);
        write(&mut h, "XY");
        let e = h.state().editor.as_ref().unwrap();
        let now = if title { &e.title } else { &e.text };
        assert_eq!(now.replacen("XY", "", 1), theirs, "all their words are there: {now}");
    }
}

#[test]
fn notes_cursor_in_an_empty_title_goes_behind_theirs() {
    let (mut n, mut s) = page();
    n.book.as_mut().unwrap().notes[0].title.clear();
    n.dirty = true;
    settle(&mut n, &mut s);
    open_note(&mut n, "a");
    let mut h = dialog(n);
    focus(&mut h, 0);
    s.other(|b| b.notes[0].title = "eggs".into());
    look(h.state_mut(), &s);
    write(&mut h, "milk");
    assert_eq!(h.state().editor.as_ref().unwrap().title, "eggsmilk");
}

/// A row's grip, tick, words and "Remove item" have the same number: its place as shown.
#[test]
fn notes_cursor_a_rows_targets_have_one_number() {
    let (mut n, _) = starts(&["milk", "eggs", "ham"]);
    n.editor.as_mut().unwrap().items[0].0 = true;
    let h = dialog(n);
    let y = |name: String| crate::house::target_drawn(&h.ctx, &name).unwrap_or_else(|| panic!("{name} wasn't drawn")).center().y;
    for row in 0..3 {
        for part in ["text", "remove"] {
            assert!((y(format!("notes:item:{row}:{part}")) - y(format!("notes:item:{row}:tick"))).abs() < 4.0, "{row} {part}");
        }
    }
}

/// They deleted the row it was in: what is typed next is a new row, not part of somebody else's.
#[test]
fn notes_cursor_of_a_row_that_is_gone_goes_to_the_new_row() {
    let (n, mut s) = starts(&["milk", "eggs", "ham"]);
    let mut h = dialog(n);
    focus(&mut h, 2);
    s.other(|b| put(b, &["milk", "ham"]));
    look(h.state_mut(), &s);
    write(&mut h, "XY");
    assert_eq!((as_put(h.state()), h.state().editor.as_ref().unwrap().new_item.as_str()), (vec!["milk".into(), "ham".into()], "XY"));
}

/// A new line was begun, and they added one at the end: both have their own line.
#[test]
fn notes_cursor_on_a_new_line_does_not_join_theirs() {
    let (n, mut s) = starts(&["eggs"]);
    let mut h = dialog(n);
    focus(&mut h, 1);
    write(&mut h, "!");
    // Saved with the rest of the notebook, as another change's save does.
    super::unsaved_tests::type_in(h.state_mut(), "b", "typed");
    s.other(|b| b.notes[1].colour = Some("sage".into()));
    settle(h.state_mut(), &mut s);
    settle(h.state_mut(), &mut s);
    assert_eq!(s.text("a").as_deref(), Some("eggs!"));
    h.key_press(Key::Enter);
    h.run_steps(1);
    assert_eq!(as_put(h.state()), ["eggs!\n"]);
    s.other(|b| put(b, &["eggs!\nmilk"]));
    look(h.state_mut(), &s);
    write(&mut h, "XY");
    assert_eq!(as_put(h.state()), ["eggs!\nmilk\nXY"]);
}

/// Both changed the note, and the open note goes on in the copy: the title is another one while a word in it is typed.
#[test]
fn notes_cursor_stays_in_the_title_when_it_goes_on_in_the_copy() {
    let (n, mut s) = starts(&["words"]);
    let mut h = dialog(n);
    focus(&mut h, 1);
    write(&mut h, " mine");
    focus(&mut h, 0);
    for _ in 0..2 {
        h.key_press(Key::ArrowLeft);
        h.run_steps(1);
    }
    s.other(|b| put(b, &["theirs"]));
    look(h.state_mut(), &s);
    write(&mut h, "XY");
    assert_eq!(h.state().editor.as_ref().unwrap().title, "MiXYlk (copy)");
    let mut n = h.into_state();
    done(&mut n, &mut s);
    let all: Vec<_> = s.notes().iter().map(|x| format!("{}: {}", x["title"].as_str().unwrap(), x["text"].as_str().unwrap())).collect();
    assert_eq!(all, ["Milk: theirs", "MiXYlk (copy): words mine", "Eggs: six"]);
}

/// Nobody was typing in the note: nothing takes the keyboard.
#[test]
fn notes_cursor_no_field_takes_the_keyboard_by_itself() {
    let (n, mut s) = starts(&["eggs"]);
    let mut h = dialog(n);
    s.other(|b| put(b, &["theirs"]));
    look(h.state_mut(), &s);
    write(&mut h, "XY");
    assert_eq!(as_put(h.state()), ["theirs"]);
    assert!(h.state().book.as_ref().unwrap().notes.iter().all(|x| x.state == State::Active));
}

/// The page as it runs: 0.1 s a frame.
fn running(n: Notes) -> Harness<'static, Notes> {
    let mut h = Harness::builder().with_size(vec2(700.0, 900.0)).with_accessibility_check(false).with_step_dt(0.1).build_ui_state(
        |ui, n: &mut Notes| {
            n.busy = n.hands_on(ui.ctx());
            n.take_answers(vec![]);
            n.edit_ui(ui.ctx());
        },
        n,
    );
    h.run_steps(2);
    h
}

fn composes(h: &mut Harness<'static, Notes>, text: &str) {
    h.event(Event::Ime(ImeEvent::Preedit { text: text.into(), active_range_chars: None }));
    h.run_steps(1);
}

/// A word is being composed (an accent, Japanese, a phone's keyboard): nothing comes in until it is there, however long it
/// takes, and none of it is typed over.
#[test]
fn notes_cursor_nothing_comes_in_while_a_word_is_composed() {
    for pauses in [true, false] {
        let (n, mut s) = starts(&["eggs"]);
        let mut h = running(n);
        focus(&mut h, 1);
        composes(&mut h, "´");
        s.other(|b| put(b, &["Shop\neggs"]));
        look(h.state_mut(), &s);
        for i in 0..70 {
            if pauses {
                h.run_steps(1);
            } else {
                composes(&mut h, ["ét", "éte"][i % 2]);
            }
        }
        assert!(h.state().arrived.is_some(), "pauses: {pauses}");
        composes(&mut h, "été");
        h.event(Event::Ime(ImeEvent::Commit("été".into())));
        h.run_steps(15);
        assert!(h.state().arrived.is_none(), "pauses: {pauses}: then they do");
        write(&mut h, "XY");
        // Both wrote in the text: it goes on in "Milk (copy)", with the whole word.
        assert_eq!(as_put(h.state()), ["eggsétéXY"], "pauses: {pauses}");
    }
}

/// A row being composed in "List item" is saved when the tab is hidden: the composing goes on, and the word is there once.
#[test]
fn notes_cursor_a_row_being_composed_is_saved_and_stays() {
    let (n, mut s) = starts(&["one", "two"]);
    let mut h = running(n);
    focus(&mut h, 3);
    composes(&mut h, "mil");
    assert!(h.state().composing);
    let ctx = h.ctx.clone();
    let version = h.state().version.clone();
    let save = h.state_mut().unseen(&ctx, vec![], 0.0).1.expect("saved at once");
    let answer = s.put(&version, save);
    h.state_mut().unseen(&ctx, vec![("f1".into(), answer)], 1.0);
    let saved = |s: &Server| s.notes().iter().find(|x| x["id"] == "a").unwrap()["items"].as_array().unwrap().len();
    assert_eq!(saved(&s), 3);
    h.run_steps(2);
    assert!(h.state().composing);
    composes(&mut h, "milk");
    h.event(Event::Ime(ImeEvent::Commit("milk".into())));
    h.run_steps(2);
    let e = h.state().editor.as_ref().unwrap();
    assert_eq!((e.new_item.as_str(), e.items.len()), ("milk", 2));
    done(h.state_mut(), &mut s);
    assert_eq!(saved(&s), 3);
}

/// However the composing ends, theirs come in after it.
#[test]
fn notes_cursor_composing_never_stays_for_ever() {
    for case in ["emptied", "disabled", "another field", "no field", "done", "label"] {
        let (n, mut s) = starts(&["eggs"]);
        let mut h = running(n);
        // Behind the title and the text: "New label", which nobody else's words replace.
        focus(&mut h, if case == "label" { 2 } else { 1 });
        composes(&mut h, "´");
        s.other(|b| b.notes[1].text = "theirs".into());
        look(h.state_mut(), &s);
        h.run_steps(20);
        assert_eq!(h.state().arrived.is_some(), case != "label", "{case}");
        match case {
            "emptied" => composes(&mut h, ""),
            #[expect(deprecated)]
            "disabled" => h.event(Event::Ime(ImeEvent::Disabled)),
            "another field" => focus(&mut h, 2),
            "no field" => h.ctx.memory_mut(|m| m.stop_text_input()),
            "done" => assert!(h.state_mut().close_note(super::state::Closing::Done)),
            _ => {}
        }
        h.run_steps(20);
        let n = h.state();
        assert!(n.arrived.is_none(), "{case}");
        assert_eq!(n.book.as_ref().unwrap().get("b").unwrap().text, "theirs", "{case}");
    }
}

/// The browser never says that the composing ended, and the person types on in the same field: theirs still come in.
#[test]
fn notes_cursor_typing_on_ends_a_composing_that_never_ended() {
    for key in [false, true] {
        let (n, mut s) = starts(&["eggs"]);
        let mut h = running(n);
        focus(&mut h, 1);
        composes(&mut h, "´");
        s.other(|b| b.notes[1].text = "theirs".into());
        look(h.state_mut(), &s);
        h.run_steps(20);
        assert!(h.state().arrived.is_some(), "key: {key}: still composing");
        if key {
            h.key_press(egui::Key::End);
        } else {
            write(&mut h, "x");
        }
        h.run_steps(20);
        let n = h.state();
        assert!(n.arrived.is_none(), "key: {key}");
        assert_eq!(n.book.as_ref().unwrap().get("b").unwrap().text, "theirs", "key: {key}");
    }
}

/// Somebody is typing: what others wrote waits until that stops for a moment, but not for ever.
#[test]
fn notes_cursor_nothing_comes_in_between_two_letters() {
    for stops in [true, false] {
        let (n, mut s) = starts(&["eggs"]);
        let mut h = running(n);
        focus(&mut h, 1);
        write(&mut h, "!");
        s.other(|b| b.notes[0].colour = Some("sage".into()));
        look(h.state_mut(), &s);
        assert!(h.state().arrived.is_some(), "a letter just now");
        for _ in 0..70 {
            if stops {
                h.run_steps(1);
            } else {
                write(&mut h, "!");
            }
            if h.state().arrived.is_none() {
                break;
            }
        }
        let n = h.state();
        assert_eq!((n.arrived.is_none(), n.editor.as_ref().unwrap().colour.as_deref()), (true, Some("sage")), "stops: {stops}");
        let letters = as_put(n)[0].len();
        assert!(if stops { letters == 5 } else { letters > 40 }, "stops: {stops}, {letters}");
    }
}
