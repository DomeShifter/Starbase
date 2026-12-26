//! Card 595: the row above a board, drawn with the app's own fonts.

use egui::{Rect, vec2};
use egui_kittest::Harness;

use super::kanban_bar::{Bar, Click, show};
use super::kanban_tags_tests::{click, seen, spot};
use crate::theme;

struct State {
    name: String,
    editable: bool,
    saving: bool,
    archive: bool,
    clicks: Vec<Click>,
}

fn row(width: f32, name: &str, editable: bool) -> Harness<'static, State> {
    let state = State { name: name.into(), editable, saving: false, archive: false, clicks: Vec::new() };
    let mut h = Harness::builder().with_size(vec2(width, 200.0)).build_ui_state(
        |ui, s: &mut State| {
            let bar = Bar { name: &s.name, editable: s.editable, saving: s.saving, numbering: false, archive: (3, s.archive), bin: (12, false) };
            s.clicks.extend(show(ui, &bar));
        },
        state,
    );
    super::driver::real_fonts(&h.ctx);
    h.run_steps(4);
    h
}

/// The middle of a drawn capital letter: a text's box can be centred while its letters are not.
fn middle_of_first_letter(shapes: &[egui::epaint::ClippedShape], words: &str) -> Option<f32> {
    fn find(shape: &egui::Shape, words: &str) -> Option<Rect> {
        match shape {
            egui::Shape::Vec(all) => all.iter().find_map(|s| find(s, words)),
            egui::Shape::Text(t) if t.galley.text().starts_with(words) => {
                let row = t.galley.rows.first()?;
                let glyph = row.glyphs.first()?;
                Some(Rect::from_min_size(t.pos + row.pos.to_vec2() + glyph.pos.to_vec2() + glyph.uv_rect.offset, glyph.uv_rect.size))
            }
            _ => None,
        }
    }
    shapes.iter().find_map(|s| find(&s.shape, words)).map(|r| r.center().y)
}

/// Name, dots, Fields, Archive and Bin have their middle on one line: the drawn letters, not only their boxes.
#[test]
fn the_row_above_a_board_stands_on_one_line() {
    let mut h = row(1280.0, "Kitchen", true);
    for archive in [false, true] {
        h.state_mut().archive = archive;
        h.run_steps(2);
        let line = spot(&h, "kanban:board-menu").center().y;
        for words in ["Kitchen", "Fields", "Archive (3)", "Bin (12)"] {
            let middle = middle_of_first_letter(&h.output().shapes, words).unwrap_or_else(|| panic!("{words} isn't drawn"));
            assert!((middle - line).abs() <= 1.0, "{words}: its letters at {middle}, the dots at {line}");
        }
        let heights = ["kanban:fields", "kanban:archive", "kanban:bin"].map(|n| spot(&h, n).y_range());
        assert!(heights.iter().all(|y| *y == heights[0]), "one height: {heights:?}");
    }
}

/// A long name is cut off, so the buttons stay in the window; a short one keeps them beside it.
#[test]
fn a_long_board_name_leaves_room_for_the_buttons() {
    let long = "Everything we still want to do in the house and the garden before the summer ".repeat(4);
    for width in [1280.0, 640.0] {
        for editable in [true, false] {
            let mut h = row(width, &long, editable);
            let (name, bin) = (spot(&h, "kanban:board-name"), spot(&h, "kanban:bin"));
            assert!(bin.right() <= width && bin.left() > name.right(), "{width}: {name:?} {bin:?}");
            assert!(bin.right() > width - 40.0, "the name uses the room there is: {bin:?}");
            let archive = spot(&h, "kanban:archive");
            h.state_mut().saving = true;
            h.run_steps(2);
            assert_eq!(spot(&h, "kanban:archive"), archive, "nothing moves while saving");
            h.state_mut().saving = false;
            h.state_mut().name = "Kitchen".into();
            h.run_steps(2);
            assert!(spot(&h, "kanban:archive").left() < 320.0, "{:?}", spot(&h, "kanban:archive"));
        }
    }
}

#[test]
fn each_button_of_the_row_says_what_was_clicked() {
    let mut h = row(1280.0, "Kitchen", true);
    for name in ["kanban:fields", "kanban:archive", "kanban:bin", "kanban:board-menu", "kanban:numbering"] {
        click(&mut h, name);
    }
    assert_eq!(h.state().clicks, [Click::Fields, Click::Archive, Click::Bin, Click::Numbering]);
    let h = row(1280.0, "Kitchen", false);
    assert!(seen(&h, "kanban:board-menu").is_none() && seen(&h, "kanban:fields").is_none());
    assert!(seen(&h, "kanban:archive").is_some() && seen(&h, "kanban:bin").is_some());
}

/// The one that is open is filled.
#[test]
fn the_open_archive_is_lit() {
    let filled = |h: &Harness<'_, State>| {
        let at = spot(h, "kanban:archive");
        let chosen = theme::look().selected;
        h.output().shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == chosen && r.rect.center().distance(at.center()) < 1.0))
    };
    let mut h = row(1280.0, "Kitchen", true);
    assert!(!filled(&h));
    h.state_mut().archive = true;
    h.run_steps(2);
    assert!(filled(&h));
}
