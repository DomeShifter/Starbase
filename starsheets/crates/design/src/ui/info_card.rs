//! The quiet information card: a small grey label, one line saying what is true now, and a hint
//! ("Right now: Your computer is set to light, so Starbase is light."). Settings pages use it.

use super::Look;
use crate::current::{radius, space, text};
use egui::{CornerRadius, Frame, Margin, RichText, Ui};

/// Draws the card full width, with a 1px edge: `label` (small, dim), `line` (body), `hint` (small, dim).
/// Returns the card's rectangle so a test hook can name it.
pub fn info_card(ui: &mut Ui, look: &Look, label: &str, line: &str, hint: &str) -> egui::Rect {
    let r = Frame::NONE
        .fill(look.hover)
        .stroke(egui::Stroke::new(1.0, look.edge))
        .corner_radius(CornerRadius::same(radius::BUTTON))
        .inner_margin(Margin::same(space::L as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = space::S;
            ui.label(RichText::new(label).size(text::NOTE).color(look.dim));
            ui.label(RichText::new(line).size(text::BODY).color(look.text));
            ui.label(RichText::new(hint).size(text::NOTE).color(look.dim));
        });
    r.response.rect
}

/// What [`note_card`] drew: the card's rectangle and its button.
pub struct NoteCardOut {
    pub rect: egui::Rect,
    pub button: egui::Response,
}

/// A short note in a filled box with one button under it (card 98: the photo editor's Detail note
/// "Shown smaller than full size…" with "View at 100 %").
pub fn note_card(ui: &mut Ui, look: &Look, note: &str, button: &str) -> NoteCardOut {
    let r = Frame::NONE.fill(look.hover).corner_radius(CornerRadius::same(radius::PANEL)).inner_margin(Margin::same(space::M as i8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(note).size(text::NOTE).color(look.text));
        ui.add_space(space::S);
        ui.add(super::secondary_button(look, button))
    });
    NoteCardOut { rect: r.response.rect, button: r.inner }
}
