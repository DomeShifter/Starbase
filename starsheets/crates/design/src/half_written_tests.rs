#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use super::half_written::{Agreed, Draft, SignOutQuestion, asked_again, asks_on_leaving, half_written, press_closed_a_message};
use crate::ui::{Look, text_area};
use egui::{Event, Key, Modifiers, TextBuffer as _};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

#[test]
fn half_written_is_not_blank_and_not_what_was_saved() {
    let mut d = Draft::from_saved("a note", "saved words");
    assert_eq!((half_written(), d.typed()), (None, false));
    d.replace_with("other words");
    assert_eq!((half_written(), d.typed()), (Some("a note"), true));
    d.replace_with("saved words");
    assert_eq!(half_written(), None, "back to what was saved");
    for blank in ["", " \n "] {
        d.replace_with(blank);
        assert_eq!(half_written(), None, "{blank:?}");
    }
    d.replace_with("again");
    drop(d);
    assert_eq!(half_written(), None, "it went with the draft");
}

#[test]
fn a_draft_that_moves_stays_half_written_and_the_last_one_changed_is_named() {
    let (mut note, mut comment) = (Draft::empty("a note"), Draft::empty("a comment"));
    note.replace_with("n");
    comment.replace_with("c");
    assert_eq!(half_written(), Some("a comment"));
    note.replace_with("nn");
    assert_eq!(half_written(), Some("a note"));
    let kept = vec![note];
    assert_eq!((half_written(), kept[0].text()), (Some("a note"), "nn"), "moved, not made anew");
    drop(kept);
    assert_eq!((half_written(), comment.text()), (Some("a comment"), "c"));
}

/// What the page gives the question, and the answers that came.
#[derive(Default)]
struct Asked {
    q: SignOutQuestion,
    engine: Option<&'static str>,
    unsaved: bool,
    yes: Vec<Agreed>,
}

fn page(asked: Asked) -> Harness<'static, Asked> {
    Harness::builder().with_size(egui::vec2(600.0, 400.0)).build_ui_state(
        |ui, a: &mut Asked| {
            let answer = a.q.ui(ui.ctx(), &Look::LIGHT, a.engine, a.unsaved, |_, _, _| {});
            a.yes.extend(answer);
        },
        asked,
    )
}

fn choose(h: &mut Harness<'_, Asked>) {
    let ctx = h.ctx.clone();
    h.state_mut().q.chosen(&ctx, "");
    h.run();
}

/// Sign out, and yes.
fn agree(engine: Option<&'static str>, unsaved: bool) -> Agreed {
    let mut h = page(Asked { engine, unsaved, ..Default::default() });
    choose(&mut h);
    if h.state().yes.is_empty() {
        h.get_by_label("Sign out").click();
        h.run();
    }
    h.state_mut().yes.pop().unwrap()
}

#[test]
fn the_page_lets_through_once_what_the_person_gave_up() {
    let mut d = Draft::empty("a comment");
    assert!(!asks_on_leaving(false) && asks_on_leaving(true));
    d.replace_with("words");
    assert!(asks_on_leaving(false) && asks_on_leaving(false), "asking changes nothing");
    agree(None, false).let_through_once();
    assert!(!asks_on_leaving(false));
    assert!(asks_on_leaving(false), "only once");
    agree(None, false).let_through_once();
    assert!(asks_on_leaving(true), "the document wasn't asked about");
    for (engine, unsaved) in [(None, true), (Some("a reply"), false)] {
        agree(engine, unsaved).let_through_once();
        assert!(!asks_on_leaving(true), "{engine:?} {unsaved}");
    }
}

#[test]
fn words_typed_after_the_answer_are_still_asked_about() {
    let (mut d, mut other) = (Draft::empty("a comment"), Draft::empty("a note"));
    d.replace_with("words");
    let agreed = agree(None, false);
    d.replace_with("words and more");
    agreed.let_through_once();
    assert!(asks_on_leaving(false), "the same box");
    let agreed = agree(None, false);
    other.replace_with("n");
    agreed.let_through_once();
    assert!(asks_on_leaving(false), "another box");
    drop((d, other));
    let agreed = agree(None, false);
    let mut late = Draft::empty("a comment");
    late.replace_with("late");
    agreed.let_through_once();
    assert!(asks_on_leaving(false), "nothing was asked at all");
}

/// The page's other changes (a cell, the document) aren't on the list: any key after the yes counts for them.
#[test]
fn a_letter_after_the_answer_brings_the_question_back() {
    for (event, asks) in [(None, false), (Some(Event::Text("x".into())), true), (Some(Event::PointerMoved(egui::pos2(5.0, 5.0))), false)] {
        let mut h = page(Asked { unsaved: true, ..Default::default() });
        choose(&mut h);
        h.get_by_label("Sign out").click();
        h.run();
        let agreed = h.state_mut().yes.pop().unwrap();
        h.input_mut().events.extend(event.clone());
        h.run();
        agreed.let_through_once();
        assert_eq!(asks_on_leaving(true), asks, "{event:?}");
    }
}

/// Card 583: closing a message ("Could not sign out") is a press, but nothing was typed by it. A letter before or
/// after it still counts.
#[test]
fn closing_a_message_after_the_answer_does_not_bring_the_question_back() {
    let press =
        |pressed| Event::PointerButton { pos: egui::pos2(5.0, 5.0), button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let letter = || Event::Text("x".into());
    for (events, asks) in [
        (vec![press(true), press(false)], false),
        (vec![letter(), press(true), press(false)], true),
        (vec![press(true), press(false), letter()], true),
        (vec![press(true), press(false), press(true), press(false)], true),
    ] {
        let mut h = page(Asked { unsaved: true, ..Default::default() });
        choose(&mut h);
        h.get_by_label("Sign out").click();
        h.run();
        let agreed = h.state_mut().yes.pop().unwrap();
        h.input_mut().events.extend(events.clone());
        h.run();
        press_closed_a_message();
        agreed.let_through_once();
        assert_eq!(asks_on_leaving(true), asks, "{events:?}");
    }
}

/// Card 583: "You are signed out. What you typed is only on this page." is for who chose to stay, not for who waits
/// for a slow page.
#[test]
fn asked_again_only_when_the_browser_asked_after_the_yes() {
    let mut d = Draft::empty("a comment");
    d.replace_with("words");
    assert!(asks_on_leaving(false), "a question without a sign-out");
    agree(None, false).let_through_once();
    assert!(!asked_again() && !asks_on_leaving(false) && !asked_again(), "let through");
    let agreed = agree(None, false);
    d.replace_with("words and more");
    agreed.let_through_once();
    assert!(asks_on_leaving(false) && asked_again());
}

/// The list follows a real box: typing, a paste, Undo, and all of it cut.
#[test]
fn the_list_follows_what_a_box_does() {
    let mut h = Harness::builder().with_size(egui::vec2(400.0, 200.0)).build_ui_state(
        |ui, d: &mut Draft| {
            text_area(ui, &Look::LIGHT, "x", d, "Words");
        },
        Draft::empty("a comment"),
    );
    h.get_by_label("Words").focus();
    h.run();
    let one = |h: &mut Harness<'_, Draft>, e: Event| {
        h.input_mut().time = Some(h.ctx.input(|i| i.time) + 5.0);
        h.input_mut().events.push(e);
        h.run();
    };
    one(&mut h, Event::Text("ab".into()));
    assert_eq!((h.state().text(), half_written()), ("ab", Some("a comment")));
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    one(&mut h, Event::Cut);
    assert_eq!((h.state().text(), half_written()), ("", None));
    one(&mut h, Event::Paste("pasted".into()));
    assert_eq!((h.state().text(), half_written()), ("pasted", Some("a comment")));
    for _ in 0..9 {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run();
    }
    assert_eq!((h.state().text(), half_written()), ("", None), "undone to the start");
}

#[test]
fn sign_out_asks_only_about_words_and_escape_is_no() {
    let mut h = page(Asked::default());
    let asks = |h: &Harness<'_, Asked>| h.query_by_label("You are still writing a comment. Sign out and lose it?").is_some();
    choose(&mut h);
    assert_eq!((h.query_by_label("Sign out?").is_none(), h.state().yes.len()), (true, 1), "nothing half written: at once");
    let mut d = Draft::empty("a comment");
    d.replace_with("words");
    h.run();
    assert!(!asks(&h));
    for no in ["Cancel", "Escape"] {
        choose(&mut h);
        assert!(asks(&h) && h.state().q.is_open(), "{no}");
        if no == "Escape" {
            h.key_press(Key::Escape)
        } else {
            h.get_by_label(no).click()
        }
        h.run();
        assert_eq!((asks(&h), h.state().yes.len()), (false, 1), "{no}");
    }
    choose(&mut h);
    h.get_by_label("Sign out").click();
    h.run();
    assert_eq!((asks(&h), h.state().yes.len()), (false, 2), "yes, once");
}

/// A comment that was sent and isn't saved yet: asked before the request, and the save that arrives is the answer.
#[test]
fn sign_out_asks_about_unsaved_changes_until_they_are_saved() {
    let mut h = page(Asked { unsaved: true, engine: Some("a reply to a comment"), ..Default::default() });
    let asks = |h: &Harness<'_, Asked>, line: &str| h.query_by_label(line).is_some() && h.state().yes.is_empty();
    choose(&mut h);
    assert!(asks(&h, "You are still writing a reply to a comment, and your last changes aren't saved yet. Sign out and lose both?"));
    h.state_mut().engine = None;
    h.run();
    assert!(asks(&h, "Your last changes aren't saved yet. Sign out and lose them?"));
    h.state_mut().unsaved = false;
    h.run();
    assert_eq!((h.query_by_label("Sign out?").is_none(), h.state().yes.len(), h.state().q.is_open()), (true, 1, false));
}

/// Card 583: a new field that takes bare text doesn't compile, its maker has to choose.
#[test]
fn plain_text_is_no_choice() {
    // Two answers for something that is `Kept`: then this doesn't compile.
    trait Choice<A> {
        const NONE: bool = true;
    }
    struct Kept;
    impl<T> Choice<()> for T {}
    impl<T: super::half_written::Kept> Choice<Kept> for T {}
    const { assert!(<String as Choice<_>>::NONE) };
}
