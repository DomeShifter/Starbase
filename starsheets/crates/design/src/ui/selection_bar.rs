//! Selecting several things inside a page (Photos People, a person's faces): the tick circle on
//! each item ([`tick_mark`]) and the pill that replaces a page's count line while something is
//! ticked ([`selection_bar`]: "3 selected · Merge into one · Hide · Cancel").

use super::{Look, primary_button, secondary_button};
use crate::current::text;
use egui::{Color32, CornerRadius, Frame, Margin, Painter, Pos2, Response, RichText, Stroke, Ui, vec2};

/// The height of a [`selection_bar`].
pub const SELECTION_BAR_H: f32 = 44.0;
/// The corner of a [`selection_bar`]: a pill, like the buttons in it.
pub const SELECTION_BAR_RADIUS: u8 = 16;

/// One button in a [`selection_bar`]: its label, whether it is the filled main action, and
/// whether it can be pressed now (Merge into one needs two ticked).
#[derive(Clone, Copy, Debug)]
pub struct SelectionAction<'a> {
    pub label: &'a str,
    pub main: bool,
    pub enabled: bool,
}

impl<'a> SelectionAction<'a> {
    /// The filled main action.
    pub fn main(label: &'a str, enabled: bool) -> Self {
        Self { label, main: true, enabled }
    }

    /// An outlined action (Hide, Cancel).
    pub fn plain(label: &'a str, enabled: bool) -> Self {
        Self { label, main: false, enabled }
    }
}

/// The in-page selection pill: the full width, [`Look::selected`] fill, the count in medium
/// weight on the left ("3 selected"), the buttons in order on the right. Returns one response
/// per action, in the order given.
pub fn selection_bar(ui: &mut Ui, look: &Look, count: &str, actions: &[SelectionAction<'_>]) -> (Response, Vec<Response>) {
    let mut out = Vec::with_capacity(actions.len());
    let frame = Frame::new().fill(look.selected).corner_radius(CornerRadius::same(SELECTION_BAR_RADIUS)).inner_margin(Margin {
        left: 16,
        right: 8,
        top: 4,
        bottom: 4,
    });
    let r = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(SELECTION_BAR_H - 8.0);
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(count).font(crate::header::bold(ui.ctx(), text::BODY)).color(look.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let mut rev: Vec<Response> = actions
                        .iter()
                        .rev()
                        .map(|a| {
                            let pill = if a.main { primary_button(look, a.label) } else { secondary_button(look, a.label) };
                            ui.add_enabled(a.enabled, pill)
                        })
                        .collect();
                    rev.reverse();
                    out = rev;
                });
            });
        })
        .response;
    (r, out)
}

/// The round tick on a selectable item, drawn (no glyph, so no font can lack it): ticked = an
/// accent disc with a check in the card colour; not ticked = a see-through dark disc with a
/// light ring (shown while choosing, so every item says it can be ticked).
pub fn tick_mark(p: &Painter, look: &Look, centre: Pos2, radius: f32, on: bool) {
    if on {
        p.circle_filled(centre, radius, look.accent);
        let s = radius / 10.0;
        let pts = vec![centre + vec2(-4.5 * s, 0.2 * s), centre + vec2(-1.3 * s, 3.4 * s), centre + vec2(4.8 * s, -3.4 * s)];
        p.add(egui::Shape::line(pts, Stroke::new(2.0, look.card)));
    } else {
        p.circle(centre, radius - 1.0, Color32::from_black_alpha(90), Stroke::new(2.0, look.text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar answers each button in the order given, and a disabled one never clicks.
    #[test]
    fn bar_returns_one_response_per_action_in_order() {
        let mut h = egui_kittest::Harness::new_ui_state(
            |ui, got: &mut Vec<(bool, f32)>| {
                let acts =
                    [SelectionAction::main("Merge into one", false), SelectionAction::plain("Hide", true), SelectionAction::plain("Cancel", true)];
                let (_, r) = selection_bar(ui, &Look::DARK, "1 selected", &acts);
                *got = r.iter().map(|r| (r.enabled(), r.rect.left())).collect();
            },
            Vec::new(),
        );
        // Fonts before the first real frame (a font added inside a frame panics in kittest).
        h.ctx.set_fonts(egui::FontDefinitions::default());
        h.run();
        let got = h.state().clone();
        assert_eq!(got.len(), 3);
        assert!(!got[0].0 && got[1].0 && got[2].0, "Merge into one off, the others on");
        assert!(got[0].1 < got[1].1 && got[1].1 < got[2].1, "left to right in the order given");
    }
}
