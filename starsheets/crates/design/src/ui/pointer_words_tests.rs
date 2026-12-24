//! Card 578: plain words show the arrow, words meant to be copied the text cursor, buttons never a hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{CursorIcon, Rect, Ui, vec2};
use egui_kittest::Harness;

use super::message_bar::{Message, message_bar};
use super::pointer_check::{over, pointer_check};
use super::{Look, arrow_over_words, copyable};

fn show(mut ui: impl FnMut(&mut Ui) + 'static) -> Harness<'static> {
    let mut h = Harness::builder().with_size(vec2(700.0, 500.0)).build_ui(move |u| {
        arrow_over_words(u.ctx());
        ui(u);
    });
    h.run_steps(3);
    h
}

#[test]
fn s578_plain_words_show_the_arrow_and_marked_words_can_be_copied() {
    let mut h = show(|ui| {
        ui.label("A title");
        ui.add(copyable("ABC-123"));
    });
    assert_eq!(over(&mut h, "A title"), CursorIcon::Default);
    assert_eq!(over(&mut h, "ABC-123"), CursorIcon::Text);
}

/// Dark and light: the rule holds in both looks, also after the look changes.
#[test]
fn s578_the_rule_holds_in_the_dark_look_too() {
    let mut h = show(|ui| drop(ui.label("A title")));
    h.ctx.set_theme(egui::Theme::Dark);
    h.run_steps(3);
    assert_eq!(over(&mut h, "A title"), CursorIcon::Default);
}

#[test]
fn s578_what_went_wrong_can_be_copied_and_a_warning_shows_the_arrow() {
    use super::inline_message::{MessageTone, inline_message};
    let mut h = show(|ui| {
        inline_message(ui, &Look::LIGHT, MessageTone::Problem, "The disk is full");
        inline_message(ui, &Look::LIGHT, MessageTone::Warning, "Twelve pictures come off");
        super::pages::error_page(ui, &Look::LIGHT, None, "Couldn't open this", "The server said 500", None);
    });
    assert_eq!(over(&mut h, "The disk is full"), CursorIcon::Text);
    assert_eq!(over(&mut h, "Twelve pictures come off"), CursorIcon::Default);
    assert_eq!(over(&mut h, "The server said 500"), CursorIcon::Text);
    assert!(
        pointer_check(&mut h, Rect::EVERYTHING, &["The disk is full", "The server said 500", "Couldn't open this"])
            .contains(&"Try again".to_string())
    );
}

/// A message that stays until it is closed says what went wrong; one that goes by itself doesn't.
#[test]
fn s578_a_message_that_stays_can_be_copied() {
    for (until, icon) in [(f64::INFINITY, CursorIcon::Text), (1e9, CursorIcon::Default)] {
        let mut msg = Some(Message { until, ..Message::new(0.0, "t", "Couldn't save the file", Some("Undo")) });
        let mut h = show(move |ui| drop(message_bar(ui.ctx(), &Look::LIGHT, &mut msg)));
        assert_eq!(over(&mut h, "Couldn't save the file"), icon, "until {until}");
        assert!(pointer_check(&mut h, Rect::EVERYTHING, &["Couldn't save the file"]).contains(&"Undo".to_string()));
    }
}
