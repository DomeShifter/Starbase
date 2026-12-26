//! Card 595: the row above a board: its name, the three dots, Fields, Archive and Bin, all on one
//! line. No browser code, so the tests draw and click it for real.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use egui::{Align, Label, Layout, Rect, RichText, Sense, Ui, UiBuilder, vec2};
use starbase_design::current::size;
use starbase_design::ui as blocks;

use super::kanban_fields_window;
use crate::{house, theme};

/// The shortest a board's name gets.
const NAME_MIN: f32 = 48.0;

pub(super) struct Bar<'a> {
    pub(super) name: &'a str,
    /// Somebody who may only look has no dots and no Fields.
    pub(super) editable: bool,
    pub(super) saving: bool,
    pub(super) numbering: bool,
    /// How many cards are there, and whether they are shown now.
    pub(super) archive: (usize, bool),
    pub(super) bin: (usize, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Click {
    Numbering,
    Fields,
    Archive,
    Bin,
}

/// Draws the row; what was clicked. The row has its height before anything is in it: in a row that
/// grows with its contents the name stays where it was, above the middle of the taller buttons.
pub(super) fn show(ui: &mut Ui, bar: &Bar) -> Option<Click> {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size::ROW_HEIGHT), Sense::hover());
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
    // The name gets what the buttons leave. Their width is known once they are drawn; when it was
    // another one, this frame is drawn again before anybody sees it.
    let id = ui.scope_id().with("kanban-bar-buttons");
    let known: f32 = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let room = (row.width() - known).max(NAME_MIN);
    let name = ui
        .scope(|ui| {
            ui.set_max_width(room);
            // Cut off, it shows the whole name under the pointer.
            ui.add(Label::new(RichText::new(bar.name).heading()).truncate())
        })
        .inner;
    house::target(ui.ctx(), "kanban:board-name", name.rect);
    let left = ui.min_rect().right();
    let clicked = buttons(ui, bar);
    let width = ui.min_rect().right() - left;
    if (width - known).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, width));
        ui.ctx().request_discard("the width of the buttons beside a board's name");
    }
    clicked
}

fn buttons(ui: &mut Ui, bar: &Bar) -> Option<Click> {
    let mut clicked = None;
    if bar.editable && dots(ui, bar) {
        clicked = Some(Click::Numbering);
    }
    if kanban_fields_window::button(ui, bar.editable) {
        clicked = Some(Click::Fields);
    }
    for (name, words, (count, open), click) in
        [("kanban:archive", "Archive", bar.archive, Click::Archive), ("kanban:bin", "Bin", bar.bin, Click::Bin)]
    {
        let r = ui.add(house::quiet_with(None, &format!("{words} ({count})"), open));
        house::target(ui.ctx(), name, r.rect);
        if r.clicked() {
            clicked = Some(click);
        }
    }
    clicked
}

/// The board's "..." menu; true when "Number cards", a ticked row in it, is clicked.
fn dots(ui: &mut Ui, bar: &Bar) -> bool {
    let look = theme::look();
    let button = match crate::icons::icon("more_vert") {
        Some(img) => blocks::quiet_button(look, Some(img), "", false),
        None => blocks::quiet_button(look, None, "More", false),
    };
    // Out of sight while saving, but its room stays: the buttons after it don't move.
    let more = ui.add_visible(!bar.saving, button);
    let mut clicked = false;
    if bar.saving {
        return clicked;
    }
    house::target(ui.ctx(), "kanban:board-menu", more.rect);
    egui::Popup::menu(&more).show(|ui| {
        house::menu(ui, 220.0);
        // Unticked rows keep the label in line with the ticked one (as house::menu_row does).
        let row = match crate::icons::icon("check").filter(|_| bar.numbering) {
            Some(tick) => blocks::menu_row(ui, look, Some(tick), "Number cards", "", true),
            None => blocks::menu_row(ui, look, None, "       Number cards", "", true),
        };
        house::target(ui.ctx(), "kanban:numbering", row.rect);
        house::target(ui.ctx(), "Number cards", row.rect);
        if row.clicked() {
            clicked = true;
            ui.close();
        }
    });
    clicked
}

/// The middle of a drawn capital letter: a text's box can be centred while its letters are not.
#[cfg(test)]
pub(super) fn middle_of_first_letter(shapes: &[egui::epaint::ClippedShape], words: &str) -> Option<f32> {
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
