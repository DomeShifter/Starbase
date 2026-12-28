//! Card 634: the person's dictionary from DeckCraft's right-click menu on a word, and from the message after it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{Event, Key, Modifiers, PointerButton, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_spell::Language;

use crate::shell_tests::{FakeDrive, State, harness_on_server};
use crate::spelling;

type Deck = Harness<'static, (State, FakeDrive)>;

const REMOVE: &str = "Remove \u{201c}Qzslide\u{201d} from dictionary";
pub(crate) const REMOVE_ADDED: &str = "Remove \u{201c}qzwrld\u{201d} from dictionary";
pub(crate) const OPEN: &str = "My dictionary\u{2026}";

pub(crate) fn has(h: &Deck, label: &str) -> bool {
    h.query_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).is_some()
}

/// The message on the screen.
fn says(h: &Deck, text: &str) -> bool {
    starbase_design::ui::message_bar::current(&h.ctx).is_some_and(|m| m.text == text)
}

pub(crate) fn click(h: &mut Deck, label: &str) {
    // A row is named by its words and its (empty) shortcut, hence the space at the end.
    h.get_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).click();
    h.run_steps(4);
}

pub(crate) fn esc(h: &mut Deck) {
    for pressed in [true, false] {
        h.event(Event::Key { key: Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    }
    h.run_steps(4);
}

/// Right-clicks across the notes until the menu is about a word that has the row `label`.
pub(crate) fn menu_with(h: &mut Deck, label: &str) -> bool {
    let notes = h.query_all_by_role(egui::accesskit::Role::MultilineTextInput).next().expect("the notes").rect();
    for dx in (6..260).step_by(12) {
        let pos = pos2(notes.left() + dx as f32, notes.top() + 9.0);
        h.event(Event::PointerMoved(pos));
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        }
        h.run_steps(4);
        if has(h, label) {
            return true;
        }
        esc(h);
    }
    false
}

/// The English dictionary, and the own words held for this test.
pub(crate) fn english() -> spelling::WordsHeld {
    let words = spelling::hold_words();
    spelling::install_language(
        Language::EnGb,
        include_bytes!("../../../starsheets/crates/spell/data/en-gb/spelling.aff"),
        include_bytes!("../../../starsheets/crates/spell/data/en-gb/spelling.dic"),
    );
    words
}

#[test]
fn s634_the_dictionary_from_the_notes_of_a_slide() {
    let words = english();
    let mut h = harness_on_server(false);
    spelling::add_for_tests(&words, "Qzslide");
    let app = &mut h.state_mut().0.app;
    app.ui.notes = true;
    app.session.execute("slide.notes", &json!({"text": "house Qzslide qzwrld"})).expect("notes");
    h.run_steps(20);
    let text = |h: &Deck| h.state().0.app.session.active().unwrap().doc.slides[0].notes_text();
    assert_eq!(text(&h), "house Qzslide qzwrld");

    assert!(menu_with(&mut h, OPEN));
    assert!(!has(&h, REMOVE) && !has(&h, "Add to dictionary") && !has(&h, "Ignore all"), "a word of the language");
    esc(&mut h);
    assert!(menu_with(&mut h, REMOVE));
    click(&mut h, REMOVE);
    assert!(!has(&h, REMOVE) && spelling::own().is_empty());
    click(&mut h, "Undo");
    assert_eq!(spelling::own(), ["Qzslide"]);
    h.run_steps(20);
    assert!(menu_with(&mut h, "Add to dictionary"));
    assert!(has(&h, "Ignore all") && has(&h, OPEN) && !has(&h, "Add to Dictionary") && !has(&h, "Ignore All"));
    click(&mut h, "Add to dictionary");
    assert_eq!(spelling::own(), ["Qzslide", "qzwrld"]);
    assert!(says(&h, "\u{201c}qzwrld\u{201d} added"));
    click(&mut h, "My dictionary");
    assert!(spelling::dictionary_open());
    h.event(Event::Text("qzs".into()));
    h.run_steps(3);
    assert_eq!(spelling::state()["window"]["find"], "qzs");
    esc(&mut h);
    esc(&mut h);
    assert!(!spelling::dictionary_open());
    assert_eq!(text(&h), "house Qzslide qzwrld");

    // A word that isn't taken: the message says so, instead of "added".
    h.run_steps(4);
    spelling::add_for_tests(&words, &"q".repeat(500));
    h.run_steps(2);
    let said = starbase_design::ui::message_bar::current(&h.ctx).expect("a message");
    assert!(said.owner == "words" && said.action.is_none(), "{said:?}");
    assert!(spelling::own().is_empty() && spelling::take_news().is_none());

    // It comes while a show runs: nobody could see it there, so it is said afterwards.
    let said = |h: &Deck| starbase_design::ui::message_bar::current(&h.ctx).filter(|m| m.owner == "words");
    starbase_design::ui::message_bar::clear(&h.ctx, "words");
    h.state_mut().0.app.start_show(0, false);
    h.run_steps(3);
    spelling::add_for_tests(&words, &"q".repeat(500));
    h.run_steps(3);
    assert!(h.state().0.app.show.is_some() && said(&h).is_none(), "the show runs");
    let _ = h.state_mut().0.app.run("show.end", json!({}));
    h.run_steps(3);
    assert!(h.state().0.app.show.is_none() && said(&h).is_some(), "said after the show");
}
