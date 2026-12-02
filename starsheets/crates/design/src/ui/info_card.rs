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
