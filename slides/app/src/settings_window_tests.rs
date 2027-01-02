//! Card 639: File › Settings in Slides: true words, and the person's choices for the other apps stay as they were.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::Event;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use starbase_spell::Language;

use crate::help_menu_tests::{Deck, press, ready, slides, steps};
use crate::shell_tests::{State, harness_on_server};
use crate::spelling::{self, ACCOUNT, choose, start_for_tests, still_wanted, to_start};

const TICK: &str = "Check spelling while typing";
const KEEPS: &str = "until you open it again";
const ON_UK: Option<(bool, Language)> = Some((true, Language::EnGb));

fn account(text: Option<&str>) {
    ACCOUNT.set(Some(text.map(String::from)));
}

fn saved() -> Value {
    let text = ACCOUNT.with_borrow(Clone::clone).expect("read").expect("chosen");
    serde_json::from_str(&text).unwrap()
}

fn is_open(h: &Deck) -> bool {
    h.state().0.shell.settings.is_open() && h.query_by_label("Close settings").is_some()
}

fn click(h: &mut Deck, label: &str) {
    h.get_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).click();
    steps(h, 4);
}

fn open(h: &mut Deck) {
    let (State { app, shell }, drive) = h.state_mut();
    shell.run(app, Some(&*drive), "slides.settings", json!({}));
    steps(h, 4);
    assert!(is_open(h));
}

/// What is on the screen now.
fn said(h: &Deck) -> String {
    h.query_all_by(|n| n.label().is_some() || n.value().is_some())
        .map(|n| n.accesskit_node().label().or_else(|| n.value()).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_row_opens_it_on_spelling_and_the_slide_gets_no_keys() {
    account(None);
    let mut h = ready();
    let before = slides(&h);
    click(&mut h, "File");
    click(&mut h, "Settings");
    assert!(is_open(&h) && h.query_by_label(TICK).is_some());
    h.input_mut().events.push(Event::Text("zz".into()));
    steps(&mut h, 2);
    for keys in ["Delete", "Ctrl+M", "Ctrl+D", "Page Up", "Ctrl+X"] {
        press(&mut h, keys);
    }
    assert_eq!(slides(&h), before, "the slide is as it was, the shape still picked");
    press(&mut h, "Escape");
    assert!(!is_open(&h));
    assert_eq!(slides(&h), before, "Escape closed the window and did nothing else");
    press(&mut h, "Delete");
    assert_ne!(slides(&h), before, "the slide has the keys again");
}

#[test]
fn escape_in_my_dictionary_leaves_settings_open() {
    account(None);
    let _words = spelling::hold_words();
    let mut h = ready();
    open(&mut h);
    click(&mut h, "Open My dictionary");
    assert!(spelling::dictionary_open() && is_open(&h));
    press(&mut h, "Escape");
    assert!(!spelling::dictionary_open() && is_open(&h));
    press(&mut h, "Escape");
    assert!(!is_open(&h));
}

/// Docs' grammar check is in the same record, and Slides doesn't show it.
#[test]
fn a_choice_made_in_slides_leaves_the_grammar_check_as_it_was() {
    for (was, grammar) in [
        (Some(r#"{"on":true,"lang":"en-GB","grammar":true}"#), true),
        (Some(r#"{"on":true,"lang":"en-GB","grammar":false}"#), false),
        (Some(r#"{"on":true,"lang":"en-GB"}"#), true),
        (None, true),
    ] {
        account(was);
        let mut h = ready();
        open(&mut h);
        click(&mut h, TICK);
        assert_eq!(saved(), json!({"on": false, "lang": "en-GB", "grammar": grammar}), "turned off from {was:?}");
        account(was);
        assert!(choose(true, Language::EnUs));
        assert_eq!(saved(), json!({"on": true, "lang": "en-US", "grammar": grammar}), "another language from {was:?}");
    }
}

#[test]
fn nothing_is_kept_while_the_account_has_not_been_read() {
    ACCOUNT.set(None);
    let mut h = ready();
    open(&mut h);
    assert!(said(&h).contains("haven't been read from your account yet"));
    click(&mut h, TICK);
    assert!(!choose(false, Language::EnUs));
    assert_eq!(ACCOUNT.with_borrow(Clone::clone), None, "nothing was kept");
    // The answer comes while the window is open.
    account(Some(r#"{"on":true,"lang":"en-US","grammar":false}"#));
    steps(&mut h, 3);
    assert!(!said(&h).contains("haven't been read"));
    click(&mut h, TICK);
    assert_eq!(saved(), json!({"on": false, "lang": "en-US", "grammar": false}));
}

#[test]
fn turning_it_off_says_that_this_presentation_keeps_its_underlines() {
    account(None);
    start_for_tests(ON_UK);
    let mut h = ready();
    open(&mut h);
    assert!(!said(&h).contains(KEEPS));
    click(&mut h, TICK);
    assert!(said(&h).contains(KEEPS), "said at once");
    click(&mut h, TICK);
    assert!(!said(&h).contains(KEEPS) && saved()["on"] == true);
    // Turned off in another tab.
    account(Some(r#"{"on":false}"#));
    steps(&mut h, 3);
    assert!(said(&h).contains(KEEPS));
    // Off since before this presentation was opened: there are no underlines.
    start_for_tests(Some((false, Language::EnGb)));
    steps(&mut h, 3);
    assert!(!said(&h).contains(KEEPS));
}

#[test]
fn no_words_about_docs_and_the_other_sections_open_in_drive() {
    account(None);
    let mut h = ready();
    open(&mut h);
    let words = said(&h);
    for untrue in ["Docs", "Grammar", "new documents", "apply straight away"] {
        assert!(!words.contains(untrue), "{untrue} is in: {words}");
    }
    click(&mut h, "Appearance");
    let words = said(&h);
    assert!(words.contains("Your presentation stays open here.") && !words.contains("document"), "{words}");
}

/// What the page does with each choice, as `follow` does it once a frame.
#[test]
fn choices_one_after_another_end_in_what_was_chosen_last() {
    let mut started = None;
    let mut page = |on: bool, lang: Language| {
        account(None);
        assert!(choose(on, lang));
        let read = ACCOUNT.with_borrow(Clone::clone);
        let again = to_start(started, read, true, || None);
        started = again.or(started);
        (again.is_some(), started)
    };
    let (uk, us) = (Language::EnGb, Language::EnUs);
    assert_eq!(page(true, uk), (true, Some((true, uk))));
    assert_eq!(page(false, uk), (false, Some((true, uk))), "off: from the next opening");
    assert_eq!(page(true, uk), (false, Some((true, uk))), "on again: it never stopped");
    assert_eq!(page(false, us), (false, Some((true, uk))));
    assert_eq!(page(true, us), (true, Some((true, us))), "on again in another language");
    assert_eq!(page(true, uk), (true, Some((true, uk))), "and back at once");
    // Opened while it was off.
    started = Some((false, uk));
    let read = Some(Some(r#"{"on":true}"#.to_string()));
    assert_eq!(to_start(started, read, true, || None), Some((true, uk)));
}

/// The first language's dictionary may land after the second's.
#[test]
fn a_dictionary_that_comes_late_does_not_replace_the_chosen_one() {
    let (uk, us) = (Language::EnGb, Language::EnUs);
    assert!(still_wanted(Some((true, us)), us) && !still_wanted(Some((true, us)), uk));
    assert!(!still_wanted(None, uk));
}

#[test]
fn a_viewer_may_open_it_too() {
    account(None);
    let mut h = harness_on_server(true);
    steps(&mut h, 3);
    open(&mut h);
    click(&mut h, TICK);
    assert_eq!(saved()["on"], false);
}
