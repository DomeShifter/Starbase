//! Card 700, part 7b: what is typed in the "Take a note" box is kept while it is typed, by the rules of the open note.

use super::book::{Item, MAX_NOTES, Notebook, State};
use super::clicks_tests::{draw, drawn, press};
use super::state::{Closing, Editor, Eyes, FULL, MOVING_KEEPS_BOX, Notes, Response, TYPED_IS_NEW};
use super::typing_tests::{all, run, tick};
use super::unsaved_tests::{Line, Server, answer, delete, frame, look, page, settle, undo};

fn in_box(n: &mut Notes) -> &mut Editor {
    let e = n.editor.get_or_insert_with(Editor::boxed);
    assert!(e.boxed);
    e
}

/// The box holds `words` now, typed there.
pub(super) fn type_box(n: &mut Notes, words: &str) {
    in_box(n).set_lines(words.into());
}

pub(super) fn title_box(n: &mut Notes, words: &str) {
    in_box(n).title = words.into();
}

/// "Checklist" is on in the box.
fn list_box(n: &mut Notes, lines: &str) {
    if !in_box(n).list {
        in_box(n).set_list(true);
    }
    type_box(n, lines);
}

/// The words in the box. `None`: it is closed.
pub(super) fn box_says(n: &Notes) -> Option<String> {
    n.note_box().map(Editor::lines)
}

/// "Add note", or a click beside the box, and everything is saved.
fn add(n: &mut Notes, s: &mut Server) {
    assert!(n.commit_draft() && box_says(n).is_none());
    settle(n, s);
    assert!(n.problem().is_none() && !n.unsaved_work(), "{:?}", n.problem());
}

const OLD: [&str; 2] = ["Milk: words", "Eggs: six"];

/// The notes on the server: these, and then the two of [`page`].
fn is_first(s: &Server, new: &[&str]) {
    assert_eq!(all(s), [new, &OLD].concat());
}

#[test]
fn notes_box_is_saved_at_a_pause_and_stays_as_it_is() {
    let (mut n, mut s) = page();
    type_box(&mut n, "flour ");
    for t in [0.0, 0.5, 1.4] {
        assert_eq!(tick(&mut n, &mut s, Line::Fine, t), "", "{t}");
    }
    assert!(n.unsaved_work());
    assert_eq!(tick(&mut n, &mut s, Line::Fine, 1.6), "save");
    is_first(&s, &[": flour"]);
    assert_eq!((box_says(&n).as_deref(), n.unsaved_work(), n.said.as_deref()), (Some("flour "), false, None));
    // Typed on, with a title: the same note.
    type_box(&mut n, "flour and yeast");
    title_box(&mut n, "Shop");
    run(&mut n, &mut s, 2.0, 5);
    is_first(&s, &["Shop: flour and yeast"]);
    type_box(&mut n, "flour, yeast and salt");
    add(&mut n, &mut s);
    is_first(&s, &["Shop: flour, yeast and salt"]);
    assert_eq!((s.notes().len(), n.said.as_deref()), (3, None));
    // The next words are the next note.
    type_box(&mut n, "tea");
    run(&mut n, &mut s, 20.0, 5);
    is_first(&s, &[": tea", "Shop: flour, yeast and salt"]);
}

#[test]
fn notes_box_typed_without_a_pause_loses_ten_seconds_at_most() {
    let (mut n, mut s) = page();
    let mut words = String::new();
    for i in 0..200 {
        words.push_str("abcdefghij".get(i % 10..=i % 10).unwrap());
        type_box(&mut n, &words);
        tick(&mut n, &mut s, Line::Fine, i as f64 / 5.0);
        let there = s.notes().iter().find(|x| x["text"].as_str().unwrap().starts_with("abc")).map_or(0, |x| x["text"].as_str().unwrap().len());
        assert!(words.len() - there <= 51, "{} of {} are saved", there, words.len());
    }
}

#[test]
fn notes_box_is_saved_when_the_tab_is_hidden() {
    let (mut n, mut s) = page();
    type_box(&mut n, "flour");
    let version = n.version.clone();
    let save = n.unseen(&egui::Context::default(), vec![], 0.0).1.expect("goes at once");
    let saved = s.put(&version, save);
    answer(&mut n, saved);
    is_first(&s, &[": flour"]);
    assert!(!n.unsaved_work());
}

/// Emptied after it was saved, and then left: the Bin has the most it held, with Undo. Not if somebody else wrote in it.
#[test]
fn notes_box_emptied_after_a_pause_goes_to_the_bin() {
    for theirs in [false, true] {
        let (mut n, mut s) = page();
        for (i, words) in ["flour, yeast and salt", "flour and yeast"].into_iter().enumerate() {
            type_box(&mut n, words);
            run(&mut n, &mut s, 10.0 * i as f64, 5);
        }
        type_box(&mut n, "");
        run(&mut n, &mut s, 30.0, 15);
        is_first(&s, &[": flour and yeast"]);
        if theirs {
            s.other(|b| b.notes[0].text = "flour and yeast, theirs".into());
            look(&mut n, &s);
        }
        add(&mut n, &mut s);
        if theirs {
            is_first(&s, &[": flour and yeast, theirs"]);
            assert!(n.said.is_some() && n.undo.is_none());
            continue;
        }
        is_first(&s, &[]);
        let id = n.undo.clone().expect("Undo is offered");
        assert!(s.binned(&id) && s.book.contains("flour, yeast and salt"), "{}", s.book);
        undo(&mut n, &id);
        settle(&mut n, &mut s);
        is_first(&s, &[": flour, yeast and salt"]);
    }
}

#[test]
fn notes_box_without_words_makes_no_note() {
    for steps in [&[""][..], &[" \n "], &["flour", ""]] {
        for list in [false, true] {
            let (mut n, mut s) = page();
            for (i, words) in steps.iter().enumerate() {
                if list {
                    list_box(&mut n, words)
                } else {
                    type_box(&mut n, words)
                }
                assert_eq!(tick(&mut n, &mut s, Line::Fine, i as f64 / 5.0), "");
            }
            assert_eq!(run(&mut n, &mut s, 1.0, 15), [""; 0]);
            n.write_open(20.0, Eyes::Hidden);
            assert!(!n.unsaved_work());
            assert!(n.commit_draft() && box_says(&n).is_none() && !n.dirty && n.undo.is_none(), "{steps:?}");
            assert_eq!(s.notes().len(), 2);
        }
    }
}

/// The save arrived and only its answer was lost: one note, also after typing on.
#[test]
fn notes_box_saved_twice_is_one_note() {
    let (mut n, mut s) = page();
    type_box(&mut n, "flour");
    tick(&mut n, &mut s, Line::Fine, 0.0);
    assert_eq!(tick(&mut n, &mut s, Line::Lost, 2.0), "save");
    is_first(&s, &[": flour"]);
    type_box(&mut n, "flour and yeast");
    run(&mut n, &mut s, 10.0, 20);
    is_first(&s, &[": flour and yeast"]);
    add(&mut n, &mut s);
    is_first(&s, &[": flour and yeast"]);
}

/// Deleted on another page while it is being written: the words go on as a new note, once, and that is said.
#[test]
fn notes_box_goes_on_when_its_note_is_deleted_elsewhere() {
    for gone in [false, true] {
        let (mut n, mut s) = page();
        type_box(&mut n, "flour");
        run(&mut n, &mut s, 0.0, 5);
        s.other(|b| {
            if gone {
                b.notes.remove(0);
            } else {
                b.notes[0].state = State::Binned
            }
        });
        look(&mut n, &s);
        type_box(&mut n, "flour and yeast");
        run(&mut n, &mut s, 10.0, 5);
        is_first(&s, &[": flour and yeast"]);
        assert_eq!(n.said.as_deref(), Some(TYPED_IS_NEW), "gone {gone}");
        type_box(&mut n, "flour, yeast and salt");
        add(&mut n, &mut s);
        is_first(&s, &[": flour, yeast and salt"]);
    }
}

/// Another page sees an ordinary note and writes in it.
#[test]
fn notes_box_and_another_page_write_in_the_same_note() {
    // They only gave it a title: that comes into the box.
    let (mut n, mut s) = page();
    type_box(&mut n, "flour");
    run(&mut n, &mut s, 0.0, 5);
    s.other(|b| b.notes[0].title = "Shop".into());
    look(&mut n, &s);
    type_box(&mut n, "flour and yeast");
    add(&mut n, &mut s);
    is_first(&s, &["Shop: flour and yeast"]);
    // Both in the text: both are kept, in one copy.
    let (mut n, mut s) = page();
    type_box(&mut n, "flour");
    run(&mut n, &mut s, 0.0, 5);
    for (i, words) in ["flour and yeast", "flour, yeast and salt"].into_iter().enumerate() {
        type_box(&mut n, words);
        s.other(|b| b.notes[0].text = format!("theirs {i}"));
        run(&mut n, &mut s, 10.0 * (i + 1) as f64, 5);
    }
    add(&mut n, &mut s);
    let texts = all(&s);
    assert!(s.notes().len() == 4 && texts[0] == ": theirs 1" && texts[1].ends_with(": flour, yeast and salt"), "{texts:?}");
}

/// Written while a label is picked at the left: the note has it from its first save.
#[test]
fn notes_box_takes_the_picked_label_along() {
    for pause in [false, true] {
        let (mut n, mut s) = page();
        assert!(n.book.as_mut().unwrap().add_label("Home"));
        n.dirty = true;
        settle(&mut n, &mut s);
        n.filter.label = Some("Home".into());
        type_box(&mut n, "flour");
        if pause {
            run(&mut n, &mut s, 0.0, 5);
            assert_eq!(s.notes()[0]["labels"], serde_json::json!(["Home"]), "at the pause");
        }
        add(&mut n, &mut s);
        assert_eq!((s.notes()[0]["labels"].clone(), s.notes().len()), (serde_json::json!(["Home"]), 3));
    }
}

/// A checklist is a line for each row: it is saved as rows, the lines stay as they are typed, and a row that somebody
/// else ticked stays ticked.
#[test]
fn notes_box_a_checklist_is_saved_line_by_line() {
    let items = |s: &Server| serde_json::from_value::<Vec<Item>>(s.notes()[0]["items"].clone()).unwrap();
    let of = |rows: &[(bool, &str)]| rows.iter().map(|(on, words)| (*on, words.to_string())).collect::<Vec<Item>>();
    let (mut n, mut s) = page();
    list_box(&mut n, "flour\n\nyeast\n");
    run(&mut n, &mut s, 0.0, 5);
    assert_eq!(items(&s), of(&[(false, "flour"), (false, "yeast")]));
    assert_eq!(box_says(&n).as_deref(), Some("flour\n\nyeast\n"), "the empty lines stay while it is typed");
    s.other(|b| b.notes[0].items[0].0 = true);
    look(&mut n, &s);
    list_box(&mut n, "flour\nbutter\nyeast\nsalt");
    add(&mut n, &mut s);
    assert_eq!(items(&s), of(&[(true, "flour"), (false, "butter"), (false, "yeast"), (false, "salt")]));
}

/// A full notebook: that is said at the pause, once, the words stay in the box, and "Add note" says it again.
#[test]
fn notes_box_in_a_full_notebook_keeps_its_words() {
    let (mut n, _) = page();
    let one = n.book.as_ref().unwrap().notes[0].clone();
    n.book.as_mut().unwrap().notes = (0..MAX_NOTES).map(|i| super::book::Note { id: format!("old{i}"), ..one.clone() }).collect();
    type_box(&mut n, "flour");
    for t in [0.0, 2.0, 20.0] {
        n.write_open(t, Eyes::Here);
        assert!(!n.dirty && n.unsaved_work());
        assert_eq!(n.said.take().as_deref(), (t == 2.0).then_some(FULL), "{t}");
    }
    assert!(!n.commit_draft());
    assert_eq!((n.said.as_deref(), box_says(&n).as_deref()), (Some(FULL), Some("flour")));
    // Room again.
    n.book.as_mut().unwrap().notes.pop();
    assert!(n.commit_draft() && n.book.as_ref().unwrap().notes[0].text == "flour");
}

/// On screen: real clicks and letters, with a save in between.
#[test]
fn notes_box_on_screen_goes_on_after_a_save() {
    let letters = |h: &mut egui_kittest::Harness<'static, Notes>, words: &str| {
        h.input_mut().events.push(egui::Event::Text(words.into()));
        h.run_steps(2);
    };
    let count = |h: &egui_kittest::Harness<'static, Notes>, words: &str| egui_kittest::kittest::Queryable::query_by_label(h, words).is_some();
    let (n, mut s) = page();
    let mut h = draw(n);
    press(&mut h, "notes:new-text");
    letters(&mut h, "flour");
    assert_eq!(box_says(h.state()).as_deref(), Some("flour"));
    run(h.state_mut(), &mut s, 0.0, 5);
    h.run_steps(3);
    is_first(&s, &[": flour"]);
    // It is in the box, and not a second time under it.
    assert!(count(&h, "2 notes") && drawn(&h, "notes:card:1") && !drawn(&h, "notes:card:2"));
    letters(&mut h, " and yeast");
    assert_eq!(box_says(h.state()).as_deref(), Some("flour and yeast"), "the cursor stays where it was");
    press(&mut h, "notes:add");
    settle(h.state_mut(), &mut s);
    h.run_steps(3);
    is_first(&s, &[": flour and yeast"]);
    assert!(box_says(h.state()).is_none() && count(&h, "3 notes") && drawn(&h, "notes:card:2"));
    // Opened and left again: nothing.
    press(&mut h, "notes:new-text");
    assert!(drawn(&h, "notes:add"));
    press(&mut h, "notes:card:2");
    h.state_mut().editor = None;
    assert_eq!((s.notes().len(), h.state().dirty), (3, false));
}

/// "Checklist" pressed on and off in the box: the lines are the same.
#[test]
fn notes_box_turned_into_a_checklist_and_back_keeps_its_lines() {
    let (mut n, _) = page();
    type_box(&mut n, "flour\n\n yeast\n");
    let mut h = draw(n);
    for _ in 0..2 {
        press(&mut h, "notes:new-list");
        assert_eq!(box_says(h.state()).as_deref(), Some("flour\n\n yeast\n"));
    }
    press(&mut h, "notes:add");
    let book = h.state().book.as_ref().unwrap();
    assert_eq!((book.notes[0].text.as_str(), book.notes[0].items.len()), ("flour\n\n yeast", 0));
}

/// A note is opened while words are in the box: both are kept. If they can't be now, that is said and the box waits.
#[test]
fn notes_box_goes_in_before_another_note_opens() {
    let (mut n, mut s) = page();
    type_box(&mut n, "flour");
    n.open_from_wall("a");
    assert_eq!(n.editor.as_ref().map(|e| (e.id.as_str(), e.boxed)), Some(("a", false)));
    settle(&mut n, &mut s);
    is_first(&s, &[": flour"]);
    n.editor = None;
    type_box(&mut n, "tea");
    n.moving.set(true);
    n.open_from_wall("a");
    assert_eq!((n.said.as_deref(), n.editor.as_ref().map(|e| e.id.as_str())), (Some(MOVING_KEEPS_BOX), Some("a")));
    assert!(n.close_note(Closing::Done));
    assert_eq!(box_says(&n).as_deref(), Some("tea"));
    n.moving.set(false);
    n.open_from_wall("a");
    assert!(n.editor.as_ref().is_some_and(|e| e.id == "a"));
    settle(&mut n, &mut s);
    is_first(&s, &[": tea", ": flour"]);
}

/// Somebody else's words come into the box while a line is being typed there: the keyboard stays in that line.
#[test]
fn notes_box_on_screen_takes_in_what_others_wrote() {
    let letters = |h: &mut egui_kittest::Harness<'static, Notes>, words: &str| {
        h.input_mut().events.push(egui::Event::Text(words.into()));
        h.run_steps(2);
    };
    for list in [true, false] {
        let (n, mut s) = page();
        let mut h = draw(n);
        press(&mut h, if list { "notes:new-list" } else { "notes:new-text" });
        letters(&mut h, "flour\nyeast\n");
        run(h.state_mut(), &mut s, 0.0, 5);
        s.other(|b| {
            if list {
                b.notes[0].items[0] = (true, "rye flour".into());
            } else {
                b.notes[0].text = "rye flour\nyeast".into();
            }
        });
        look(h.state_mut(), &s);
        h.run_steps(3);
        letters(&mut h, "salt");
        assert_eq!(box_says(h.state()).as_deref(), Some("rye flour\nyeast\nsalt"), "list {list}");
        press(&mut h, "notes:add");
        settle(h.state_mut(), &mut s);
        let note = &s.notes()[0];
        if list {
            assert_eq!(note["items"], serde_json::json!([[true, "rye flour"], [false, "yeast"], [false, "salt"]]));
        } else {
            assert_eq!(note["text"], "rye flour\nyeast\nsalt");
        }
    }
}

/// Ctrl+Enter adds the note and the next one is typed on in the box, also after somebody else's words came into it.
#[test]
fn notes_box_on_screen_keeps_the_keyboard_after_ctrl_enter() {
    let letters = |h: &mut egui_kittest::Harness<'static, Notes>, words: &str| {
        h.input_mut().events.push(egui::Event::Text(words.into()));
        h.run_steps(2);
    };
    for theirs in [false, true] {
        let (n, mut s) = page();
        let mut h = draw(n);
        press(&mut h, "notes:new-text");
        letters(&mut h, "flour");
        run(h.state_mut(), &mut s, 0.0, 5);
        if theirs {
            s.other(|b| b.notes[0].text = "rye flour".into());
            look(h.state_mut(), &s);
            h.run_steps(3);
            assert_eq!(box_says(h.state()).as_deref(), Some("rye flour"));
        }
        h.input_mut().events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        });
        h.run_steps(4);
        letters(&mut h, "salt");
        assert_eq!(box_says(h.state()).as_deref(), Some("salt"), "somebody else's words: {theirs}");
        press(&mut h, "notes:add");
        settle(h.state_mut(), &mut s);
        is_first(&s, &[": salt", if theirs { ": rye flour" } else { ": flour" }]);
    }
}

/// The words drawn in `s`.
fn texts(s: &egui::Shape, out: &mut Vec<String>) {
    match s {
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
        _ => {}
    }
}

/// The empty box says that others see what is typed there, where others can open the notebook, and only there.
#[test]
fn notes_box_says_that_others_see_it() {
    let row = |id: &str, role: &str, with: Option<u64>| {
        let mut r = serde_json::json!({ "id": id, "name": id, "role": role, "owner": "", "state": "ok", "notes": 2 });
        // As the server says it: a number for one's own, nothing for somebody else's.
        if let Some(with) = with {
            r["shared_with"] = with.into();
        }
        r
    };
    let other = || row("f2", "owner", Some(3));
    for (rows, others) in [
        (vec![], false),
        (vec![row("f1", "owner", Some(0)), other()], false),
        (vec![row("f1", "owner", Some(1)), other()], true),
        (vec![row("f1", "edit", None), other()], true),
    ] {
        for list in [false, true] {
            let mut n = page().0;
            n.reply("list", 200, &serde_json::json!({ "state": "ok", "rows": rows }));
            let mut h = draw(n);
            if list {
                press(&mut h, "notes:new-list");
            }
            let mut said = vec![];
            h.output().shapes.iter().for_each(|s| texts(&s.shape, &mut said));
            let hint = if list { "One list item on each line" } else { "Take a note…" };
            let want = match (others, list) {
                (false, _) => hint.to_string(),
                (true, false) => format!("{hint} Others see it as you write"),
                (true, true) => format!("{hint}. Others see it as you write"),
            };
            assert_eq!(said.iter().filter(|t| t.starts_with(hint)).collect::<Vec<_>>(), [&want], "{rows:?}");
        }
    }
}

/// Two pages with a box each: they pause, lose answers, delete each other's notes, empty the box, make it a checklist and
/// back, and end at any moment. What a page called saved is there, and no word stands in two notes. What was saved from a
/// box that is then emptied and left is still there, in the Bin.
#[test]
fn notes_box_pages_that_end_lose_only_what_was_not_saved() {
    for seed in 1..=60u32 {
        let mut dice = seed.wrapping_mul(2_654_435_761);
        let mut roll = |of: u32| {
            dice ^= dice << 13;
            dice ^= dice >> 17;
            dice ^= dice << 5;
            dice % of
        };
        let (_, mut s) = page();
        let fresh = |s: &Server| {
            let mut n = page().0;
            answer(&mut n, Response::Opened(Notebook::parse(s.book.as_bytes()).unwrap(), s.book.clone()));
            n
        };
        // The page, the words that must be there, and whether this box was emptied before: the Bin gets the fullest version.
        let mut pages = [(fresh(&s), vec![], false), (fresh(&s), vec![], false)];
        let once = |s: &Server, step: u32, words: u32| {
            for w in 1..=words {
                let twice = all(s).iter().filter(|x| x.contains(&format!("w{w}w"))).count();
                assert!(twice < 2, "seed {seed}, step {step}: w{w}w is in {twice} notes: {:?}", all(s));
            }
        };
        let mut words = 0;
        for step in 0..400 {
            let who = roll(2) as usize;
            let (n, typed, emptied) = &mut pages[who];
            *emptied &= box_says(n).is_some();
            match roll(14) {
                0..=4 => {
                    words += 1;
                    let word = format!("w{words}w");
                    let was = box_says(n).unwrap_or_default();
                    type_box(n, &format!("{was}{}{word}", if roll(3) == 0 { "\n" } else { " " }));
                    typed.push(word);
                }
                5 => look(n, &s),
                6 if roll(3) == 0 => assert!(n.commit_draft()),
                7 if roll(6) == 0 => {
                    pages[who] = (fresh(&s), vec![], false);
                    continue;
                }
                8 if roll(6) == 0 => {
                    let there = n.book.as_ref().unwrap().active().next().map(|x| x.id.clone());
                    // Not the box's own: that one isn't on this page's wall.
                    let own = box_says(n).is_some();
                    if let Some(id) = there.filter(|_| !own) {
                        delete(n, &id);
                    }
                }
                9 if roll(2) == 0 && box_says(n).is_some() => {
                    let list = in_box(n).list;
                    in_box(n).set_list(!list);
                }
                10 if roll(3) == 0 && box_says(n).is_some() => {
                    let was = box_says(n).unwrap();
                    let left = roll(2) == 0;
                    // Taken out by hand: only what was saved, and is left at once, has to be in the Bin.
                    typed.retain(|w: &String| !was.contains(w.as_str()) || left && !*emptied && s.book.contains(w.as_str()));
                    type_box(n, "");
                    *emptied = true;
                    assert!(!left || n.commit_draft());
                }
                _ => {}
            }
            let (n, typed, _) = &mut pages[who];
            let line = [Line::Fine, Line::Fine, Line::Fine, Line::Away, Line::Lost][roll(5) as usize];
            tick(n, &mut s, line, f64::from(step) * 0.7);
            if !n.unsaved_work() && n.arrived.is_none() {
                for word in typed.iter() {
                    assert!(s.book.contains(word.as_str()), "seed {seed}, step {step}: {word} was called saved");
                }
            }
            if step % 20 == 0 {
                once(&s, step, words);
            }
        }
        for (mut n, typed, _) in pages {
            settle(&mut n, &mut s);
            assert!(n.commit_draft());
            settle(&mut n, &mut s);
            assert_eq!(frame(&mut n, &mut s, Line::Fine, 9999.0), "");
            for word in typed {
                assert!(s.book.contains(&word), "seed {seed}: {word} at the end");
            }
        }
        once(&s, 400, words);
    }
}
