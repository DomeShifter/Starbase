//! An inline message under a form part (card 170): a red "can't do this" line or an amber
//! "this will also happen" warning, each with its icon. Shared by every app's settings and pickers.

use egui::{Align, Color32, Layout, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

use super::{Look, rgb};

/// What kind of message it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageTone {
    /// Refused: the action can't go ahead (error red, round "!" icon).
    Problem,
    /// Allowed, but something else changes too (amber, warning triangle).
    Warning,
}

const ICON: f32 = 18.0;

/// Amber for warnings: dark enough on light cards, light enough on dark ones.
pub fn warning_colour(dark: bool) -> Color32 {
    if dark { Color32::from_rgb(0xF2, 0xB8, 0x4B) } else { Color32::from_rgb(0x8A, 0x5A, 0x00) }
}

/// The message colour for `tone` (red from the house look, amber for warnings).
pub fn message_colour(look: &Look, tone: MessageTone, dark: bool) -> Color32 {
    match tone {
        MessageTone::Problem => {
            if dark {
                look.danger
            } else {
                rgb(crate::current::house::ERROR)
            }
        }
        MessageTone::Warning => warning_colour(dark),
    }
}

/// Draws `text` with the tone's icon, wrapping to the width available. Nothing when `text` is empty.
pub fn inline_message(ui: &mut Ui, look: &Look, tone: MessageTone, text: &str) -> Option<Response> {
    if text.is_empty() {
        return None;
    }
    let ink = message_colour(look, tone, ui.visuals().dark_mode);
    let r = ui.allocate_ui_with_layout(vec2(ui.available_width(), ICON), Layout::left_to_right(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (icon, _) = ui.allocate_exact_size(vec2(ICON, ICON), Sense::hover());
        paint_icon(ui, icon, tone, ink);
        ui.add(egui::Label::new(RichText::new(text).color(ink)).wrap().selectable(false));
    });
    Some(r.response)
}

fn paint_icon(ui: &Ui, r: Rect, tone: MessageTone, ink: Color32) {
    let p = ui.painter();
    match tone {
        MessageTone::Problem => {
            p.circle_stroke(r.center(), r.width() / 2.0 - 1.0, Stroke::new(1.5, ink));
            p.line_segment([r.center() + vec2(0.0, -4.5), r.center() + vec2(0.0, 1.5)], Stroke::new(1.8, ink));
            p.circle_filled(pos2(r.center().x, r.center().y + 4.5), 1.0, ink);
        }
        MessageTone::Warning => crate::header::warning(p, r, ink),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_are_amber_and_problems_red() {
        let look = Look::LIGHT;
        assert_ne!(message_colour(&look, MessageTone::Warning, false), message_colour(&look, MessageTone::Problem, false));
        assert_eq!(message_colour(&look, MessageTone::Warning, true), warning_colour(true));
    }

    #[test]
    fn empty_text_draws_nothing() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert!(inline_message(ui, &Look::LIGHT, MessageTone::Problem, "").is_none());
            });
        });
    }
}
