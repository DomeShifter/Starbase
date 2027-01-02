//! Card 639: when a window of ours closes, the text has the keyboard again and nothing typed right after it is
//! lost. One place for all of them: [`crate::shell::Shell`] calls [`AfterWindow::begin`] before it draws them
//! and [`AfterWindow::end`] after, with whether one is open.

use egui::{Event, Key, PointerButton};
use starbase_design::ui::is_typing;
use wordcraft_ui_egui::WordApp;

/// Frames in which the page may still take the keyboard back.
const FRAMES: u8 = 5;

#[derive(Default)]
pub struct AfterWindow {
    /// A window was open at the end of the last frame.
    over: bool,
    /// What this frame brought after the key or click that may close the window.
    after: Vec<Event>,
    left: u8,
    /// What was typed before the page had the keyboard: it comes as soon as the page reads keys again.
    late: Vec<Event>,
    /// The document of the last frame.
    document: u64,
}

/// What is typed after the Escape, or else after the last Enter or click. What comes before it was typed for the
/// window, and so was everything when there is none (a window that closes by an answer of the server).
fn after_closing(events: &[Event]) -> Vec<Event> {
    let at = events.iter().position(|e| matches!(e, Event::Key { key: Key::Escape, pressed: true, .. })).or_else(|| {
        events.iter().rposition(|e| {
            matches!(
                e,
                Event::Key { key: Key::Enter, pressed: true, .. } | Event::PointerButton { button: PointerButton::Primary, pressed: false, .. }
            )
        })
    });
    let Some(at) = at else { return Vec::new() };
    events[at + 1..].iter().filter(|e| is_typing(e)).cloned().collect()
}

impl AfterWindow {
    pub fn begin(&mut self, ctx: &egui::Context) {
        self.after = if self.over { ctx.input(|i| after_closing(&i.events)) } else { Vec::new() };
    }

    /// Print takes the whole window: what waited isn't for the text any more.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// The page can't have the keyboard in the frame in which the window closes: egui still lets nothing under
    /// it have that, and the page's wish would be used up. It reads keys from the frame after it got them.
    /// `by_form`: the window that closed has taken its own typing out of this frame, what is left is the page's.
    pub fn end(&mut self, app: &mut WordApp, ctx: &egui::Context, over: bool, by_form: bool) {
        let was_over = std::mem::replace(&mut self.over, over);
        let closed = was_over && !over;
        let document = app.session.document_id();
        // Another document came. What was typed until now was for the window, or for the document that is gone;
        // a click can't reach the page in the frame after one with a window over it.
        if std::mem::replace(&mut self.document, document) != document && (was_over || self.left > 0) {
            ctx.input_mut(|i| i.events.retain(|e| !is_typing(e)));
            self.after.clear();
            self.late.clear();
        }
        if over {
            // Opened again before the text had what was typed for it: that waits for the next closing.
            self.left = 0;
            // WordCraft gives the page the keyboard after a click on the toolbar; that click may have opened the
            // window.
            app.canvas.want_focus = false;
            return;
        }
        if closed {
            self.left = FRAMES;
        } else if self.left == 0 {
            return;
        } else {
            self.left -= 1;
            if ctx.memory(|m| m.focused()).is_none() {
                app.canvas.want_focus = true;
            }
        }
        let typed: Vec<Event> = ctx.input_mut(|i| {
            let (typed, rest) = std::mem::take(&mut i.events).into_iter().partition(is_typing);
            i.events = rest;
            typed
        });
        self.late.extend(if closed && !by_form { std::mem::take(&mut self.after) } else { typed });
        // The page, or a box that had the keyboard before, reads them now; so does a window of WordCraft's.
        let read = !closed && (app.canvas.focused || ctx.text_edit_focused());
        if read || self.left == 0 || app.dialog.is_some() {
            self.left = 0;
            let mut late = std::mem::take(&mut self.late);
            ctx.input_mut(|i| {
                late.append(&mut i.events);
                i.events = late;
            });
        } else {
            ctx.request_repaint();
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "after_window_tests.rs"]
mod tests;
