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
}
