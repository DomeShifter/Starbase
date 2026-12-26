//! The Find pane's "n of N" row (card 353 C): the same shared drawing as Sheets' Ctrl+F bar
//! (`starbase_design::ui::find_step_row`), handed to WordCraft through its host hook.

use starbase_design::ui::{FindStepLook, MATCH_TIPS, find_step_row};
use wordcraft_ui_egui::FindStepped;

/// The row: count text, then the up and down arrows; greyed when there is nothing to step to.
pub fn find_row(ui: &mut egui::Ui, text: &str, can_step: bool) -> FindStepped {
    let style = FindStepLook { button: egui::vec2(28.0, 24.0), icon: 18.0, radius: 3, text_size: 13.0, spread: false };
    let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
    let icons = [crate::icons::icon("keyboard_arrow_up"), crate::icons::icon("keyboard_arrow_down")];
    let out = find_step_row(ui, look, style, text, can_step, icons, MATCH_TIPS);
    let r = |r: egui::Rect| [r.min.x, r.min.y, r.width(), r.height()];
    FindStepped { step: out.step, prev: r(out.prev.rect), next: r(out.next.rect) }
}
