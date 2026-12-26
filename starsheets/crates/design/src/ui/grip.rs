//! The six dots something is dragged by: a card on a board, a field or a tag in a list.

use egui::{CursorIcon, Response, Sense, Ui, Vec2, vec2};

use super::Look;

/// The dots in a `size` spot. `drag`: what they say on hover ("Drag card"); `None` = only drawn.
pub fn grip_dots(ui: &mut Ui, look: &Look, size: Vec2, drag: Option<&str>) -> Response {
    let sense = if drag.is_some() { Sense::drag() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    for x in [-3.0, 3.0] {
        for y in [-6.0, 0.0, 6.0] {
            ui.painter().circle_filled(rect.center() + vec2(x, y), 1.65, look.dim);
        }
    }
    match drag {
        Some(tip) => response.on_hover_cursor(CursorIcon::Grab).on_hover_text(tip),
        None => response,
    }
}
