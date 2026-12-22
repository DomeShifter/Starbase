//! The shared pill buttons' look when they can't be pressed (card 446).

use super::*;

/// The colour a pill's label is drawn in.
fn label_colour(enabled: bool, pill: fn(&Look, &str) -> Pill, look: &Look) -> Color32 {
    let mut found = Vec::new();
    let ctx = egui::Context::default();
    let raw = || egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 100.0))), ..Default::default() };
    for _ in 0..2 {
        let mut out = ctx.run_ui(raw(), |ui| {
            ui.add_enabled(enabled, pill(look, "Empty bin"));
        });
        out.textures_delta.clear();
        found = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Empty bin" => {
                    let c = t.galley.job.sections[0].format.color;
                    Some(if c == Color32::PLACEHOLDER { t.fallback_color } else { c })
                }
                _ => None,
            })
            .collect();
    }
    assert_eq!(found.len(), 1, "one label drawn");
    found[0]
}

/// "Empty bin" looked ready to press while the Bin was still being read: only its fill was grey.
#[test]
fn card446_a_pill_that_is_off_has_a_grey_label() {
    for look in [Look::LIGHT, Look::DARK] {
        for pill in [primary_button as fn(&Look, &str) -> Pill, secondary_button] {
            assert_eq!(label_colour(false, pill, &look), look.dim, "off");
            assert_ne!(label_colour(true, pill, &look), look.dim, "on");
        }
    }
}
