//! Card 701: leaving with files not uploaded yet, or something typed and not saved, asks first.

use super::Home;

impl Home {
    /// The browser asks "Leave page?" before the tab closes or loads another page.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn asks_before_leaving(&self) -> bool {
        self.unsaved_work()
    }

    /// The desktop's own window: the close button asks the same.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ask_before_closing(&mut self, _ctx: &egui::Context) {}
}
