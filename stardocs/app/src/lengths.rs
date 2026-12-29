//! Lengths in the windows (cards 630 and 631): written and read in the person's own unit and with their own
//! decimal sign, kept in points.

use wordcraft_geom::{Unit, parse_measure};
use wordcraft_ui_egui::WordApp;

/// How lengths are written, and which papers come first.
pub struct Units {
    pub unit: Unit,
    pub decimal: char,
    pub american: bool,
}

impl Units {
    pub fn of(app: &WordApp) -> Units {
        let region = app.session.region();
        Units { unit: app.session.units(), decimal: region.decimal(), american: region.uses_letter() }
    }

    pub fn show(&self, pt: f32) -> String {
        self.unit.format_with(pt, self.decimal)
    }

    /// "21 × 29.7 cm"
    pub fn sheet(&self, w: f32, h: f32) -> String {
        format!("{} × {}", self.unit.number(w, self.decimal), self.show(h))
    }
}

/// `text` as a length from `least` to `most` points.
pub fn read(text: &str, least: f32, most: f32, unit: Unit) -> Option<f32> {
    // 0.25 cm is a hair less than the least side of a page, and 55.88 cm one more than the longest.
    let v = parse_measure(text, unit).filter(|v| (least - 0.2..=most + 0.2).contains(v))?;
    Some(v.clamp(least, most))
}
