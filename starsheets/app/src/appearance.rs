//! Settings > Appearance (card 121): the Colour scheme choice, Match system | Light | Dark.
//! The choice itself lives in `starbase_design::scheme`; this draws it from house parts.

use crate::{house, theme};
use starbase_design::scheme::{self, Scheme};

/// Least width of each part of the switch.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const PART_W: [f32; 3] = [112.0, 80.0, 80.0];

/// The Appearance tab. Targets: `appearance:scheme:system|light|dark` (the three parts) and `appearance:now` (the card).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn ui(ui: &mut egui::Ui) {
    house::section(ui, "Appearance");
    house::gap(ui);
    ui.label(egui::RichText::new("Colour scheme").size(house::LABEL).strong().color(theme::text()));
    house::note(ui, "Match system follows your computer: dark at night if it is set that way.");
    house::gap(ui);
    let chosen = Scheme::ALL.iter().position(|s| *s == theme::scheme()).unwrap_or(0);
    let labels = Scheme::ALL.map(Scheme::label);
    let (picked, parts) = house::segmented(ui, &labels, chosen, &PART_W);
    for (r, s) in parts.iter().zip(Scheme::ALL) {
        house::target(ui.ctx(), &format!("appearance:scheme:{}", s.word()), r.rect);
    }
    if let Some(i) = picked {
        theme::set_scheme(Scheme::ALL[i]);
    }
    house::gap(ui);
    house::note(ui, "Saved in this browser for now. Photos always uses the dark appearance, whatever you choose here.");
    house::gap(ui);
    let (line, hint) = theme::scheme().right_now(scheme::system_dark());
    let rect = starbase_design::ui::info_card(ui, theme::look(), "Right now", &line, hint);
    house::target(ui.ctx(), "appearance:now", rect);
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
/// What the test hook reports: the choice, what the computer says, and what is showing.
pub fn test_state() -> serde_json::Value {
    serde_json::json!({ "choice": theme::scheme().word(), "system_dark": scheme::system_dark(), "dark": theme::drive_dark() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_choices_persist_in_the_session() {
        for s in Scheme::ALL {
            theme::set_scheme(s);
            assert_eq!(theme::scheme(), s);
        }
        theme::set_scheme(Scheme::System);
    }

    #[test]
    fn match_system_resolves_from_a_faked_computer_and_the_choice_wins() {
        theme::set_scheme(Scheme::System);
        scheme::fake_system(Some(true));
        assert!(theme::drive_dark());
        scheme::fake_system(Some(false));
        assert!(!theme::drive_dark());
        theme::set_scheme(Scheme::Dark);
        assert!(theme::drive_dark());
        scheme::fake_system(Some(true));
        theme::set_scheme(Scheme::Light);
        assert!(!theme::drive_dark());
        scheme::fake_system(None);
        theme::set_scheme(Scheme::System);
    }
}
