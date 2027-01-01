//! A new card takes what is typed right after its "+"; a card that was there already waits for a click.
//! The page itself (`kanban.rs`) is browser-only: `testing/kanban-new-card-typing-input.py` types there.

use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::{Harness, kittest::Queryable};

use super::kanban_model::{Board, Card};
use super::kanban_open::card_title;
use super::kanban_save::{Editor, commit_card};
use super::kanban_tags_tests::{click, keys, mouse, spot};
use crate::{house, theme};

/// The buttons that open a card and the card window, opened and closed as the page does it.
struct Page {
    board: Board,
    editor: Option<Editor>,
    /// The window was drawn since it opened (the page's `last_draft`).
    drawn: bool,
}

fn page() -> Harness<'static, Page> {
    let mut board = Board::default();
    board.columns[0].cards.push(Card { uid: 1, title: "Paint the fence".into(), ..Card::default() });
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, p: &mut Page| {
            let add = ui.button("Add card");
            house::target(ui.ctx(), "add", add.rect);
            let expand = ui.button("Expand card");
            house::target(ui.ctx(), "expand", expand.rect);
            if add.clicked() {
                p.editor = Some((0, None, 0, Card::default()));
            }
            if expand.clicked() {
                p.editor = Some((0, Some(0), 0, p.board.columns[0].cards[0].clone()));
            }
            let Some((_, at, _, card)) = &mut p.editor else {
                p.drawn = false;
                return;
            };
            let first_frame = !std::mem::replace(&mut p.drawn, true);
            let at = *at;
            let mut done = false;
            let out = starbase_design::ui::big_dialog(
                ui.ctx(),
                theme::look(),
                "card",
                "card",
                card,
                |ui, c| {
                    card_title(ui, &mut c.title, at, first_frame);
                },
                |_, _| {},
                |_, _| {},
                |ui, c| {
                    house::text_box(ui, "label", &mut starbase_design::half_written::SavedAsTyped(&mut c.label), "");
                },
                |ui, _| {
                    let r = ui.button("Done");
                    house::target(ui.ctx(), "done", r.rect);
                    done = r.clicked();
                },
            );
            if done || out.dismiss {
                commit_card(&mut p.board, p.editor.as_mut().unwrap());
                p.editor = None;
            }
        },
        Page { board, editor: None, drawn: false },
    );
    h.run_steps(4);
    h
}

/// Presses a button and lets go; the frame of the release is the last one drawn.
fn press(h: &mut Harness<'_, Page>, name: &str) {
    let pos = spot(h, name).center();
    mouse(h, pos, None);
    mouse(h, pos, Some(true));
    h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(1);
}

/// One frame for each letter, the first one straight after the last frame drawn.
fn letters(h: &mut Harness<'_, Page>, text: &str) {
    for c in text.chars() {
        h.input_mut().events.push(Event::Text(c.into()));
        h.run_steps(1);
    }
}

fn open(h: &Harness<'_, Page>) -> Card {
    h.state().editor.as_ref().expect("the card window is open").3.clone()
}

fn titles(h: &Harness<'_, Page>) -> Vec<String> {
    h.state().board.columns[0].cards.iter().map(|c| c.title.clone()).collect()
}

#[test]
fn letters_typed_right_after_plus_are_the_title() {
    let mut h = page();
    // The second new card starts afresh too.
    for title in ["Buy milk", "Go"] {
        press(&mut h, "add");
        letters(&mut h, title);
        assert_eq!(open(&h).title, title);
        click(&mut h, "done");
    }
    assert_eq!(titles(&h), ["Paint the fence", "Buy milk", "Go"]);
}

/// Several letters can reach the page together, before it drew the window a second time.
#[test]
fn letters_in_one_frame_after_plus_are_all_kept() {
    let mut h = page();
    press(&mut h, "add");
    for c in ["B", "u", "y"] {
        h.input_mut().events.push(Event::Text(c.into()));
    }
    h.run_steps(1);
    assert_eq!(open(&h).title, "Buy");
}

/// The key that pressed "+" is not the first thing in the title, and doesn't leave it either.
#[test]
fn plus_pressed_with_a_key_starts_an_empty_title() {
    for (key, text) in [(Key::Enter, ""), (Key::Space, " ")] {
        let mut h = page();
        h.get_by_label("Add card").focus();
        h.run_steps(2);
        keys(&mut h, text, Some(key));
        letters(&mut h, "Buy");
        assert_eq!(open(&h).title, "Buy", "{key:?}");
    }
}

#[test]
fn letters_typed_over_a_card_that_was_there_change_nothing() {
    let mut h = page();
    press(&mut h, "expand");
    letters(&mut h, "x");
    assert_eq!(open(&h).title, "Paint the fence");
    click(&mut h, "done");
    // The same right after a new one was made, its cursor still in the title.
    press(&mut h, "add");
    letters(&mut h, "Buy milk");
    click(&mut h, "done");
    press(&mut h, "expand");
    letters(&mut h, "x");
    assert_eq!(open(&h).title, "Paint the fence", "after a new card");
    click(&mut h, "done");
    assert_eq!(titles(&h), ["Paint the fence", "Buy milk"]);
}

/// Only the opening puts the cursor in the title: it can be left for another box.
#[test]
fn the_title_of_a_new_card_can_be_left() {
    let mut h = page();
    press(&mut h, "add");
    letters(&mut h, "Buy");
    click(&mut h, "label");
    letters(&mut h, "Home");
    let card = open(&h);
    assert_eq!((card.title.as_str(), card.label.as_str()), ("Buy", "Home"));
}

/// All cards share the title box: what Undo knows of the last card is not for this one.
#[test]
fn undo_in_a_new_card_does_not_bring_another_title() {
    let mut h = page();
    press(&mut h, "add");
    letters(&mut h, "Buy milk");
    h.run_steps(90);
    click(&mut h, "done");
    press(&mut h, "add");
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(open(&h).title, "");
}
