//! The find row shared by Sheets' Ctrl+F bar and Docs' Navigation pane (card 353 C): the count
//! ("3 of 12", "No results") and the up and down arrows. One drawing, so the two apps cannot drift;
//! each passes its own icons and sizes (the look it had before) and acts on the answer. The Spelling and
//! grammar panel (card 621) steps through the mistakes with it.

use super::*;

/// How the row looks: the app's own icon and button sizes, so a host keeps its look.
#[derive(Clone, Copy, Debug)]
pub struct FindStepLook {
    /// Side of the square arrow buttons.
    pub button: Vec2,
    /// Side of the arrow icons.
    pub icon: f32,
    /// Corner radius of a hovered arrow button.
    pub radius: u8,
    /// Size of the count text.
    pub text_size: f32,
    /// The arrows at the right edge of the row instead of beside the count.
    pub spread: bool,
}

type Vec2 = egui::Vec2;

/// What the row did this frame.
pub struct FindStepOut {
    /// `Some(-1)` = up (previous), `Some(1)` = down (next); never while there is nothing to step to.
    pub step: Option<i64>,
    /// The up arrow, for the app's own target names and tests.
    pub prev: Response,
    /// The down arrow.
    pub next: Response,
}

/// The arrows' names in a search.
pub const MATCH_TIPS: [&str; 2] = ["Previous match", "Next match"];

/// The count `text` and the two arrows, left to right, in the row `ui` is laying out. With
/// `can_step` false (no matches, or a pattern that is not valid) both arrows are greyed and do
/// nothing, so a click or a press can never step a list that is empty. `tips` name the two arrows
/// ([`MATCH_TIPS`] where a search is stepped through).
pub fn find_step_row(
    ui: &mut Ui,
    look: &Look,
    style: FindStepLook,
    text: &str,
    can_step: bool,
    icons: [Option<egui::Image<'static>>; 2],
    tips: [&str; 2],
) -> FindStepOut {
    ui.label(RichText::new(text).size(style.text_size).color(look.dim));
    if style.spread {
        ui.add_space((ui.available_width() - 2.0 * style.button.x - ui.spacing().item_spacing.x).max(0.0));
    }
    let [up, down] = icons;
    let arrow = |ui: &mut Ui, icon: Option<egui::Image<'static>>, tip: &str| {
        let b = match icon {
            Some(img) => egui::Button::image(img.fit_to_exact_size(vec2(style.icon, style.icon))),
            None => egui::Button::new(RichText::new(tip).size(style.text_size)),
        };
        let b = b.frame_when_inactive(false).corner_radius(CornerRadius::same(style.radius)).min_size(style.button);
        let r = ui.add_enabled(can_step, b).on_hover_text(tip);
        // The name a test (or a screen reader) finds the arrow by.
        // (Enabled as the button really is, not as asked: a row that ignored `can_step` shows as enabled.)
        let on = r.enabled();
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, tip));
        r
    };
    let prev = arrow(ui, up, tips[0]);
    let next = arrow(ui, down, tips[1]);
    let step = if can_step {
        if prev.clicked() {
            Some(-1)
        } else if next.clicked() {
            Some(1)
        } else {
            None
        }
    } else {
        None
    };
    FindStepOut { step, prev, next }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    fn row(can_step: bool) -> Harness<'static, Option<i64>> {
        Harness::builder().with_size(vec2(300.0, 60.0)).build_ui_state(
            move |ui, st: &mut Option<i64>| {
                let style = FindStepLook { button: vec2(28.0, 24.0), icon: 18.0, radius: 3, text_size: 13.0, spread: false };
                let out = find_step_row(ui, &Look::LIGHT, style, "No results", can_step, [None, None], MATCH_TIPS);
                if out.step.is_some() {
                    *st = out.step;
                }
            },
            None,
        )
    }

    /// Zero matches: both arrows are disabled and a click steps nothing (shared by Docs and Sheets).
    #[test]
    fn no_matches_disables_both_arrows() {
        let mut h = row(false);
        h.run();
        h.get_by_label("Previous match").click();
        h.get_by_label("Next match").click();
        h.run();
        assert_eq!(*h.state(), None, "a disabled arrow steps nothing");
        assert!(h.get_by_label("Previous match").accesskit_node().is_disabled() && h.get_by_label("Next match").accesskit_node().is_disabled());
    }

    /// With matches the arrows answer -1 (up) and 1 (down).
    #[test]
    fn up_is_minus_one_and_down_is_plus_one() {
        let mut h = row(true);
        h.run();
        h.get_by_label("Previous match").click();
        h.run();
        assert_eq!(*h.state(), Some(-1));
        h.get_by_label("Next match").click();
        h.run();
        assert_eq!(*h.state(), Some(1));
    }
}
