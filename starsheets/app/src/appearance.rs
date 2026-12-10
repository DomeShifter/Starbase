//! Settings > Appearance (card 121): the Colour scheme choice, Match system | Light | Dark.
//! The choice itself lives in `starbase_design::scheme`; this draws it from house parts.

use crate::{house, theme};
use starbase_design::scheme::{self, Scheme};

/// Least width of each part of the switch.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const PART_W: [f32; 3] = [112.0, 80.0, 80.0];

/// What the person did on the Appearance tab this frame.
#[derive(Default, Debug, PartialEq)]
pub struct Out {
    /// A colour scheme just picked (shown at once as a preview).
    pub picked: Option<Scheme>,
    /// "Only on this computer" was just switched; the value it had before.
    pub here_was: Option<bool>,
    /// "Reset my settings to the defaults" was pressed (no confirm, card 142 slice 3b).
    pub reset: bool,
}

/// The Appearance tab (mockup 142 v1, screens 1-2). Targets: `appearance:scheme:system|light|dark`
/// (the three parts), `appearance:here` (the "Only on this computer" switch), `appearance:reset`
/// (the Reset button) and `appearance:now` (the card).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn ui(ui: &mut egui::Ui) -> Out {
    let mut out = Out::default();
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
    out.picked = picked.map(|i| Scheme::ALL[i]);
    if let Some(s) = out.picked {
        theme::set_scheme(s);
    }
    house::gap(ui);
    let was = scheme::only_here();
    let mut on = was;
    let line = scheme::only_here_line(on, theme::scheme(), scheme::account_scheme());
    if house::switch_row(ui, "appearance:here", "Only on this computer", &line, &mut on, true).changed() || on != was {
        scheme::set_only_here(on);
        out.here_was = Some(was);
    }
    house::note(ui, NOTE);
    house::gap(ui);
    let (line, hint) = theme::scheme().right_now(scheme::system_dark());
    let rect = starbase_design::ui::info_card(ui, theme::look(), "Right now", &line, hint);
    house::target(ui.ctx(), "appearance:now", rect);
    house::gap(ui);
    ui.separator();
    house::gap(ui);
    ui.label(egui::RichText::new("Reset").size(house::LABEL).strong().color(theme::text()));
    house::note(ui, RESET_NOTE);
    house::gap(ui);
    let r = ui.add(house::secondary(RESET));
    house::target(ui.ctx(), "appearance:reset", r.rect);
    out.reset = r.clicked();
    out
}

/// The note under the switch (mockup wording, card 121 / 142 v1).
const NOTE: &str = "Photos always uses the dark appearance, whatever you choose here.";
/// The Reset section (mockup 142 v1, screen 1).
pub const RESET: &str = "Reset my settings to the defaults";
const RESET_NOTE: &str = "Put all your settings back to the defaults, on every computer you sign in to. Your files are not touched.";
/// The message after a reset (mockup 142 v1, screen 3); it offers Undo for 8 seconds.
pub const RESET_DONE: &str = "Settings reset to the defaults.";

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
/// What the test hook reports: the choice, what the computer says, and what is showing.
pub fn test_state() -> serde_json::Value {
    serde_json::json!({ "choice": theme::scheme().word(), "only_here": scheme::only_here(), "system_dark": scheme::system_dark(), "dark": theme::drive_dark() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_says_photos_stays_dark() {
        assert_eq!(NOTE, "Photos always uses the dark appearance, whatever you choose here.");
    }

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
