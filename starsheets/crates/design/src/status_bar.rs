//! The details bar at the bottom of a document app (card #238): a calm strip with plain
//! information on the left and on the right ("Page 2 of 5 · 1,204 words" … "Spelling: English (UK) ⌄").
//! Docs uses it first; Slides ("Slide 3 of 12") can use it next. It brings its own sizes and
//! colours (from a [`Look`]), so no app has to install anything first (E21).
//!
//! Matched to GridCraft's own bottom bar (height, top line, 13 px text) without moving Sheets.

use egui::{Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Stroke, Ui, vec2};

use crate::ui::Look;

/// Bar height: the same as GridCraft's bottom bar.
pub const HEIGHT: f32 = 38.0;
/// Text size of every item (house `muted` text, 13 px).
pub const TEXT: f32 = 13.0;
/// Space between items.
pub const GAP: f32 = 12.0;
/// Inner padding of a clickable item (the hover pill).
const PAD: egui::Vec2 = egui::vec2(8.0, 3.0);

/// Colours of the bar, taken from the app's house [`Look`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarLook {
    pub fill: Color32,
    pub line: Color32,
    pub text: Color32,
    pub hover: Color32,
    pub pill: Color32,
    pub dot: Color32,
}

impl BarLook {
    pub fn from_look(l: &Look) -> Self {
        BarLook { fill: l.card, line: l.edge, text: l.dim, hover: l.hover, pill: l.selected, dot: l.accent }
    }
}

/// The bar's frame: fill, a 1 px top line and side padding. Use as the frame of a bottom panel
/// of [`HEIGHT`].
pub fn frame(look: &BarLook) -> egui::Frame {
    egui::Frame::new().fill(look.fill).inner_margin(egui::Margin::symmetric(12, 0)).stroke(Stroke::NONE)
}

/// Draws the bar's content: `left` from the left edge, `right` from the right edge (laid out
/// right to left, so the first item added is the rightmost). Paints the top line.
pub fn status_bar(ui: &mut Ui, look: &BarLook, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let full = ui.max_rect();
    ui.painter().hline(full.x_range().expand(12.0), full.top(), Stroke::new(1.0, look.line));
    ui.spacing_mut().item_spacing.x = GAP;
    ui.horizontal_centered(|ui| {
        left(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
}

fn galley(ui: &Ui, text: &str, color: Color32) -> std::sync::Arc<egui::Galley> {
    ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(TEXT), color)
}

/// Width `text` takes as a bar item, padding included: the reserved width of a slot measured at
/// build time from its longest likely text ("11,111 of 11,111 words").
pub fn slot_width(ui: &Ui, text: &str) -> f32 {
    galley(ui, text, Color32::WHITE).size().x + 2.0 * PAD.x
}

/// Plain information: muted text, no hover, no pointer, not a button.
pub fn text_item(ui: &mut Ui, look: &BarLook, text: &str) -> Response {
    ui.label(RichText::new(text).size(TEXT).color(look.text)).interact(Sense::hover())
}

/// A clickable item: muted text in a slot at least `min_width` wide (so the items after it never
/// move), a soft pill when `selected`, the hover fill under the pointer, and an optional accent
/// dot before the text.
pub fn button_item(ui: &mut Ui, look: &BarLook, text: &str, selected: bool, dot: bool, min_width: f32) -> Response {
    item(ui, look, text, selected, dot, min_width, false)
}

/// A [`button_item`] that opens a menu: the one shared drop-down arrow after the text.
pub fn menu_item(ui: &mut Ui, look: &BarLook, text: &str, dot: bool, min_width: f32) -> Response {
    item(ui, look, text, false, dot, min_width, true)
}

fn item(ui: &mut Ui, look: &BarLook, text: &str, selected: bool, dot: bool, min_width: f32, arrow: bool) -> Response {
    let g = galley(ui, text, look.text);
    let dot_w = if dot { 10.0 } else { 0.0 };
    let arrow_w = if arrow { crate::ui::dropdown::GAP + crate::ui::ARROW_W } else { 0.0 };
    let w = (g.size().x + dot_w + arrow_w + 2.0 * PAD.x).max(min_width);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, g.size().y + 2.0 * PAD.y), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    // Screen readers and tests find the item by its text.
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    if ui.is_rect_visible(rect) {
        let pill = Rect::from_min_size(rect.min, vec2(g.size().x + dot_w + arrow_w + 2.0 * PAD.x, rect.height()));
        // A reserved slot keeps its width, but the pill hugs the text, on the slot's left.
        let r = CornerRadius::same((rect.height() / 2.0) as u8);
        if selected {
            ui.painter().rect_filled(pill, r, look.pill);
        }
        if resp.hovered() {
            ui.painter().rect_filled(pill, r, look.hover);
        }
        let mut x = pill.left() + PAD.x;
        if dot {
            ui.painter().circle_filled(egui::pos2(x + 3.0, rect.center().y), 3.0, look.dot);
            x += dot_w;
        }
        let text_end = x + g.size().x;
        ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, look.text);
        if arrow {
            let centre = egui::pos2(text_end + arrow_w - crate::ui::ARROW_W / 2.0, rect.center().y);
            crate::ui::paint_dropdown_arrow(ui.painter(), centre, look.text);
        }
    }
    resp
}

/// Thousands with commas ("1,204"), as the bar writes every count.
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "1 word", "1,204 words", "11 of 1,204 words"; the same for "character".
pub fn count_text(unit: &str, total: u64, selected: Option<u64>) -> String {
    let plural = |n: u64| if n == 1 { unit.to_owned() } else { format!("{unit}s") };
    match selected {
        None => format!("{} {}", thousands(total), plural(total)),
        Some(n) => format!("{} of {} {}", thousands(n), thousands(total), plural(total)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_like_the_mockups() {
        assert_eq!(count_text("word", 1204, None), "1,204 words");
        assert_eq!(count_text("word", 1, None), "1 word");
        assert_eq!(count_text("word", 1204, Some(11)), "11 of 1,204 words");
        assert_eq!(count_text("character", 6830, Some(52)), "52 of 6,830 characters");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }
}
