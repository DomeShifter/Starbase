//! Card 700: nothing typed is cut or left out without a word. What a note, a checklist or a notebook has no room for stays
//! where it was typed, and why is said.

use super::book::{Item, MAX_ITEM, MAX_ITEMS, MAX_LABEL, MAX_LABELS, MAX_NOTES, MAX_TEXT, Note};
use super::box_tests::{box_says, type_box};
use super::clicks_tests::{draw, press};
use super::cursor_tests::{dialog, focus};
use super::state::{Closing, Editor, Eyes, LabelsUi, Notes};
use super::typing_tests::{all, run};
use super::unsaved_tests::{Server, done, open_note, page, settle};

type H = egui_kittest::Harness<'static, Notes>;

fn open(n: &mut Notes) -> &mut Editor {
    n.editor.as_mut().unwrap()
}

/// What was said since the last time.
fn said(n: &mut Notes) -> String {
    n.said.take().unwrap_or_default()
}

/// The same on screen, where it is on the message bar.
fn shown(h: &mut H) -> String {
    use starbase_design::ui::message_bar as bar;
    let now = bar::current(&h.ctx).map(|m| m.text).unwrap_or_default();
    bar::clear(&h.ctx, "app");
    now + &said(h.state_mut())
}

fn rows(count: usize) -> Vec<Item> {
    (0..count).map(|i| (false, format!("row {i}"))).collect()
}

fn key(h: &mut H, key: egui::Key) {
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
        h.run_steps(2);
    }
}

fn letters(h: &mut H, words: &str) {
    h.input_mut().events.push(egui::Event::Text(words.into()));
    h.run_steps(2);
}

/// The notebook has no room for another note.
fn fill(n: &mut Notes) {
    let one = n.book.as_ref().unwrap().notes[0].clone();
    let notes = &mut n.book.as_mut().unwrap().notes;
    let more = MAX_NOTES - notes.len();
    notes.extend((0..more).map(|i| Note { id: format!("old{i}"), ..one.clone() }));
}

/// `e` is open and has more than a note holds: said once while it is typed, and again at Done and Archive.
fn stays_whole(n: &mut Notes, s: &mut Server, why: &str) {
    let (before, stood) = (all(s), (open(n).title.clone(), open(n).lines(), open(n).new_item.clone()));
    let stands = |n: &mut Notes| (open(n).title.clone(), open(n).lines(), open(n).new_item.clone()) == stood;
    for how in [Closing::Done, Closing::Archive] {
        assert!(!n.close_note(how), "{why} {how:?}");
        assert!(said(n).contains(why) && stands(n), "{why} {how:?}");
    }
    let mut leave = Some(super::state::Leave::Address);
    assert!(n.hold_leave(&mut leave).is_none() && n.confirm_close.take().is_some() && n.unsaved_work(), "leaving asks");
    said(n);
    settle(n, s);
    assert_eq!(all(s), before);
}

#[test]
fn notes_limits_too_long_a_text_is_said_once_and_stays_whole() {
    for boxed in [false, true] {
        let (mut n, mut s) = page();
        if boxed {
            type_box(&mut n, "words");
        } else {
            open_note(&mut n, "a");
        }
        open(&mut n).text = "é".repeat(MAX_TEXT + 1);
        assert!(run(&mut n, &mut s, 0.0, 5).is_empty());
        assert!(said(&mut n).contains("100,000"), "{boxed}");
        open(&mut n).text.push('é');
        assert!(run(&mut n, &mut s, 5.0, 20).is_empty());
        assert_eq!(said(&mut n), "", "once");
        stays_whole(&mut n, &mut s, "100,000");
        open(&mut n).text = "é".repeat(MAX_TEXT);
        assert_eq!(run(&mut n, &mut s, 30.0, 5), ["save"]);
        open(&mut n).text.push('é');
        run(&mut n, &mut s, 40.0, 5);
        assert!(said(&mut n).contains("100,000"), "again, after it was kept");
        open(&mut n).text.pop();
        done(&mut n, &mut s);
        assert!(all(&s).iter().any(|t| t.chars().filter(|c| *c == 'é').count() == MAX_TEXT));
    }
}

#[test]
fn notes_limits_too_long_a_title_stays_whole() {
    let (mut n, mut s) = page();
    open_note(&mut n, "a");
    open(&mut n).title = "t".repeat(MAX_TEXT + 1);
    stays_whole(&mut n, &mut s, "100,000");
}

/// Whoever presses Delete wants the note gone: it goes to the Bin with all there is room for.
#[test]
fn notes_limits_delete_is_never_refused() {
    let fits = "w".repeat(MAX_ITEM);
    let cases = [
        (vec!["é".repeat(MAX_TEXT + 1)], "", false),
        (vec!["one".into(), format!("{fits}w")], "", true),
        (vec!["one".into()], "last", true),
        (vec!["w".into(); MAX_ITEMS], "eggs", true),
    ];
    for (lines, item, list) in cases {
        let (mut n, mut s) = page();
        open_note(&mut n, "a");
        let e = open(&mut n);
        if list {
            (e.list, e.text, e.items) = (true, String::new(), lines.iter().map(|l| (false, l.clone())).collect());
        } else {
            e.text = lines[0].clone();
        }
        e.new_item = item.into();
        assert!(n.close_note(Closing::Delete) && n.editor.is_none());
        settle(&mut n, &mut s);
        assert!(s.binned("a") && !n.unsaved_work());
        let note = n.book.as_ref().unwrap().get("a").unwrap().clone();
        if list {
            let more = [item.to_string()].into_iter().filter(|i| !i.is_empty());
            let kept: Vec<String> = lines.iter().map(|l| l.chars().take(MAX_ITEM).collect()).chain(more).take(MAX_ITEMS).collect();
            assert_eq!(note.items.into_iter().map(|i| i.1).collect::<Vec<_>>(), kept);
        } else {
            assert_eq!(note.text, "é".repeat(MAX_TEXT));
        }
    }
}

/// A note that another program made too long is only cut if somebody writes in it: never here.
#[test]
fn notes_limits_a_long_note_that_is_only_opened_stays_as_it_is() {
    let (mut n, mut s) = page();
    s.other(|b| b.notes[0].text = "w".repeat(MAX_TEXT + 9));
    super::unsaved_tests::look(&mut n, &s);
    open_note(&mut n, "a");
    assert!(n.close_note(Closing::Done) && !n.dirty);
    open_note(&mut n, "a");
    open(&mut n).pinned = true;
    done(&mut n, &mut s);
    assert_eq!((s.text("a").unwrap().len(), said(&mut n).as_str()), (MAX_TEXT + 9, ""));
}

#[test]
fn notes_limits_a_checklist_says_what_it_has_no_room_for() {
    let (long, fits) = ("w".repeat(MAX_ITEM + 1), "w".repeat(MAX_ITEM));
    // (the rows, "List item", what is said)
    let cases = [
        (rows(MAX_ITEMS + 1), "", "500 rows"),
        (rows(MAX_ITEMS), "eggs", "500 rows"),
        (vec![(false, long.clone())], "", "1,000"),
        (rows(1), long.as_str(), "1,000"),
    ];
    for (items, item, why) in cases {
        let (mut n, mut s) = page();
        open_note(&mut n, "a");
        let e = open(&mut n);
        (e.list, e.text, e.items, e.new_item) = (true, String::new(), items, item.into());
        stays_whole(&mut n, &mut s, why);
        open(&mut n).items.truncate(if item.is_empty() { MAX_ITEMS - 1 } else { 1 });
        open(&mut n).items.retain(|i| i.1 != long);
        open(&mut n).new_item = if item.is_empty() { fits.clone() } else { "last".into() };
        done(&mut n, &mut s);
        assert!(all(&s)[0].ends_with(if item.is_empty() { &fits } else { "last" }), "{why}");
    }
}

/// Blank rows are none, and exactly what there is room for goes in.
#[test]
fn notes_limits_a_full_checklist_with_blank_rows_is_kept() {
    let (mut n, mut s) = page();
    open_note(&mut n, "a");
    let e = open(&mut n);
    (e.list, e.text, e.items) = (true, String::new(), rows(MAX_ITEMS - 1));
    e.items.insert(3, (false, "  ".into()));
    e.items.push((false, String::new()));
    e.new_item = "last".into();
    done(&mut n, &mut s);
    let kept = s.notes().iter().find(|x| x["id"] == "a").unwrap()["items"].as_array().unwrap().len();
    assert_eq!((kept, said(&mut n).as_str()), (MAX_ITEMS, ""));
}

/// Enter in "List item": the words stay in the field if there is no room for them.
#[test]
fn notes_limits_enter_keeps_the_words_of_a_row_that_does_not_fit() {
    for (count, item, why) in [(MAX_ITEMS, "eggs".to_string(), "500 rows"), (1, "w".repeat(MAX_ITEM + 1), "1,000")] {
        let (mut n, _) = page();
        open_note(&mut n, "a");
        let e = open(&mut n);
        (e.list, e.text, e.items) = (true, String::new(), rows(count));
        let mut h = dialog(n);
        // Under the title and the rows.
        focus(&mut h, 1 + count);
        letters(&mut h, &item);
        key(&mut h, egui::Key::Enter);
        let n = h.state_mut();
        let e = open(n);
        assert_eq!((e.new_item.as_str(), e.items.len()), (item.as_str(), count));
        assert!(said(n).contains(why), "{why}");
    }
}

/// "Checklist" and back: the text has its layout again, and the rows their ticks.
#[test]
fn notes_limits_checklist_and_back_gives_the_text_back() {
    let layout = "services:\n\n    web:\n        image: a \n\n\n";
    let (mut n, mut s) = page();
    open_note(&mut n, "a");
    open(&mut n).text = layout.into();
    run(&mut n, &mut s, 0.0, 5);
    let mut h = draw(n);
    press(&mut h, "notes:note-list");
    assert_eq!(open(h.state_mut()).lines(), "services:\nweb:\nimage: a");
    // Saved as a checklist meanwhile, and a row ticked.
    run(h.state_mut(), &mut s, 10.0, 5);
    open(h.state_mut()).items[1].0 = true;
    press(&mut h, "notes:note-list");
    let e = open(h.state_mut());
    assert_eq!((e.text.as_str(), e.items.len()), (layout, 0));
    press(&mut h, "notes:note-list");
    let ticks: Vec<bool> = open(h.state_mut()).items.iter().map(|i| i.0).collect();
    assert_eq!(ticks, [false, true, false], "the ticks too");
    press(&mut h, "notes:note-list");
    done(h.state_mut(), &mut s);
    assert_eq!(s.text("a").as_deref(), Some(layout.trim_end()));
}

/// Words in "List item" are in the text, and back in the field; other rows or another text are never replaced by old ones.
#[test]
fn notes_limits_checklist_and_back_never_brings_back_old_words() {
    let (mut n, _) = page();
    open_note(&mut n, "a");
    let e = open(&mut n);
    (e.list, e.text, e.items, e.new_item) = (true, String::new(), vec![(true, "one".into()), (false, "two".into())], "three".into());
    e.turn();
    assert_eq!((e.text.as_str(), e.new_item.as_str()), ("one\ntwo\nthree", ""));
    e.turn();
    assert_eq!((e.lines().as_str(), e.items[0].0, e.new_item.as_str()), ("one\ntwo", true, "three"));
    e.turn();
    e.text.push_str("\n\n  four");
    e.turn();
    assert_eq!((e.lines().as_str(), e.new_item.as_str()), ("one\ntwo\nthree\nfour", ""));
    e.items.remove(0);
    e.turn();
    assert_eq!(e.text, "two\nthree\nfour");
    e.turn();
    e.new_item = "five".into();
    e.turn();
    assert_eq!(e.text, "two\nthree\nfour\nfive");
}

/// "Checklist" after somebody else turned the note back: their words are on screen, and stay.
#[test]
fn notes_limits_checklist_after_somebody_else_turned_it_keeps_the_words() {
    for list in [false, true] {
        let (mut n, mut s) = page();
        open_note(&mut n, "a");
        let e = open(&mut n);
        if list {
            (e.list, e.text, e.items) = (true, String::new(), vec![(true, "one".into()), (false, "two".into())]);
        } else {
            e.text = "one\ntwo".into();
        }
        run(&mut n, &mut s, 0.0, 5);
        open(&mut n).turn();
        run(&mut n, &mut s, 10.0, 5);
        s.other(|b| {
            let a = b.notes.iter_mut().find(|x| x.id == "a").unwrap();
            assert_eq!(a.is_list(), !list, "saved the other way round");
            (a.text, a.items) =
                if list { (String::new(), vec![(false, "one".into()), (false, "two".into())]) } else { ("one\ntwo".into(), Vec::new()) };
        });
        super::unsaved_tests::look(&mut n, &s);
        assert_eq!((open(&mut n).list, open(&mut n).lines().as_str()), (list, "one\ntwo"), "theirs is on screen");
        open(&mut n).turn();
        assert_eq!((open(&mut n).list, open(&mut n).lines().as_str()), (!list, "one\ntwo"));
        if !list {
            open(&mut n).new_item = "three".into();
        }
        done(&mut n, &mut s);
        assert!(all(&s).iter().any(|t| t.contains("one") && t.contains("two") && (list || t.contains("three"))), "{:?}", all(&s));
    }
}

/// A text that is too long for a checklist stays a text.
#[test]
fn notes_limits_too_long_a_text_does_not_become_a_checklist() {
    let lines = |count: usize| vec!["w"; count].join("\n");
    for text in [lines(MAX_ITEMS + 1), format!("one\n{}", "w".repeat(MAX_ITEM + 1))] {
        for boxed in [false, true] {
            let (mut n, _) = page();
            if boxed {
                type_box(&mut n, &text);
            } else {
                open_note(&mut n, "a");
                open(&mut n).text = text.clone();
            }
            let mut h = draw(n);
            h.set_size(egui::vec2(900.0, 20_000.0)); // the button is below all 501 lines
            h.run_steps(4);
            press(&mut h, if boxed { "notes:new-list" } else { "notes:note-list" });
            assert!(shown(&mut h).contains("checklist"), "{boxed}");
            let e = open(h.state_mut());
            assert!(!e.list && e.text == text, "{boxed}");
        }
    }
    let (mut n, _) = page();
    open_note(&mut n, "a");
    open(&mut n).text = format!("{}\n\n", lines(MAX_ITEMS));
    open(&mut n).turn();
    assert_eq!(open(&mut n).items.len(), MAX_ITEMS);
}

fn labels(n: &Notes, id: &str) -> (Vec<String>, Vec<String>) {
    let book = n.book.as_ref().unwrap();
    (book.get(id).unwrap().labels.clone(), book.labels.clone())
}

/// A label typed in the open note, and no Enter: Done takes it.
#[test]
fn notes_limits_a_label_without_enter_is_kept_at_done() {
    let (mut n, mut s) = page();
    assert!(n.book.as_mut().unwrap().add_label("Home"));
    for (typed, on, listed) in [(" Shop ", vec!["Shop"], vec!["Home", "Shop"]), ("hOME", vec!["Shop", "Home"], vec!["Home", "Shop"])] {
        open_note(&mut n, "a");
        open(&mut n).new_label = typed.into();
        done(&mut n, &mut s);
        assert_eq!(labels(&n, "a"), (on.iter().map(|l| l.to_string()).collect(), listed.iter().map(|l| l.to_string()).collect()));
    }
}

/// One there is no room for stays in its field, at Enter and at Done, and is no reason to keep a note that is deleted.
#[test]
fn notes_limits_a_label_that_does_not_fit_stays_in_its_field() {
    let long = "l".repeat(MAX_LABEL + 1);
    for (listed, typed, why) in [(1, long.as_str(), "50"), (MAX_LABELS, "Shop", "100 labels")] {
        let (mut n, _) = page();
        n.book.as_mut().unwrap().labels = (0..listed).map(|i| format!("l{i}")).collect();
        open_note(&mut n, "a");
        let mut h = draw(n);
        press(&mut h, "notes:note-label-new");
        letters(&mut h, typed);
        key(&mut h, egui::Key::Enter);
        assert!(shown(&mut h).contains(why) && open(h.state_mut()).new_label == typed, "{why}");
        let n = h.state_mut();
        assert!(!n.close_note(Closing::Done));
        assert!(said(n).contains(why) && open(n).new_label == typed, "{why}");
        assert!(n.close_note(Closing::Delete) && n.editor.is_none());
        assert_eq!(labels(n, "a").0, [""; 0]);
    }
}

fn labels_window(labels: &[&str]) -> H {
    let (mut n, _) = page();
    let rows = labels.iter().map(|l| (l.to_string(), l.to_string())).collect();
    n.book.as_mut().unwrap().labels = labels.iter().map(|l| l.to_string()).collect();
    n.labels_ui = Some(LabelsUi { rows, ..LabelsUi::default() });
    draw(n)
}

#[test]
fn notes_limits_edit_labels_takes_the_new_one_at_done() {
    // (typed, the labels then, what is said: the window stays open)
    let long = "l".repeat(MAX_LABEL + 1);
    for (typed, then, why) in [("Shop", vec!["Home", "Shop"], ""), ("home", vec!["Home"], ""), ("  ", vec!["Home"], ""), (&long, vec!["Home"], "50")]
    {
        let mut h = labels_window(&["Home"]);
        press(&mut h, "notes:label-new");
        letters(&mut h, typed);
        press(&mut h, "notes:labels-done");
        let words = shown(&mut h);
        let n = h.state_mut();
        assert_eq!((n.book.as_ref().unwrap().labels.clone(), n.labels_ui.is_some()), (then.iter().map(|l| l.to_string()).collect(), !why.is_empty()));
        assert!(words.contains(why) && words.is_empty() == why.is_empty(), "{typed}");
        assert!(why.is_empty() || n.labels_ui.as_ref().unwrap().new == typed);
    }
}

/// Escape and the cross take nothing that wasn't confirmed.
#[test]
fn notes_limits_edit_labels_closed_adds_nothing() {
    for cross in [false, true] {
        let mut h = labels_window(&["Home"]);
        press(&mut h, "notes:label-new");
        letters(&mut h, "Shop");
        if cross {
            // It has no name of its own: right above the field, in the title's row.
            let field = crate::house::target_drawn(&h.ctx, "notes:label-new").unwrap();
            let pos = field.right_top() + egui::vec2(-16.0, -34.0);
            h.input_mut().events.push(egui::Event::PointerMoved(pos));
            h.run_steps(2);
            for pressed in [true, false] {
                let button = egui::PointerButton::Primary;
                h.input_mut().events.push(egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() });
                h.run_steps(3);
            }
        } else {
            // The first one only leaves the field.
            key(&mut h, egui::Key::Escape);
            key(&mut h, egui::Key::Escape);
        }
        assert!(h.state().labels_ui.is_none(), "{cross}");
        assert_eq!(h.state().book.as_ref().unwrap().labels, ["Home"], "{cross}");
    }
}

#[test]
fn notes_limits_edit_labels_says_why_a_name_is_not_taken() {
    let long = "l".repeat(MAX_LABEL + 1);
    for (target, typed, why) in [
        ("notes:label-new", "home", "already"),
        ("notes:label-new", long.as_str(), "50"),
        ("notes:label-row:1", "Home", "already"),
        ("notes:label-row:1", long.as_str(), "50"),
    ] {
        let mut h = labels_window(&["Home", "Work"]);
        press(&mut h, target);
        if target != "notes:label-new" {
            h.state_mut().labels_ui.as_mut().unwrap().rows[1].1.clear();
        }
        letters(&mut h, typed);
        key(&mut h, egui::Key::Enter);
        assert!(shown(&mut h).contains(why), "{target} {typed}");
        assert_eq!(h.state().book.as_ref().unwrap().labels, ["Home", "Work"]);
    }
}

/// The box's words can't go into the notebook now: a note opens all the same, and they come back when it closes.
#[test]
fn notes_limits_a_note_opens_while_the_box_can_not_be_saved() {
    for why in ["moved", "full", "100,000"] {
        let (mut n, mut s) = page();
        let words = if why == "100,000" { "w".repeat(MAX_TEXT + 1) } else { "flour".into() };
        type_box(&mut n, &words);
        match why {
            "moved" => n.moving.set(true),
            "full" => fill(&mut n),
            _ => {}
        }
        n.open_from_wall("a");
        assert!(said(&mut n).contains(why), "{why}");
        assert!(n.editor.as_ref().is_some_and(|e| e.id == "a" && !e.boxed), "{why}");
        assert!(n.unsaved_work(), "{why}: closing the page asks");
        assert!(n.close_note(Closing::Done));
        assert_eq!(box_says(&n).as_deref(), Some(words.as_str()), "{why}");
        // Leaving with both open: the box has its say too.
        n.open_from_wall("a");
        let mut leave = Some(super::state::Leave::Address);
        assert!(n.hold_leave(&mut leave).is_none() && n.confirm_close.take().is_some(), "{why}");
        assert_eq!(box_says(&n).as_deref(), Some(words.as_str()), "{why}");
        // Now there is room.
        n.open_from_wall("a");
        n.moving.set(false);
        n.book.as_mut().unwrap().notes.truncate(2);
        assert!(n.close_note(Closing::Done));
        type_box(&mut n, "flour");
        assert!(n.commit_draft());
        settle(&mut n, &mut s);
        assert!(all(&s).contains(&": flour".to_string()) && !n.unsaved_work(), "{why}");
    }
}

/// The note that is opened over the box is gone by then: the box is there at once.
#[test]
fn notes_limits_the_box_stays_if_there_is_no_note_to_open() {
    let (mut n, _) = page();
    type_box(&mut n, "flour");
    n.moving.set(true);
    n.open_from_wall("nobody");
    assert_eq!(box_says(&n).as_deref(), Some("flour"));
}

/// A full notebook is said at the pause, once, and the words go in by themselves when there is room.
#[test]
fn notes_limits_a_full_notebook_is_said_once_at_the_pause() {
    let (mut n, _) = page();
    fill(&mut n);
    type_box(&mut n, "flour");
    let mut heard = vec![];
    for t in 0..40 {
        if t == 20 {
            type_box(&mut n, "flour and yeast");
        }
        n.write_open(t.into(), Eyes::Here);
        heard.extend(n.said.take());
        assert!(!n.dirty && n.unsaved_work());
    }
    assert_eq!(heard, [super::state::FULL]);
    n.book.as_mut().unwrap().notes.pop();
    for t in 40..60 {
        n.write_open(t.into(), Eyes::Here);
    }
    assert_eq!(n.book.as_ref().unwrap().notes[0].text, "flour and yeast");
    assert!(n.dirty && n.said.is_none());
}
