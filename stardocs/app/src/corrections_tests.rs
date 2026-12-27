//! Card 627: what is corrected while typing follows the choices in Settings, in what is typed from then on
//! and nowhere else.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;
use starbase_design::corrections::{FIRST, MORE, ON, choose};
use wordcraft_doc::StoryRef;
use wordcraft_doc::props::VertAlign;

use crate::shell_tests::{Win, body_text, click, click_target, keys, run, steps, type_text, window};

type H = egui_kittest::Harness<'static, Win>;

/// One key after the other, as a person types; `\n` is Enter.
fn typ(h: &mut H, text: &str) {
    for c in text.chars() {
        if c == '\n' {
            keys(h, Modifiers::NONE, Key::Enter);
        } else {
            h.input_mut().events.push(Event::Text(c.to_string()));
            steps(h, 1);
        }
    }
    steps(h, 1);
}

fn undo(h: &mut H) {
    keys(h, Modifiers::COMMAND, Key::Z);
}

/// The text, and what is there besides letters: a link, raised letters, bold, a list, a line.
fn seen(h: &mut H) -> String {
    let text = body_text(h);
    let mut also = Vec::new();
    for p in h.state().app.session.doc.story(StoryRef::Body).unwrap().iter().filter_map(|b| b.as_para()) {
        for (_, c) in p.run_ranges() {
            also.extend(c.link.is_some().then_some("link"));
            also.extend((c.vert_align == Some(VertAlign::Superscript)).then_some("raised"));
            also.extend((c.bold == Some(true)).then_some("bold"));
        }
        also.extend(p.props.numbering.is_some().then_some("list"));
        also.extend(p.props.borders.is_some().then_some("line"));
    }
    also.dedup();
    also.iter().fold(text, |all, x| format!("{all}[{x}]"))
}

/// Of each tick: what is typed, and the page with the tick and without.
const TICKS: &[(&str, &str, &str, &str)] = &[
    ("quotes", "Say \"hi\" to", "Say “hi” to", "Say \"hi\" to"),
    ("sentences", "One. two ", "One. Two ", "One. two "),
    ("words", "Take teh cat (c) ", "Take the cat © ", "Take teh cat (c) "),
    ("dashes", "Red - blue ", "Red – blue ", "Red - blue "),
    ("fractions", "Add 1/2 cup", "Add ½ cup", "Add 1/2 cup"),
    ("links", "See www.example.org ", "See www.example.org [link]", "See www.example.org "),
    ("lists", "* ", "[list]", "* "),
    ("two_capitals", "The GArden ", "The Garden ", "The GArden "),
    ("caps_lock", "The gARDEN ", "The Garden ", "The gARDEN "),
    ("days", "On monday ", "On Monday ", "On monday "),
    ("raised", "The 1st ", "The 1st [raised]", "The 1st "),
    ("lines", "---\n", "\n[line]", "---\n"),
    ("emphasis", "The *garden* ", "The garden [bold]", "The *garden* "),
    ("full_stop", "Word  ", "Word. ", "Word  "),
];

#[test]
fn every_tick_does_what_its_example_says() {
    let names: Vec<&str> = FIRST.iter().chain(&MORE).map(|c| c.name).collect();
    assert_eq!(TICKS.iter().map(|t| t.0).collect::<Vec<_>>(), names, "every tick is tried");
    for (name, typed, with, without) in TICKS {
        for (tick, all, want) in [(true, true, with), (false, true, without), (true, false, without)] {
            choose(name, tick);
            choose(ON, all);
            let mut h = window(1200.0);
            typ(&mut h, typed);
            assert_eq!(seen(&mut h), **want, "{name}: ticked {tick}, the switch over all {all}");
        }
        choose(ON, true);
        choose(name, FIRST.iter().chain(&MORE).find(|c| c.name == *name).unwrap().usual);
    }
}

/// Nothing chosen: what the examples in Settings promise is what a new person gets.
#[test]
fn without_a_choice_it_is_as_usual() {
    for (name, typed, with, without) in TICKS {
        let mut h = window(1200.0);
        typ(&mut h, typed);
        let usual = FIRST.iter().chain(&MORE).find(|c| c.name == *name).unwrap().usual;
        assert_eq!(seen(&mut h), if usual { *with } else { *without }, "{name}");
    }
}

/// Undo as the very next thing gives back what was typed; Redo makes the correction again.
#[test]
fn one_undo_gives_back_what_was_typed() {
    for name in ["emphasis", "full_stop"] {
        choose(name, true);
    }
    for (name, typed, with, without) in TICKS {
        // The quote before "to" is the one just typed.
        let typed = typed.strip_suffix(" to").unwrap_or(typed);
        let (with, plain) = match *name {
            "quotes" => ("Say “hi”", "Say “hi\""),
            "fractions" => ("Add ½ cup", "Add 1/2 cup"),
            _ => (*with, *without),
        };
        // "½" comes with the space; the letters after it are typing of their own.
        let (typed, with, plain) = if *name == "fractions" { ("Add 1/2 ", "Add ½ ", "Add 1/2 ") } else { (typed, with, plain) };
        let mut h = window(1200.0);
        typ(&mut h, typed);
        assert_eq!(seen(&mut h), with, "{name}: control");
        undo(&mut h);
        let want = if *name == "words" { "Take the cat (c) " } else { plain };
        assert_eq!(seen(&mut h), want, "{name}: Undo");
        keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        assert_eq!(seen(&mut h), with, "{name}: Redo");
    }
}

/// An apostrophe makes no step of its own: one Undo later on takes the sentence.
#[test]
fn quotes_make_no_steps() {
    let mut h = window(1200.0);
    typ(&mut h, "We don't mind");
    assert_eq!(body_text(&mut h), "We don’t mind");
    undo(&mut h);
    assert_eq!(body_text(&mut h), "");
}

/// "there." and a capital undone: the next sentence after "there." has its capital again.
#[test]
fn undo_teaches_nothing() {
    let mut h = window(1200.0);
    typ(&mut h, "We were there. he ");
    assert_eq!(body_text(&mut h), "We were there. He ");
    undo(&mut h);
    assert_eq!(body_text(&mut h), "We were there. he ");
    typ(&mut h, "sat there. she ");
    assert_eq!(body_text(&mut h), "We were there. he sat there. She ");
    typ(&mut h, "The GArden ");
    undo(&mut h);
    typ(&mut h, "or the GArden ");
    assert!(body_text(&mut h).ends_with("The GArden or the Garden "), "{}", body_text(&mut h));
}

/// What Undo taught in an earlier version is not used either.
#[test]
fn what_was_learned_earlier_is_not_used() {
    let mut h = window(1200.0);
    let kept = r#"{"editing": {"autocorrect": {"exceptions": ["there."], "initialCapsExceptions": ["GArden"], "smartQuotes": false}}}"#;
    crate::prefs::restore(&mut h.state_mut().app, Some(kept));
    typ(&mut h, "\"We were there. he saw a GArden ");
    assert_eq!(body_text(&mut h), "“We were there. He saw a Garden ");
}

#[test]
fn a_word_of_my_dictionary_keeps_its_two_capitals() {
    crate::words::start_again();
    let mut h = window(1200.0);
    typ(&mut h, "Two CTs ");
    assert_eq!(body_text(&mut h), "Two Cts ", "control");
    crate::words::change(|b| {
        b.add(&[starbase_spell::own_words::Entry::new("CTs")], &crate::words::Browser);
    });
    steps(&mut h, 2);
    typ(&mut h, "or CTs ");
    assert_eq!(body_text(&mut h), "Two Cts or CTs ");
    crate::words::change(|b| {
        b.remove("CTs", &crate::words::Browser);
    });
    steps(&mut h, 2);
    typ(&mut h, "or CTs ");
    assert_eq!(body_text(&mut h), "Two Cts or CTs or Cts ");
    crate::words::start_again();
}

/// The person's own abbreviations have no tick: they work with Words and signs off.
#[test]
fn own_abbreviations_work_with_words_and_signs_off() {
    let mut h = window(1200.0);
    run(&mut h, "tools.autocorrect", json!({"add": {"from": "brb", "to": "be right back"}}));
    choose("words", false);
    steps(&mut h, 1);
    typ(&mut h, "I'll brb with teh wait... ");
    assert_eq!(body_text(&mut h), "I’ll be right back with teh wait... ");
    choose(ON, false);
    steps(&mut h, 1);
    typ(&mut h, "brb ");
    assert!(body_text(&mut h).ends_with("wait... brb "));
}

/// A document full of what would be corrected: no choice, no abbreviation and no opening changes it.
#[test]
fn what_is_there_already_never_changes() {
    let mut h = window(1200.0);
    let old = "teh \"quotes\" and 1/2 - monday. he saw GArden\n---\n* one www.example.org 1st *garden* CTs brb  ";
    run(&mut h, "text.insert", json!({"text": old, "paragraphs": true}));
    let bytes = |h: &H| wordcraft_engine::io::save_bytes("a.docx", &h.state().app.session.doc).unwrap();
    let doc = wordcraft_engine::io::open_bytes("a.docx", &bytes(&h)).unwrap();
    h.state_mut().app.session.set_document(doc);
    steps(&mut h, 2);
    h.state_mut().app.session.dirty = false;
    let state = |h: &mut H| {
        let text = body_text(h);
        let s = &h.state().app.session;
        (text, s.rev(), s.dirty, s.undo_depth(), s.doc.clone())
    };
    let was = state(&mut h);
    for c in FIRST.iter().chain(&MORE).map(|c| c.name).chain([ON]) {
        for on in [false, true] {
            choose(c, on);
            steps(&mut h, 2);
        }
    }
    run(&mut h, "tools.autocorrect", json!({"add": {"from": "brb", "to": "be right back"}}));
    steps(&mut h, 2);
    assert!(state(&mut h) == was, "the page, its state or its steps changed");
    // Control: from now on it is corrected.
    run(&mut h, "caret.docEnd", json!({}));
    typ(&mut h, "brb ");
    assert!(body_text(&mut h).ends_with("CTs brb  be right back "), "{}", body_text(&mut h));
}

/// What is pasted stays as it is; the next key doesn't correct it afterwards either.
#[test]
fn pasted_text_is_not_corrected() {
    let mut h = window(1200.0);
    let paste = "We saw teh GArden on monday. he said \"hi\" 1/2";
    h.input_mut().events.push(Event::Paste(paste.into()));
    steps(&mut h, 2);
    assert_eq!(body_text(&mut h), paste);
}

fn in_settings(h: &H) -> bool {
    h.state().shell.settings.is_open()
}

/// Tools › AutoCorrect opens Settings where the corrections are, also for somebody who may only read.
#[test]
fn tools_autocorrect_opens_settings_at_the_corrections() {
    for role in ["", "view.viewing", "view.commenting"] {
        let mut h = window(1200.0);
        if !role.is_empty() {
            run(&mut h, role, json!({"value": true}));
        }
        click(&mut h, "Tools");
        click(&mut h, "AutoCorrect…");
        steps(&mut h, 30);
        assert!(in_settings(&h) && h.state().app.dialog.is_none(), "{role}");
        let label = h.get_by_label("Correct while I type").rect();
        let (top, bottom) = (150.0, 700.0);
        assert!(label.top() > top && label.bottom() < bottom, "{role}: {label:?}");
        click(&mut h, "Curly quotes");
        assert!(!h.state().app.session.prefs.autocorrect.smart_quotes, "it applies at once");
        choose("quotes", true);
        // What is typed now goes nowhere.
        typ(&mut h, "abc ");
        assert_eq!(body_text(&mut h), "");
    }
}

/// Until step B, Open shows WordCraft's list: only the list, and what is added works at once.
#[test]
fn open_shows_the_list_and_nothing_else() {
    let mut h = window(1200.0);
    click(&mut h, "Tools");
    click(&mut h, "AutoCorrect…");
    h.get_by_label("None of your own yet, only those from Docs. Yours are kept in this browser");
    click_target(&mut h, "settings:corrections-abbreviations");
    steps(&mut h, 2);
    assert!(!in_settings(&h) && h.state().app.dialog.is_some());
    for gone in ["Replace text as you type", "AutoFormat As You Type", "Exceptions…", "OK", "Cancel"] {
        assert_eq!(h.query_all(By::new().label(gone)).count(), 0, "{gone}");
    }
    // Beside their names, not the page's own text box.
    let boxes = ["Replace:", "With:"].map(|label| h.get(By::new().role(egui::accesskit::Role::TextInput).label(label)).rect());
    for (at, words) in boxes.iter().zip(["brb", "be right back"]) {
        h.hover_at(at.center());
        h.drag_at(at.center());
        h.drop_at(at.center());
        steps(&mut h, 2);
        type_text(&mut h, words);
    }
    click(&mut h, "Add");
    assert_eq!(h.state().app.session.prefs.autocorrect.entries, [("brb".to_string(), "be right back".to_string())]);
    // The button under the list; the cross in the title is named so too.
    let close: Vec<_> = h.query_all(By::new().label("Close")).map(|n| n.rect().center()).collect();
    let at = close.into_iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    h.hover_at(at);
    h.drag_at(at);
    h.drop_at(at);
    steps(&mut h, 3);
    assert!(h.state().app.dialog.is_none());
    steps(&mut h, 2);
    typ(&mut h, "I'll brb ");
    assert_eq!(body_text(&mut h), "I’ll be right back ");
    click(&mut h, "Tools");
    click(&mut h, "AutoCorrect…");
    h.get_by_label("1 of your own, kept in this browser, and those from Docs");
    // One line also with the switch off, so nothing below it moves.
    let below = h.get_by_label("More corrections").rect();
    choose(ON, false);
    steps(&mut h, 2);
    h.get_by_label("1 of your own, kept in this browser. Not used while the switch is off");
    assert_eq!(h.get_by_label("More corrections").rect(), below);
    h.state_mut().app.session.prefs.autocorrect.entries.clear();
    steps(&mut h, 2);
    h.get_by_label("None of your own yet. Yours are kept in this browser. Not used while the switch is off");
    assert_eq!(h.get_by_label("More corrections").rect(), below);
    choose(ON, true);
}

/// Backspace over an automatic capital and the word typed small: it stays small, and nothing is learned.
#[test]
fn a_word_made_small_again_stays_small() {
    let mut h = window(1200.0);
    typ(&mut h, "We were there. he ");
    assert_eq!(body_text(&mut h), "We were there. He ");
    for _ in 0..3 {
        keys(&mut h, Modifiers::NONE, Key::Backspace);
    }
    typ(&mut h, "he sat there. she ");
    assert_eq!(body_text(&mut h), "We were there. he sat there. She ");
    // Another word instead is a new sentence, with its capital.
    for _ in 0..4 {
        keys(&mut h, Modifiers::NONE, Key::Backspace);
    }
    typ(&mut h, "they ");
    assert_eq!(body_text(&mut h), "We were there. he sat there. They ");
}

#[test]
fn degrees_stay_as_typed() {
    let mut h = window(1200.0);
    typ(&mut h, "My MSc, a BSc and a PhD. MPhil too. THe end ");
    assert_eq!(body_text(&mut h), "My MSc, a BSc and a PhD. MPhil too. The end ");
}

/// Two hyphens in what was there already never change by typing further on.
#[test]
fn old_hyphens_never_change() {
    let mut h = window(1200.0);
    h.input_mut().events.push(Event::Paste("See foo--bar here".into()));
    steps(&mut h, 2);
    typ(&mut h, " and red--blue ");
    assert_eq!(body_text(&mut h), "See foo--bar here and red—blue ");
    undo(&mut h);
    typ(&mut h, "too ");
    assert_eq!(body_text(&mut h), "See foo--bar here and red--blue too ");
}
