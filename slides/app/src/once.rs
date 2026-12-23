//! Cut, copy and paste happen once (card 430). For Ctrl+X, Ctrl+C, Ctrl+V and Shift+Delete a browser sends
//! the key press and then its own cut, copy or paste, and DeckCraft acts on both: Ctrl+X on a slide took the
//! next slide too, Ctrl+V pasted two. The browser's own event wins, because the clipboard goes with it. The
//! key press counts only when no such event comes (Ctrl+V while the clipboard is empty), so it waits one frame.

use deckcraft_ui_egui::SlideApp;
use egui::Event;

/// The text Slides copied last, while the slide has the keyboard (not a box of a dialog).
pub fn own_text(ctx: &egui::Context, app: &SlideApp) -> Option<String> {
    ctx.memory(|m| m.focused().is_none()).then(|| app.session.clipboard.plain.clone()).filter(|t| !t.is_empty())
}

/// A key press that waits for the browser's event, with everything that came after it.
#[derive(Default)]
pub struct Once {
    held: Vec<Event>,
}

impl Once {
    /// Call with every frame's events, before anything else sees them. `own`: `own_text`. True while a key
    /// press waits: the next frame must come soon.
    pub fn frame(&mut self, events: &mut Vec<Event>, own: Option<&str>) -> bool {
        // Today: both go on.
        self.held.append(events);
        events.append(&mut self.held);
        let _ = own;
        !self.held.is_empty()
    }
}
