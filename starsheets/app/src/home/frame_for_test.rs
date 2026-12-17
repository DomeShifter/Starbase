//! Card 335 slice H: the one per-frame call every Home kittest uses, the same two steps the real
//! driver (web.rs / native.rs) takes each frame: `logic` (answers applied, polls, relists,
//! watchdogs), then `ui`. A test that built its harness with `home.ui(ui)` alone never ran the
//! request-driven half of the home screen.

use super::Home;

impl Home {
    /// One real frame of the home screen: `logic`, then `ui`.
    pub(crate) fn frame_for_test(&mut self, ui: &mut egui::Ui) {
        self.logic(ui.ctx());
        self.ui(ui);
    }

    /// A frame for a test that draws ONE part of the screen (`main_ui`, `left_ui`, `bin_ui`, a
    /// drive dialog, `item_menu`, `top_ui` ...): `logic` first, exactly as in the real driver, then
    /// the sub-view. Card 335 slice I: these harnesses used to call the sub-view alone.
    pub(crate) fn frame_for_test_with(&mut self, ui: &mut egui::Ui, view: impl FnOnce(&mut Home, &mut egui::Ui)) {
        self.logic(ui.ctx());
        view(self, ui);
    }
}
