//! Card 628: Document details, driven as a person does: the menu, clicks and keys; others change the document
//! underneath by commands.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use wordcraft_doc::Document;
use wordcraft_engine::io;

use super::*;
use crate::shell_tests::{Win, body_text, click, click_target, keys, menu, run, steps, type_text, window};

type H = Harness<'static, Win>;

const NO_FIELD: [bool; 4] = [false; 4];
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAEklEQVR4nGP4z8AARwjWfwYGAG+qB/lC/d2tAAAAAElFTkSuQmCC";

fn core() -> CoreProps {
    CoreProps {
        title: "Spring garden plan".into(),
        creator: "Ada Finch".into(),
        keywords: "garden, club".into(),
        last_modified_by: "Ada (ada)".into(),
        modified: "2026-12-25T14:21:07Z".into(),
        ..CoreProps::default()
    }
}

fn with(core: CoreProps) -> H {
    let mut h = window(1200.0);
    let mut doc = Document::from_text("Tea is on the long table.\nSoil and pots.");
    doc.core = core;
    h.state_mut().app.session.set_document(doc);
    steps(&mut h, 4);
    h
}

fn garden() -> H {
    with(core())
}

fn open(h: &mut H) {
    menu(h, &["File", "Document details"]);
    steps(h, 2);
    assert!(is_open(h));
}

fn is_open(h: &H) -> bool {
    h.state().shell.details.is_open()
}

fn shown(h: &mut H) -> Value {
    h.state_mut().state()["details"].clone()
}

fn typed(h: &mut H, field: &str) -> String {
    shown(h)["fields"][field].as_str().unwrap().into()
}

/// Everything in the box replaced by `text`, pasted.
fn write(h: &mut H, field: &str, text: &str) {
    click_target(h, &format!("details:{field}"));
    keys(h, Modifiers::COMMAND, Key::A);
    if text.is_empty() {
        keys(h, Modifiers::NONE, Key::Delete);
    } else {
        h.input_mut().events.push(Event::Paste(text.into()));
        steps(h, 2);
    }
}

fn save(h: &mut H) {
    click_target(h, "details:save");
    steps(h, 2);
}

fn now(h: &H) -> CoreProps {
    h.state().app.session.doc.core.clone()
}

/// What tells whether anything was sent.
fn mark(h: &H) -> (u64, u64, bool, CoreProps) {
    let s = &h.state().app.session;
    (s.rev(), s.undo_mark(), s.dirty, s.doc.core.clone())
}

fn on_screen(h: &H, words: &str) -> bool {
    h.query_all(By::new().label(words)).next().is_some()
}

fn place(h: &H, name: &str) -> Pos2 {
    let at = crate::shell::targets(&h.ctx)[name].clone();
    pos2(at[0].as_f64().expect(name) as f32, at[1].as_f64().unwrap() as f32)
}

fn button(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

fn key(key: Key, repeat: bool) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat, modifiers: Modifiers::NONE }
}

fn let_go(h: &mut H, key: Key) {
    one_frame(h, vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
}

fn one_frame(h: &mut H, events: Vec<Event>) {
    h.input_mut().events.extend(events);
    steps(h, 1);
}

#[test]
fn only_the_field_that_was_changed_differs_and_one_undo_takes_it_back() {
    let mut h = garden();
    open(&mut h);
    let before = mark(&h);
    write(&mut h, "title", "Autumn");
    save(&mut h);
    assert!(!is_open(&h));
    assert_eq!(now(&h), CoreProps { title: "Autumn".into(), ..core() });
    assert_eq!((h.state().app.session.undo_mark(), h.state().app.session.dirty), (before.1 + 1, true), "one step");
    assert!(h.state().app.session.last_command.is_none(), "Repeat has nothing to write again");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(now(&h), core());
}

/// The command is given the touched fields alone: the others may have been changed since they were read.
#[test]
fn a_field_that_was_not_touched_is_not_sent() {
    let mut o = Open { document: 0, fields: Default::default(), editable: [true; 4], counted: Counted::default() };
    let mut h = garden();
    for ((_, _, get), f) in FIELDS.iter().zip(&mut o.fields) {
        (f.saved, f.typed) = (get(&core()).into(), get(&core()).into());
    }
    o.fields[0].typed = "Autumn".into();
    run(&mut h, COMMAND, json!({"author": "Bo", "subject": "Plants", "keywords": "x"}));
    assert!(o.save(&mut h.state_mut().app, true));
    let is = now(&h);
    assert_eq!((&*is.title, &*is.creator, &*is.subject, &*is.keywords), ("Autumn", "Bo", "Plants", "x"));
}

#[test]
fn with_nothing_changed_save_is_grey_and_nothing_is_sent() {
    let mut h = garden();
    open(&mut h);
    let before = mark(&h);
    write(&mut h, "title", "Autumn");
    write(&mut h, "title", "Spring garden plan");
    save(&mut h);
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(is_open(&h));
    assert_eq!(mark(&h), before);
    // A click beside the window leaves it and what was typed.
    write(&mut h, "subject", "Plants");
    one_frame(&mut h, vec![Event::PointerMoved(pos2(5.0, 880.0)), button(pos2(5.0, 880.0), true)]);
    one_frame(&mut h, vec![button(pos2(5.0, 880.0), false)]);
    steps(&mut h, 2);
    assert_eq!((is_open(&h), typed(&mut h, "subject")), (true, "Plants".into()));
    for end in ["details:cancel", "details:cross"] {
        click_target(&mut h, end);
        assert!(!is_open(&h), "{end}");
        open(&mut h);
        assert_eq!(typed(&mut h, "subject"), "", "{end}: gone");
        write(&mut h, "subject", "Plants");
    }
    assert_eq!(mark(&h), before);
}

fn parts(file: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).unwrap();
            (f.name().to_string(), bytes)
        })
        .collect()
}

/// `file` with a company in it, which Docs has no way to set.
fn with_company(file: &[u8]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts(file) {
        z.start_file(&name, zip::write::SimpleFileOptions::default()).unwrap();
        let text = String::from_utf8_lossy(&bytes).replace("</Properties>", "<Company>Green Corner Club</Company></Properties>");
        z.write_all(if name == "docProps/app.xml" { text.as_bytes() } else { &bytes }).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// A Word file with comments, suggestions, a picture, properties of its own and a company.
fn full_file() -> Vec<u8> {
    let mut h = garden();
    run(&mut h, "file.properties", json!({"custom": {"Status": "draft"}, "category": "Clubs"}));
    run(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 3}}));
    let id = h.state_mut().app.run("review.newComment", json!({"text": "Which tea?"})).unwrap()["id"].clone();
    run(&mut h, "review.reply", json!({"id": id, "text": "Mint"}));
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "select.range", json!({"anchor": {"block": 1, "off": 0}, "focus": {"block": 1, "off": 0}}));
    run(&mut h, "text.insert", json!({"text": "Good "}));
    with_company(&io::save_bytes("garden.docx", &h.state().app.session.doc).unwrap())
}

#[test]
fn in_the_written_file_only_the_properties_differ() {
    let mut h = window(1200.0);
    h.state_mut().app.session.set_document(io::open_bytes("garden.docx", &full_file()).unwrap());
    steps(&mut h, 4);
    let written = |h: &H| parts(&io::save_bytes("garden.docx", &h.state().app.session.doc).unwrap());
    let plain = written(&h);
    let has = |part: &str, words: &str| plain.get(part).is_some_and(|b| String::from_utf8_lossy(b).contains(words));
    assert!(has("docProps/app.xml", "Green Corner Club") && has("docProps/custom.xml", "draft") && has("word/document.xml", "<w:ins "));
    assert!(has("word/comments.xml", "Mint") && plain.keys().any(|k| k.starts_with("word/media/")), "{:?}", plain.keys());
    open(&mut h);
    write(&mut h, "subject", "Plants");
    save(&mut h);
    let ours = written(&h);
    let differ: Vec<&String> = ours.iter().filter(|(k, v)| plain.get(*k) != Some(v)).map(|(k, _)| k).collect();
    assert_eq!((differ, ours.len()), (vec![&"docProps/core.xml".to_string()], plain.len()));
    let core = |p: &BTreeMap<String, Vec<u8>>| String::from_utf8(p["docProps/core.xml"].clone()).unwrap();
    let without = |s: String| s.replace("<dc:subject>Plants</dc:subject>", "").replace("<dc:subject></dc:subject>", "").replace("<dc:subject/>", "");
    assert!(core(&ours).contains("Plants"));
    assert_eq!(without(core(&ours)), without(core(&plain)));
}

#[test]
fn every_text_comes_back_from_the_file_as_it_was_typed() {
    let long: String = "Übung 7 ".chars().cycle().take(starbase_design::ui::DETAIL_MOST - 1).chain(['x']).collect();
    for text in ["& < > \" '", "خطة الحديقة", "Garden 🌷👩🏽‍🌾", &long, ""] {
        let mut h = garden();
        h.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
        open(&mut h);
        for (id, ..) in FIELDS {
            write(&mut h, id, text);
            assert_eq!(typed(&mut h, id), text);
        }
        save(&mut h);
        assert!(!is_open(&h));
        let file = io::save_bytes("garden.docx", &h.state().app.session.doc).unwrap();
        let back = io::open_bytes("garden.docx", &file).unwrap().core;
        for (id, _, get) in FIELDS {
            assert_eq!(get(&back), text, "{id}");
        }
    }
}

#[test]
fn a_long_text_in_the_file_is_kept_unless_it_is_changed() {
    let long = "word ".repeat(80);
    let mut h = with(CoreProps { title: long.clone(), ..core() });
    open(&mut h);
    assert_eq!(typed(&mut h, "title"), long);
    click_target(&mut h, "details:title");
    type_text(&mut h, "more");
    assert_eq!(typed(&mut h, "title"), long, "there is no room for more");
    write(&mut h, "subject", "Plants\nand\tpots");
    save(&mut h);
    assert_eq!((now(&h).title, now(&h).subject), (long, "Plants and pots".into()));
}

type Change = fn(&mut H);
/// Everything by which somebody may only look.
const LOOKING: [(&str, Change); 7] = [
    ("a viewer, or Viewing, or an older version", |h| h.state_mut().app.session.view.viewing = true),
    ("a commenter", |h| h.state_mut().app.session.view.commenting = true),
    ("read only", |h| h.state_mut().app.session.doc.settings.protection = Some("readOnly".into())),
    ("comments only", |h| h.state_mut().app.session.doc.settings.protection = Some("comments".into())),
    ("forms", |h| h.state_mut().app.session.doc.settings.protection = Some("forms".into())),
    ("tracked changes only", |h| h.state_mut().app.session.doc.settings.protection = Some("trackedChanges".into())),
    ("not a file one may change", |h| h.state_mut().app.session.view.viewing = true),
];

#[test]
fn whoever_may_not_change_it_sees_text_and_close() {
    for (who, change) in LOOKING {
        let mut h = garden();
        change(&mut h);
        steps(&mut h, 2);
        open(&mut h);
        let before = mark(&h);
        assert_eq!(shown(&mut h)["editable"], json!(NO_FIELD), "{who}");
        for words in [LOOK_ONLY, "Ada Finch", "None", "Ada", "25 Dec 2026 (14:21)", "Close"] {
            assert!(on_screen(&h, words), "{who}: {words}");
        }
        assert!(!on_screen(&h, TRAVELS) && !on_screen(&h, "Save") && !on_screen(&h, "Cancel"), "{who}");
        click_target(&mut h, "details:title");
        type_text(&mut h, "x");
        assert!(is_open(&h), "{who}");
        click_target(&mut h, "details:close");
        assert!(!is_open(&h), "{who}");
        assert_eq!(mark(&h), before, "{who}");
        assert_eq!(body_text(&mut h).trim_end(), "Tea is on the long table.\nSoil and pots.", "{who}");
    }
}

#[test]
fn when_the_right_goes_the_typed_words_stay_to_copy_and_nothing_is_sent() {
    for (who, change) in LOOKING {
        let mut h = garden();
        open(&mut h);
        write(&mut h, "title", "Autumn");
        let before = now(&h);
        // The click was meant for Save, which isn't there any more.
        let at = place(&h, "details:save");
        one_frame(&mut h, vec![Event::PointerMoved(at), button(at, true)]);
        change(&mut h);
        one_frame(&mut h, vec![button(at, false)]);
        steps(&mut h, 2);
        assert!(is_open(&h) && on_screen(&h, "Autumn") && on_screen(&h, LOOK_ONLY), "{who}");
        assert_eq!(shown(&mut h)["editable"], json!(NO_FIELD), "{who}");
        keys(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!((is_open(&h), now(&h)), (false, before), "{who}: Enter is Close now");
        assert!(!h.state().app.session.dirty, "{who}");
    }
}

/// The person's rights to the file, without the engine knowing of them.
#[test]
fn the_rights_to_the_file_count_too() {
    let mut h = garden();
    let w = h.state_mut();
    let mut d = Details::default();
    d.open(&w.app, false);
    assert_eq!(d.open.as_ref().unwrap().editable, [false; 4]);
    let mut o = d.open.take().unwrap();
    (o.fields[0].typed, o.editable) = ("Autumn".into(), [true; 4]);
    assert!(!o.save(&mut w.app, false));
    assert_eq!(w.app.session.doc.core, core());
}

#[test]
fn another_document_closes_it_and_gets_nothing() {
    let mut h = garden();
    open(&mut h);
    write(&mut h, "title", "Autumn");
    let mut doc = Document::from_text("Another");
    doc.core.title = "Other".into();
    h.state_mut().app.session.set_document(doc);
    one_frame(&mut h, vec![Event::Text("lost".into()), key(Key::Enter, false)]);
    steps(&mut h, 6);
    assert_eq!((is_open(&h), now(&h).title, body_text(&mut h).trim_end()), (false, "Other".into(), "Another"), "nor what was typed for it");
}

#[test]
fn an_untouched_field_follows_and_a_touched_one_keeps_the_words() {
    let mut h = garden();
    open(&mut h);
    write(&mut h, "title", "Autumn");
    run(&mut h, COMMAND, json!({"subject": "Plants"}));
    assert_eq!((typed(&mut h, "title"), typed(&mut h, "subject")), ("Autumn".into(), "Plants".into()));
    assert!(!on_screen(&h, starbase_design::ui::DETAIL_OVERTAKEN));
    // The same frame brings somebody's title and Enter: Save waits until it has been said.
    h.state_mut().app.run(COMMAND, json!({"title": "Winter"})).unwrap();
    one_frame(&mut h, vec![key(Key::Enter, false)]);
    assert_eq!((is_open(&h), now(&h).title), (true, "Winter".into()));
    let_go(&mut h, Key::Enter);
    steps(&mut h, 2);
    assert!(on_screen(&h, starbase_design::ui::DETAIL_OVERTAKEN));
    assert_eq!((typed(&mut h, "title"), shown(&mut h)["overtaken"].clone()), ("Autumn".into(), json!([true, false, false, false])));
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!((is_open(&h), now(&h).title, now(&h).subject), (false, "Autumn".into(), "Plants".into()));
    // Undo from elsewhere is a change like any other.
    open(&mut h);
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(typed(&mut h, "title"), "Winter");
    // Somebody else gave it the very words that stand here: nothing is left to save.
    write(&mut h, "title", "Autumn");
    run(&mut h, COMMAND, json!({"title": "Autumn"}));
    let before = mark(&h);
    save(&mut h);
    assert!(is_open(&h) && !on_screen(&h, starbase_design::ui::DETAIL_OVERTAKEN));
    assert_eq!(mark(&h), before);
}

#[test]
fn text_on_the_page_changes_the_numbers_only() {
    let mut h = garden();
    open(&mut h);
    write(&mut h, "title", "Autumn");
    assert_eq!(shown(&mut h)["words"], 9);
    run(&mut h, "text.insert", json!({"text": "Two more "}));
    let w = shown(&mut h);
    assert_eq!((&w["words"], &w["fields"]["title"], &w["overtaken"]), (&json!(11), &json!("Autumn"), &json!(NO_FIELD)));
    save(&mut h);
    assert_eq!(now(&h).title, "Autumn", "Save didn't have to wait");
}

#[test]
fn two_things_in_one_frame() {
    // A letter and the click on Save: the letter counts.
    let mut h = garden();
    open(&mut h);
    write(&mut h, "title", "Autumn");
    let at = place(&h, "details:save");
    one_frame(&mut h, vec![Event::PointerMoved(at)]);
    let marked = h.state().app.session.undo_mark();
    one_frame(&mut h, vec![Event::Text("s".into()), button(at, true), button(at, false)]);
    steps(&mut h, 3);
    assert_eq!((is_open(&h), now(&h).title), (false, "Autumns".into()));
    // Save twice: one step.
    open(&mut h);
    write(&mut h, "title", "Winter");
    let at = place(&h, "details:save");
    one_frame(&mut h, vec![Event::PointerMoved(at)]);
    one_frame(&mut h, vec![button(at, true), button(at, false), button(at, true), button(at, false)]);
    one_frame(&mut h, vec![button(at, true), button(at, false)]);
    steps(&mut h, 3);
    assert_eq!((now(&h).title, h.state().app.session.undo_mark()), ("Winter".into(), marked + 2));
    // Letters and Escape: none on the page. What comes after Escape is for the page, once.
    let page = body_text(&mut h);
    open(&mut h);
    let before = mark(&h);
    one_frame(&mut h, vec![Event::Text("lost".into()), key(Key::Escape, false)]);
    steps(&mut h, 6);
    assert_eq!((is_open(&h), body_text(&mut h), mark(&h)), (false, page.clone(), before));
    open(&mut h);
    one_frame(&mut h, vec![key(Key::Escape, false), Event::Text("Q".into())]);
    steps(&mut h, 8);
    assert_eq!(body_text(&mut h).matches('Q').count(), page.matches('Q').count() + 1);
    let_go(&mut h, Key::Escape);
    // The first Enter saves; a letter and an Enter after it are both for the page.
    open(&mut h);
    write(&mut h, "title", "Summer");
    let up = Event::Key { key: Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE };
    one_frame(&mut h, vec![key(Key::Enter, false), up, Event::Text("Z".into()), key(Key::Enter, false)]);
    steps(&mut h, 8);
    assert_eq!((is_open(&h), now(&h).title, body_text(&mut h).matches('Z').count()), (false, "Summer".into(), 1));
}

/// A slow frame: another box is clicked, a letter typed and Save clicked, all at once.
#[test]
fn a_letter_between_two_clicks_goes_into_the_box_that_was_clicked() {
    let mut h = garden();
    open(&mut h);
    let page = body_text(&mut h);
    let (author, save) = (place(&h, "details:author"), place(&h, "details:save"));
    let click = |at| [Event::PointerMoved(at), button(at, true), button(at, false)];
    one_frame(&mut h, [&click(author)[..], &[Event::Text("Z".into())], &click(save)].concat());
    steps(&mut h, 8);
    assert!(!is_open(&h));
    assert_eq!((now(&h).creator.replace('Z', ""), now(&h).creator.matches('Z').count()), ("Ada Finch".into(), 1), "{:?}", now(&h));
    assert_eq!((now(&h).title, body_text(&mut h)), (core().title, page));
}

/// The Enter that chose the row in the menu is still down: it doesn't press Close.
#[test]
fn an_enter_held_from_the_menu_does_nothing() {
    let mut h = garden();
    h.state_mut().app.session.view.viewing = true;
    click(&mut h, "File");
    crate::shell_tests::entry(&h, "Document details").click();
    one_frame(&mut h, vec![key(Key::Enter, false)]);
    for _ in 0..8 {
        one_frame(&mut h, vec![key(Key::Enter, true)]);
    }
    assert!(is_open(&h));
    let_go(&mut h, Key::Enter);
    one_frame(&mut h, vec![key(Key::Enter, false)]);
    assert!(!is_open(&h), "a press of its own does");
}

#[test]
fn the_numbers_are_those_of_word_count_and_of_the_comments_panel() {
    let mut h = garden();
    run(&mut h, "references.footnote", json!({}));
    run(&mut h, "text.insert", json!({"text": "one two three"}));
    for (from, to) in [(0, 3), (4, 6), (7, 9)] {
        run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": from}, "focus": {"block": 0, "off": to}}));
        let id = h.state_mut().app.run("review.newComment", json!({"text": "Why?"})).unwrap()["id"].clone();
        run(&mut h, "review.reply", json!({"id": id, "text": "Because"}));
        if from == 0 {
            run(&mut h, "review.resolveComment", json!({"id": id}));
        }
    }
    run(&mut h, "view.commentsPane", json!({"value": true}));
    steps(&mut h, 4);
    let cards = h.state().app.canvas.pane_card_rects.len();
    let list = h.state_mut().app.run("review.comments", json!({})).unwrap();
    assert_eq!((cards, list.as_array().unwrap().len()), (3, 6));
    assert!(list.as_array().unwrap().iter().any(|c| c["resolved"] == true));
    let mut words = Vec::new();
    for notes in [false, true] {
        h.state_mut().app.session.prefs.count_notes = notes;
        let f = crate::wordcount::figures(&mut h.state_mut().app);
        open(&mut h);
        let w = shown(&mut h);
        assert_eq!((&w["pages"], &w["words"], &w["comments"]), (&json!(f.pages), &json!(f.all.words), &json!(cards)), "notes: {notes}");
        assert!(on_screen(&h, &thousands(f.all.words)));
        words.push(f.all.words);
        click_target(&mut h, "details:cancel");
    }
    assert_eq!(words[0] + 3, words[1], "the footnote's words with notes only");
    let info = h.state_mut().app.run("file.info", json!({})).unwrap();
    assert_ne!((&info["words"], &info["comments"]), (&json!(words[0]), &json!(cards)), "file.info counts otherwise");
}

#[test]
fn who_saved_it_last_and_when() {
    let mut h = garden();
    open(&mut h);
    assert!(on_screen(&h, "Ada") && on_screen(&h, "25 Dec 2026 (14:21)") && !on_screen(&h, NOT_KNOWN));
    for modified in ["", "yesterday", "2026-13-01T00:00:00Z"] {
        let mut h = with(CoreProps { last_modified_by: String::new(), modified: modified.into(), ..core() });
        open(&mut h);
        assert_eq!(h.query_all(By::new().label(NOT_KNOWN)).count(), 2, "{modified}");
    }
    assert_eq!(moment((2027, 1, 3, 9, 5)), "3 Jan 2027 (09:05)");
}

/// The one sentence, whatever is in the file: nothing is counted, so it can't be wrong.
#[test]
fn an_emptied_author_says_that_names_can_still_be_in_the_file() {
    const LINE: &str = "Names can still be in this file: each save adds yours as Last saved by, and comments and suggestions carry names. For a copy without names: File > Download > Word, without names.";
    let alone: Change = |_| ();
    let commented: Change = |h| {
        run(h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 3}}));
        run(h, "review.newComment", json!({"text": "Which tea?"}));
    };
    let restyled: Change = |h| {
        run(h, "review.trackChanges", json!({"value": true}));
        run(h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 3}}));
        run(h, "format.bold", json!({}));
    };
    let never_saved: Change = |h| h.state_mut().app.session.doc.core.last_modified_by.clear();
    for (what, change) in [("nothing else", alone), ("a comment", commented), ("tracked formatting", restyled), ("never saved", never_saved)] {
        let mut h = garden();
        change(&mut h);
        open(&mut h);
        assert!(!on_screen(&h, LINE), "{what}");
        write(&mut h, "author", "");
        assert!(on_screen(&h, LINE), "{what}");
        type_text(&mut h, "B");
        assert!(!on_screen(&h, LINE), "{what}: there is an author again");
        keys(&mut h, Modifiers::NONE, Key::Backspace);
        assert!(on_screen(&h, LINE), "{what}");
        save(&mut h);
        assert_eq!(now(&h).creator, "", "{what}");
        open(&mut h);
        assert!(!on_screen(&h, LINE), "{what}: it was empty already");
    }
}

#[test]
fn a_file_that_leaves_out_names_has_no_box_for_the_author() {
    let mut h = garden();
    h.state_mut().app.session.doc.settings.remove_personal_info = true;
    open(&mut h);
    assert!(on_screen(&h, "This file asks for names to be left out. Some can still be in it.") && on_screen(&h, "Ada Finch"));
    assert_eq!(shown(&mut h)["editable"], json!([true, false, true, true]));
    write(&mut h, "keywords", "tea");
    save(&mut h);
    assert_eq!(now(&h), CoreProps { keywords: "tea".into(), ..core() });
    assert!(h.state().app.session.doc.settings.remove_personal_info);
}

/// The boxes start afresh: Undo in one doesn't bring back what stood there the last time.
#[test]
fn undo_in_a_box_ends_at_this_opening() {
    let mut h = garden();
    open(&mut h);
    write(&mut h, "title", "Secret");
    steps(&mut h, 80);
    click_target(&mut h, "details:cancel");
    open(&mut h);
    write(&mut h, "title", "Autumn");
    for _ in 0..4 {
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        assert_ne!(typed(&mut h, "title"), "Secret");
    }
}

#[test]
fn everything_is_in_view_in_a_small_window() {
    let long = "A very long word or two ".repeat(20);
    for dark in [false, true] {
        for zoom in [1.0, 1.5] {
            let mut h = with(CoreProps { title: long.clone(), subject: long.clone(), last_modified_by: long.clone(), ..core() });
            crate::theme::set_browser_dark(&mut h.state_mut().app, dark);
            h.set_size(egui::vec2(1200.0, 700.0));
            h.ctx.set_zoom_factor(zoom);
            steps(&mut h, 6);
            for look in [false, true] {
                h.state_mut().app.session.view.viewing = look;
                let may = !look;
                let w = h.state_mut();
                w.shell.details.open(&w.app, may);
                steps(&mut h, 4);
                let room = h.ctx.content_rect();
                let buttons: &[&str] = if look { &["details:cross", "details:close"] } else { &["details:cross", "details:cancel", "details:save"] };
                for b in buttons {
                    assert!(room.contains(place(&h, b)), "{b} at {:?} in {room:?}", place(&h, b));
                }
                click_target(&mut h, "details:cross");
                assert!(!is_open(&h));
            }
        }
    }
}

mod on_disk {
    use super::*;
    use crate::local_tests::{Clock, files_in, fixture, steps, wait_for_save, window};
    use crate::localfile::temp_dir;

    type Disk = Harness<'static, crate::local_tests::Win>;

    fn title(path: &std::path::Path) -> CoreProps {
        io::open_bytes("a.docx", &std::fs::read(path).unwrap()).unwrap().core
    }

    /// Opens the window, puts `text` in the box that has the keyboard after `tabs`, and saves.
    fn give(h: &mut Disk, tabs: usize, text: &str) {
        let w = h.state_mut();
        w.shell.details.open(&w.app, true);
        steps(h, 4);
        for _ in 0..tabs {
            h.input_mut().events.push(super::key(Key::Tab, false));
            steps(h, 2);
        }
        let all = Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
        h.input_mut().events.push(all);
        steps(h, 1);
        h.input_mut().events.push(if text.is_empty() { super::key(Key::Delete, false) } else { Event::Paste(text.into()) });
        steps(h, 2);
        h.input_mut().events.push(super::key(Key::Enter, false));
        steps(h, 4);
        assert!(!h.state().shell.details.is_open());
    }

    #[test]
    fn details_saved_beside_somebody_elses_are_both_kept() {
        let dir = temp_dir("details-conflict");
        let path = dir.join("Plan.docx");
        fixture(&path, "Original");
        let clock = Clock::default();
        let mut h = window(&dir, Some(path.clone()), &clock);
        give(&mut h, 0, "Ours");
        let mut theirs = Document::from_text("Somebody else's much longer version of the plan");
        theirs.core.title = "Theirs".into();
        std::fs::write(&path, io::save_bytes("Plan.docx", &theirs).unwrap()).unwrap();
        wait_for_save(&mut h, &clock);
        assert_eq!(h.state().link.name(), "Plan (conflicted copy).docx", "{:?}", files_in(&dir));
        assert_eq!((title(&path).title, title(&dir.join("Plan (conflicted copy).docx")).title), ("Theirs".into(), "Ours".into()));
    }

    /// The line under Author is true for every kind of file that is saved: no author any more, however often it
    /// is opened and saved again, and whoever saved it last.
    #[test]
    fn after_emptying_the_author_the_file_still_names_who_saved_it() {
        for ending in ["docx", "docm", "dotx", "dotm", "odt"] {
            let dir = temp_dir(&format!("details-author-{ending}"));
            let path = dir.join(format!("Plan.{ending}"));
            let mut doc = Document::from_text("Original");
            doc.core.creator = "Ada Finch".into();
            std::fs::write(&path, io::save_bytes(&format!("Plan.{ending}"), &doc).unwrap()).unwrap();
            for who in ["Ada Finch (ada)", "Bo Reed (bo)"] {
                let clock = Clock::default();
                let mut h = window(&dir, Some(path.clone()), &clock);
                h.state_mut().app.session.author = who.into();
                let first = who.starts_with("Ada");
                assert_eq!(h.state().app.session.doc.core.creator, if first { "Ada Finch" } else { "" }, "{ending}");
                // The second one changes the subject only.
                give(&mut h, if first { 1 } else { 2 }, if first { "" } else { "Plants" });
                wait_for_save(&mut h, &clock);
                let core = io::open_bytes(&format!("a.{ending}"), &std::fs::read(&path).unwrap()).unwrap().core;
                assert_eq!((&*core.creator, &*core.last_modified_by), ("", who), "{ending}");
            }
        }
    }
}
