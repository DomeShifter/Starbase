//! An inline message under a form part (card 170): a red "can't do this" line or an amber
//! "this will also happen" warning, each with its icon. Shared by every app's settings and pickers.

use egui::{Color32, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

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
    // A filled box in the tone's colour (pink for a refusal, amber for a warning), card 170 frames S1/S2.
    let r = egui::Frame::NONE
        .fill(ink.gamma_multiply(if ui.visuals().dark_mode { 0.22 } else { 0.12 }))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (icon, _) = ui.allocate_exact_size(vec2(ICON, ICON), Sense::hover());
                paint_icon(ui, icon, tone, ink);
                ui.add(egui::Label::new(RichText::new(text).color(ink)).wrap().selectable(tone == MessageTone::Problem));
            });
        });
    Some(r.response)
}

fn paint_icon(ui: &Ui, r: Rect, tone: MessageTone, ink: Color32) {
    let p = ui.painter();
    match tone {
        MessageTone::Problem => {
            // Filled error icon: a solid circle with a light "!".
            let on = Color32::WHITE;
            p.circle_filled(r.center(), r.width() / 2.0 - 1.0, ink);
            p.line_segment([r.center() + vec2(0.0, -4.5), r.center() + vec2(0.0, 1.5)], Stroke::new(1.8, on));
            p.circle_filled(pos2(r.center().x, r.center().y + 4.5), 1.0, on);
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
}
