//! A row of round colour swatches spread across the width: the chosen one ringed, changed ones
//! marked with a small dot under them (the photo editor's Colour mix is the first user).

use egui::{Color32, Rect, Response, Sense, Stroke, Ui, vec2};

use super::Look;

/// One swatch: its colour, its name (the hover text) and whether it has changes (a dot under it).
pub struct Swatch {
    pub colour: Color32,
    pub name: String,
    pub changed: bool,
}

/// Height of the row: the swatch plus room for the dot under it.
pub const SWATCH_ROW_HEIGHT: f32 = 40.0;
/// Swatch diameter (smaller when the row is narrow).
const SWATCH: f32 = 26.0;

pub struct SwatchRowOut {
    pub rects: Vec<Rect>,
    pub clicked: Option<usize>,
    pub responses: Vec<Response>,
}

/// Draws `items` evenly across the available width; `chosen` gets a ring in the text colour.
pub fn swatch_row(ui: &mut Ui, look: &Look, items: &[Swatch], chosen: Option<usize>) -> SwatchRowOut {
    let n = items.len().max(1) as f32;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SWATCH_ROW_HEIGHT), Sense::hover());
    let cell = row.width() / n;
    let d = SWATCH.min(cell - 6.0).max(12.0);
    let mut out = SwatchRowOut { rects: Vec::new(), clicked: None, responses: Vec::new() };
    for (i, s) in items.iter().enumerate() {
        let c = egui::pos2(row.left() + cell * (i as f32 + 0.5), row.top() + d / 2.0 + 3.0);
        let rect = Rect::from_center_size(c, vec2(d + 6.0, d + 6.0));
        let resp = ui.interact(rect, ui.scope_id().with(("swatch_row", i)), Sense::click()).on_hover_text(&s.name);
        let p = ui.painter();
        if resp.hovered() {
            p.circle_filled(c, d / 2.0 + 3.0, look.hover);
        }
        p.circle_filled(c, d / 2.0, s.colour);
        if chosen == Some(i) {
            p.circle_stroke(c, d / 2.0 + 2.0, Stroke::new(2.0, look.text));
        }
        if s.changed {
            p.circle_filled(egui::pos2(c.x, row.bottom() - 4.0), 2.5, look.accent);
        }
        if resp.clicked() {
            out.clicked = Some(i);
        }
        out.rects.push(rect);
        out.responses.push(resp);
    }
    out
}
