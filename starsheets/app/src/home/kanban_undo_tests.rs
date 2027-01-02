//! Undo belongs to one box of one card, from when it was opened: all cards share the same boxes.
//! The page itself (`kanban.rs`) is browser-only: `testing/kanban-undo-stays-in-card-input.py` tries it there.

use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;

use super::kanban_model::{Board, Card};
use super::kanban_open::{Renaming, card_title};
use super::kanban_spell::{self, COLUMN, RENAME};
use super::kanban_tags_tests::click;
use crate::house;

#[derive(Default)]
struct Page {
    card: Option<Card>,
    column: Option<String>,
    rename: Option<Renaming>,
}

fn page(card: Card) -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(vec2(800.0, 600.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut Page| {
            match &mut p.card {
                Some(card) => {
                    let title = card_title(ui, &mut card.title, Some(0), false);
                    house::target(ui.ctx(), "title", title.rect);
                    kanban_spell::text_box(ui, "label", "label", &mut card.label, "");
                    for (i, (_, text)) in card.checklist.iter_mut().enumerate() {
                        let line = kanban_spell::edit_in_row(ui, &format!("checklist:{i}"), text, 80.0);
                        house::target(ui.ctx(), &format!("line{i}"), line.rect);
                    }
                }
                None => kanban_spell::clear(),
            }
            match &mut p.column {
                Some(name) => drop(kanban_spell::text_box(ui, COLUMN, "column", name, "")),
                None => kanban_spell::forget_undo(COLUMN),
            }
            if let Some(r) = &mut p.rename {
                let ctx = ui.ctx().clone();
                let edit = kanban_spell::own_undo(&ctx, r.id, RENAME, &mut r.text, |text| ui.add(egui::TextEdit::singleline(text).id(r.id)));
                house::target(&ctx, "rename", edit.rect);
            }
        },
        Page { card: Some(card), ..Page::default() },
    );
    h.run_steps(3);
    h
}

fn card(word: &str) -> Card {
    let line = |n: &str| (false, format!("{word} {n}"));
    Card { title: format!("{word} title"), label: format!("{word} label"), checklist: vec![line("first"), line("second")], ..Card::default() }
}

/// Types at the end of a box and leaves it alone long enough to be a step of its own.
fn typed(h: &mut Harness<'_, Page>, name: &str, text: &str) {
    click(h, name);
    h.key_press(Key::End);
    h.run_steps(2);
    h.input_mut().events.push(Event::Text(text.into()));
    h.run_steps(90);
}

fn undo(h: &mut Harness<'_, Page>) {
    for _ in 0..3 {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
    }
}

fn swap(h: &mut Harness<'_, Page>, next: Card) {
    h.state_mut().card = None;
    h.run_steps(2);
    h.state_mut().card = Some(next);
    h.run_steps(3);
}

fn read(h: &Harness<'_, Page>, name: &str) -> String {
    let card = h.state().card.as_ref().unwrap();
    match name {
        "title" => card.title.clone(),
        "label" => card.label.clone(),
        _ => card.checklist[0].1.clone(),
    }
}

const BOXES: [&str; 3] = ["title", "label", "line0"];

#[test]
fn undo_in_the_next_card_keeps_its_own_text() {
    for name in BOXES {
        for letter in ["", "x"] {
            let mut h = page(card("Alpha"));
            typed(&mut h, name, " one");
            swap(&mut h, card("Beta"));
            let own = read(&h, name);
            click(&mut h, name);
            if !letter.is_empty() {
                h.input_mut().events.push(Event::Text(letter.into()));
                h.run_steps(2);
            }
            undo(&mut h);
            assert_eq!(read(&h, name), own, "{name} after {letter:?}");
        }
    }
}

/// Nothing about the text tells these two cards apart.
#[test]
fn undo_in_a_card_with_the_same_title() {
    let mut h = page(card("Alpha"));
    typed(&mut h, "title", " one");
    let same = h.state().card.clone().unwrap();
    swap(&mut h, same);
    click(&mut h, "title");
    undo(&mut h);
    assert_eq!(read(&h, "title"), "Alpha title one");
}

#[test]
fn undo_within_one_card_still_works() {
    for name in BOXES {
        let mut h = page(card("Alpha"));
        let was = read(&h, name);
        typed(&mut h, name, " one");
        typed(&mut h, name, " two");
        assert_eq!(read(&h, name), format!("{was} one two"));
        // Away to another box and back: still the same card.
        click(&mut h, if name == "title" { "label" } else { "title" });
        click(&mut h, name);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
        assert_eq!(read(&h, name), format!("{was} one"), "{name}");
        undo(&mut h);
        assert_eq!(read(&h, name), was, "{name}");
    }
}

/// Somebody else's newer text arrives while the cursor is in the box.
#[test]
fn undo_keeps_what_somebody_else_wrote() {
    for name in BOXES {
        let mut h = page(card("Alpha"));
        typed(&mut h, name, " one");
        *h.state_mut().card.as_mut().unwrap() = card("Somebody");
        h.run_steps(2);
        let theirs = read(&h, name);
        undo(&mut h);
        assert_eq!(read(&h, name), theirs, "{name}");
        // What is typed after it can be undone, back to their text.
        typed(&mut h, name, " more");
        undo(&mut h);
        assert_eq!(read(&h, name), theirs, "{name}");
    }
}

/// The line above is removed: this one takes its box, also when both say the same.
#[test]
fn undo_in_a_checklist_line_that_moved_up() {
    for second in ["Alpha second", "Alpha first one"] {
        let mut h = page(card("Alpha"));
        h.state_mut().card.as_mut().unwrap().checklist[1].1 = second.into();
        typed(&mut h, "title", " one");
        typed(&mut h, "line0", " one");
        h.state_mut().card.as_mut().unwrap().checklist.remove(0);
        kanban_spell::forget_undo("checklist:");
        h.run_steps(2);
        click(&mut h, "line0");
        undo(&mut h);
        assert_eq!(read(&h, "line0"), second);
        // The other boxes keep their steps.
        click(&mut h, "title");
        undo(&mut h);
        assert_eq!(read(&h, "title"), "Alpha title");
    }
}

/// No card is open then, and forgetting those must not touch the column's box.
#[test]
fn undo_in_the_column_window() {
    let mut h = page(card("Alpha"));
    h.state_mut().card = None;
    h.state_mut().column = Some("To do".into());
    h.run_steps(2);
    typed(&mut h, "column", " one");
    undo(&mut h);
    assert_eq!(h.state().column.as_deref(), Some("To do"), "within one column");
    typed(&mut h, "column", " one");
    h.state_mut().column = None;
    h.run_steps(2);
    h.state_mut().column = Some("To do one".into());
    h.run_steps(2);
    click(&mut h, "column");
    undo(&mut h);
    assert_eq!(h.state().column.as_deref(), Some("To do one"), "the next column");
}

/// A card renamed on the board twice: the second time starts afresh.
#[test]
fn undo_in_a_rename_on_the_board() {
    let mut board = Board::default();
    board.columns[0].cards.push(Card { uid: 7, ..card("Alpha") });
    let mut h = page(card("Alpha"));
    h.state_mut().card = None;
    h.state_mut().rename = Some(Renaming::new(&board, (0, 0)));
    h.run_steps(2);
    typed(&mut h, "rename", " one");
    undo(&mut h);
    assert_eq!(h.state().rename.as_ref().unwrap().text, "Alpha title", "within one rename");
    typed(&mut h, "rename", " one");
    board.columns[0].cards[0].title = "Alpha title one".into();
    h.state_mut().rename = Some(Renaming::new(&board, (0, 0)));
    h.run_steps(2);
    click(&mut h, "rename");
    undo(&mut h);
    assert_eq!(h.state().rename.as_ref().unwrap().text, "Alpha title one");
}
