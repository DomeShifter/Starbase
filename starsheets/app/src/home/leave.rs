//! Card 701: leaving with files not uploaded yet, or something typed and not saved, asks first.

use super::Home;

/// The desktop window's close button, while something would be lost.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Closing {
    #[default]
    No,
    /// The question is on the screen.
    Asked,
    /// The person said yes.
    Yes,
}

impl Home {
    /// The browser asks "Leave page?" before the tab closes or loads another page, and the desktop's
    /// own window its question: files not uploaded yet (waiting, on their way or failed), or
    /// something changed and not saved.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn asks_before_leaving(&self) -> bool {
        self.unsaved_work() || self.holds_work()
    }

    /// The desktop's own window: the close button asks the same.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ask_before_closing(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::Confirm;
        if !self.asks_before_leaving() {
            if self.closing == Closing::Asked {
                // Everything was uploaded while it was asked.
                self.closing = Closing::No;
            }
            return;
        }
        if self.closing != Closing::Yes && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.closing = Closing::Asked;
        }
        if self.closing != Closing::Asked {
            return;
        }
        let line = match self.uploads.held() + self.photos.up.batch.held() {
            0 => "Some changes are not saved yet. They will be lost if you close now.".to_string(),
            1 => "1 file is not uploaded yet. It will not be uploaded if you close now.".to_string(),
            n => format!("{n} files are not uploaded yet. They will not be uploaded if you close now."),
        };
        match crate::house::confirm(ctx, "close_window", "Close Starbase Drive?", &line, "Close") {
            Confirm::Yes => {
                self.closing = Closing::Yes;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Confirm::Cancel => self.closing = Closing::No,
            Confirm::Open => {}
        }
    }
}
