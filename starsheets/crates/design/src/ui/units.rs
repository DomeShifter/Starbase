//! Card 627: the control of "Measurements", one for every app that shows Docs' settings.

use super::Look;
use crate::units::{Units, choose, chosen};
use egui::{Rect, Ui};

const PARTS: [Units; 3] = [Units::Auto, Units::Cm, Units::In];

/// The word on each part. `automatic`: what Automatic gives this person now, if that is known.
pub fn units_labels(automatic: Option<Units>) -> [&'static str; 3] {
    let auto = match automatic {
        Some(Units::Cm) => "Automatic (centimetres)",
        Some(Units::In) => "Automatic (inches)",
        _ => "Automatic",
    };
    [auto, "Centimetres", "Inches"]
}

/// Automatic, centimetres or inches; a click keeps it at once. Returns where each part is.
pub fn units_choice(ui: &mut Ui, look: &Look, automatic: Option<Units>) -> [Rect; 3] {
    let now = PARTS.iter().position(|u| *u == chosen()).unwrap_or_default();
    let (picked, parts) = super::segmented(ui, look, &units_labels(automatic), now, &[]);
    if let Some(to) = picked.and_then(|i| PARTS.get(i)) {
        choose(*to);
        ui.ctx().request_repaint();
    }
    [parts[0].rect, parts[1].rect, parts[2].rect]
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    /// The control as Docs and Drive draw it. Where Automatic isn't known it says no unit.
    #[test]
    fn each_part_is_chosen_by_a_click() {
        for (automatic, first) in [(Some(Units::Cm), "Automatic (centimetres)"), (Some(Units::In), "Automatic (inches)"), (None, "Automatic")] {
            let mut h = egui_kittest::Harness::new_ui(|ui| {
                units_choice(ui, Look::pick(false), automatic);
            });
            for (label, want) in [("Inches", Units::In), ("Centimetres", Units::Cm), (first, Units::Auto)] {
                h.get_by_label(label).click();
                h.run_steps(3);
                assert_eq!(chosen(), want, "{label}");
            }
        }
    }
}
