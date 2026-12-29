//! Typing goes on in the text after a click on the message bar or on the dictionary's rows (card 634).
use egui_kittest::{Harness, kittest::Queryable};
use starbase_spell::Language;
use starbase_spell::word_sync::Book;

use crate::ui::word_menu::{WordHere, WordParts, word_rows};
use crate::ui::{Look, message_bar};

#[derive(Default)]
struct T {
    text: String,
    menu: bool,
    chosen: bool,
}

type H = Harness<'static, T>;

fn window() -> H {
    let mut h = Harness::builder().with_size(egui::vec2(1000.0, 700.0)).with_accessibility_check(false).build_ui_state(
        |ui, t: &mut T| {
            ui.add(egui::TextEdit::singleline(&mut t.text).id(egui::Id::unique("text")));
            if t.menu {
                let parts = WordParts { look: &Look::LIGHT, icon: &|_| None, target: &|_, _, _| () };
                let here = WordHere { word: "nv".into(), marked: true };
                t.chosen |= word_rows(ui, &parts, &Book::default(), &here, Some(Language::default()), true).is_some();
                t.menu &= !t.chosen;
            }
            let _ = ui.button("Elsewhere");
            message_bar::show_editor(ui.ctx());
        },
        T::default(),
    );
    h.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("text")));
    types(&mut h, "a");
    h
}

fn types(h: &mut H, text: &str) {
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
}

/// A click as a browser sends it, press and release each in a frame of its own, and a letter straight after.
fn click_and_type(h: &mut H, label: &str, letter: &str) {
    let pos = h.get_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).rect().center();
    press_and_type(h, pos, letter);
}

fn press_and_type(h: &mut H, pos: egui::Pos2, letter: &str) {
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    types(h, letter);
}

#[test]
fn s634_typing_goes_on_after_a_click_on_the_message() {
    for (button, says) in [("Undo", true), ("My dictionary", true), ("\u{00D7}", false)] {
        let mut h = window();
        if says {
            message_bar::say_two(&h.ctx, "t", "Done", "Undo", "My dictionary");
        } else {
            message_bar::say(&h.ctx, "t", "Done", Some("Undo"));
        }
        h.run_steps(2);
        click_and_type(&mut h, button, "b");
        assert_eq!(h.state().text, "ab", "{button}");
        assert!(message_bar::current(&h.ctx).is_none(), "{button}: clicked");
        click_and_type(&mut h, "Elsewhere", "c");
        assert_eq!(h.state().text, "ab", "{button}: only for that click");
    }
}

#[test]
fn s634_typing_goes_on_after_a_row_about_the_word() {
    for row in ["Add to dictionary", "My dictionary\u{2026}"] {
        let mut h = window();
        h.state_mut().menu = true;
        h.run_steps(2);
        click_and_type(&mut h, row, "b");
        assert_eq!((h.state().chosen, h.state().text.as_str()), (true, "ab"), "{row}");
    }
}

/// Only there: any other press still takes the keyboard from the text, also when a message is on the screen.
#[test]
fn s634_a_press_elsewhere_still_ends_the_typing() {
    let mut h = window();
    message_bar::say(&h.ctx, "t", "Done", Some("Undo"));
    h.run_steps(2);
    click_and_type(&mut h, "Elsewhere", "b");
    assert_eq!(h.state().text, "a");
    assert_eq!(h.ctx.options(|o| o.input_options.surrender_focus_on), egui::InputOptions::default().surrender_focus_on);
}

/// Card 661: every bar with a × (or Close), so that the next one can't forget it.
#[test]
fn s661_typing_goes_on_after_the_x_of_every_bar() {
    type Show = fn(&egui::Context) -> message_bar::MessageBarOut;
    let bars: [(&str, Show); 4] = [
        ("\u{00D7}", |ctx| message_bar::editing_bar(ctx, &Look::LIGHT, "Ada is editing this too.", 96.0)),
        ("\u{00D7}", |ctx| message_bar::updated_bar(ctx, &Look::LIGHT, true)),
        ("\u{00D7}", |ctx| {
            message_bar::say_until_closed(ctx, "t", "Not saved");
            message_bar::show_editor(ctx)
        }),
        ("Close", |ctx| {
            let page = egui::Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(1000.0, 600.0));
            message_bar::notice_bar(ctx, &Look::LIGHT, ["Hello", "from the timer", "1 of 1"], None, page, false)
        }),
    ];
    for (n, (x, show)) in bars.into_iter().enumerate() {
        let mut h: H = Harness::builder().with_size(egui::vec2(1000.0, 700.0)).with_accessibility_check(false).build_ui_state(
            move |ui, t: &mut T| {
                ui.add(egui::TextEdit::singleline(&mut t.text).id(egui::Id::unique("text")));
                t.chosen |= show(ui.ctx()).closed;
            },
            T::default(),
        );
        h.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("text")));
        h.run_steps(3);
        types(&mut h, "a");
        click_and_type(&mut h, x, "b");
        assert!(h.state().chosen, "bar {n}: closed");
        assert_eq!(h.state().text, "ab", "bar {n}");
    }
}

/// Card 661: also a press on the words of the band under the toolbar, but not on a window that lies over a part of it.
#[test]
fn s661_typing_goes_on_after_a_press_on_the_words_of_the_band() {
    for moving in [false, true] {
        for (dx, over, text) in [(-100.0, false, "ab"), (60.0, false, "ab"), (-100.0, true, "ab"), (60.0, true, "a")] {
            let mut h: H = Harness::builder().with_size(egui::vec2(1000.0, 700.0)).with_accessibility_check(false).build_ui_state(
                move |ui, t: &mut T| {
                    ui.add(egui::TextEdit::singleline(&mut t.text).id(egui::Id::unique("text")));
                    let _ = if moving {
                        message_bar::moving_bar(ui.ctx(), &Look::LIGHT, true, 96.0)
                    } else {
                        message_bar::editing_bar(ui.ctx(), &Look::LIGHT, "Ada is editing this too. One of you may get a copy.", 96.0)
                    };
                    if over {
                        let window = egui::Area::new(egui::Id::unique("window")).order(egui::Order::Foreground).fixed_pos(egui::pos2(500.0, 90.0));
                        window.show(ui.ctx(), |ui| ui.allocate_response(egui::vec2(400.0, 200.0), egui::Sense::click()));
                    }
                },
                T::default(),
            );
            h.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("text")));
            h.run_steps(3);
            types(&mut h, "a");
            press_and_type(&mut h, egui::pos2(500.0 + dx, 120.0), "b");
            assert_eq!(h.state().text, text, "moving {moving}, window over it {over}, at {dx}");
        }
    }
}
