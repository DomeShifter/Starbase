//! Card 630: inches or centimetres, and Letter or A4 for a new page, follow the English chosen in
//! the account's settings, not the browser's language: British is A4 and centimetres, American is
//! Letter and inches. The decimal sign stays the browser's, and so does everything in a browser
//! that isn't English. A region chosen in the person's own preferences wins (`Session::region`).
//! Card 627: centimetres or inches chosen by the person themselves go into the preferences' unit,
//! never into the region: paper and decimal sign can't follow, and Automatic is the region as it is.

use starbase_design::units::{Units, chosen, follows_english};
use wordcraft_geom::{Region, Unit};
use wordcraft_ui_egui::WordApp;

/// Puts the paper and the units of `lang` (`en-GB`, `en-US`) into an English `region`.
pub fn set(region: &mut Region, lang: &str) {
    if follows_english(&region.language) {
        let american = lang.eq_ignore_ascii_case("en-US");
        (region.letter, region.inches) = (Some(american), Some(american));
    }
}

/// A choice of English, or of a unit, that arrived while something with lengths in it was open. What
/// stands there as "1.00" is an inch: it must not turn into a centimetre under the person's hands.
#[derive(Default)]
pub struct Waiting(Option<String>);

impl Waiting {
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "only the browser follows the account"))]
    pub fn want(&mut self, lang: &str) {
        self.0 = Some(lang.to_string());
    }

    /// Puts the waiting choice in use, unless the shell has a window `open`.
    pub fn settle(&mut self, app: &mut WordApp, open: bool) {
        if open || app.dialog.is_some() || app.ui.backstage || app.session.view.format_shape_pane {
            return;
        }
        if let Some(lang) = self.0.take() {
            set(&mut app.session.system_region, &lang);
        }
        app.session.prefs.units = match chosen() {
            Units::Auto => None,
            Units::Cm => Some(Unit::Centimeters),
            Units::In => Some(Unit::Inches),
        };
    }

    /// What Automatic gives this person now, a choice of English that still waits included.
    pub fn automatic(&self, app: &WordApp) -> Option<Units> {
        let mut region = app.session.region();
        if let Some(lang) = self.0.as_deref().filter(|_| app.session.prefs.region.is_none()) {
            set(&mut region, lang);
        }
        match region.units() {
            Unit::Centimeters => Some(Units::Cm),
            Unit::Inches => Some(Units::In),
            _ => None,
        }
    }
}
