#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use super::half_written::{Draft, SignOutQuestion, asks_on_leaving, half_written, let_through_once};
use crate::ui::{Look, text_area};
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

#[test]
fn half_written_is_not_blank_and_not_what_was_saved() {
    let mut d = Draft::new("a note", "saved words");
    assert_eq!((half_written(), d.typed(), d.was()), (None, false, "saved words"));
    d.set_text("other words");
    assert_eq!((half_written(), d.typed(), d.was()), (Some("a note"), true, "saved words"));
    d.set_text("saved words");
    assert_eq!(half_written(), None, "back to what was saved");
    for blank in ["", " \n "] {
        d.set_text(blank);
        assert_eq!(half_written(), None, "{blank:?}");
    }
    d.set_text("again");
    drop(d);
    assert_eq!(half_written(), None, "it went with the draft");
}

#[test]
fn a_draft_that_moves_stays_half_written_and_the_last_one_changed_is_named() {
    struct Kept(Draft);
    let (mut note, mut comment) = (Draft::new("a note", ""), Draft::new("a comment", ""));
    note.set_text("n");
    comment.set_text("c");
    assert_eq!(half_written(), Some("a comment"));
    note.set_text("nn");
    assert_eq!(half_written(), Some("a note"));
    let kept = vec![Kept(note)];
    assert_eq!(half_written(), Some("a note"), "moved, not made anew");
    drop(kept);
    assert_eq!((half_written(), comment.text()), (Some("a comment"), "c"));
}

#[test]
fn the_page_lets_through_once_what_the_person_gave_up() {
    let mut d = Draft::new("a comment", "");
    assert!(!asks_on_leaving());
    d.set_text("words");
    assert!(asks_on_leaving() && asks_on_leaving(), "asking changes nothing");
    let_through_once();
    assert!(!asks_on_leaving());
    assert!(asks_on_leaving(), "only once");
}

/// The list follows a real box: typing, a paste, Undo, and all of it cut.
#[test]
fn the_list_follows_what_a_box_does() {
    let mut h = Harness::builder().with_size(egui::vec2(400.0, 200.0)).build_ui_state(
        |ui, d: &mut Draft| {
            text_area(ui, &Look::LIGHT, "x", d, "Words");
        },
        Draft::new("a comment", ""),
    );
    h.get_by_label("Words").focus();
    h.run();
    let mut one = |h: &mut Harness<'_, Draft>, e: Event| {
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
    let mut q = SignOutQuestion::default();
    assert!(q.chosen(), "nothing half written: at once");
    let mut d = Draft::new("a comment", "");
    d.set_text("words");
    let mut h = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui_state(|ui, (q, yes): &mut (SignOutQuestion, u32)| *yes += u32::from(q.ui(ui.ctx(), &Look::LIGHT, |_, _, _| {})), (q, 0));
    let asks = |h: &Harness<'_, (SignOutQuestion, u32)>| h.query_by_label("You are still writing a comment. Sign out and lose it?").is_some();
    h.run();
    assert!(!asks(&h));
    for no in ["Cancel", "Escape"] {
        assert!(!h.state_mut().0.chosen(), "it asks first");
        h.run();
        assert!(asks(&h), "{no}");
        if no == "Escape" {
            h.key_press(Key::Escape)
        } else {
            h.get_by_label(no).click()
        }
        h.run();
        assert_eq!((asks(&h), h.state().1), (false, 0), "{no}");
    }
    assert!(!h.state_mut().0.chosen());
    h.run();
    h.get_by_label("Sign out").click();
    h.run();
    assert_eq!((asks(&h), h.state().1), (false, 1), "yes, once");
}
