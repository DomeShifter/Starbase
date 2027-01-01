//! What starts a show is not its first "next slide" too. DeckCraft reads the frame's input again for the show,
//! so a show begins in a frame without a click ([`clicking`]); and what still belongs to its start (the second
//! click of a double click, an Enter held down) is taken out before the show sees it ([`ShowStart`]).

use deckcraft_ui_egui::SlideApp;
use egui::{Context, Event, Key, PointerButton, RawInput};

/// A click this soon (in seconds) after the one that started the show is the second of a double click.
const DOUBLE_CLICK: f64 = 0.5;

/// A click is going on: no show begins in this frame. Also while the button is held, or letting it go would be
/// a click in the show.
pub fn clicking(ctx: &Context) -> bool {
    ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_released() || i.pointer.any_down())
}

#[derive(Default)]
pub struct ShowStart {
    /// A show ran in the last frame.
    showing: bool,
    /// When the last click before the show ended.
    clicked: Option<f64>,
    /// The press was taken out: its release goes too.
    dropped: bool,
    /// Enter went down before the show and was not let go since.
    enter: bool,
}

impl ShowStart {
    /// Before anything else reads the input of a frame.
    pub fn before(&mut self, app: &SlideApp, ctx: &Context, raw: &mut RawInput) {
        let showing = app.show.is_some();
        // Pressed while its first picture was still being drawn: not meant for a slide nobody had seen.
        let first = showing && !self.showing;
        self.showing = showing;
        let now = raw.time.unwrap_or_else(|| ctx.input(|i| i.time + f64::from(i.predicted_dt)));
        raw.events.retain(|e| match e {
            Event::PointerButton { button: PointerButton::Primary, pressed: true, .. } => {
                self.dropped = showing && (first || self.clicked.is_some_and(|t| now - t < DOUBLE_CLICK));
                !self.dropped
            }
            Event::PointerButton { button: PointerButton::Primary, pressed: false, .. } => {
                if !showing {
                    self.clicked = Some(now);
                }
                !std::mem::take(&mut self.dropped)
            }
            Event::Key { key: Key::Enter, pressed: true, .. } => {
                self.enter |= !showing;
                !(showing && self.enter)
            }
            Event::Key { key: Key::Enter, pressed: false, .. } | Event::WindowFocused(false) => {
                self.enter = false;
                true
            }
            _ => true,
        });
    }

    /// After DeckCraft has drawn: a show that has just begun gets its second frame at once, so that
    /// [`Self::before`] never takes a later click for an early one.
    pub fn after(&self, app: &SlideApp, ctx: &Context) {
        if app.show.is_some() && !self.showing {
            ctx.request_repaint();
        }
    }
}
