//! Cut, copy and paste happen once (card 430). For Ctrl+X, Ctrl+C, Ctrl+V and Shift+Delete a browser sends
//! the key press and then its own cut, copy or paste, and DeckCraft acts on both: Ctrl+X on a slide took the
//! next slide too, Ctrl+V pasted two. The browser's own event wins, because the clipboard goes with it. The
//! key press counts only when no such event comes (Ctrl+V while the clipboard is empty), so it waits one frame.

use deckcraft_ui_egui::SlideApp;
use egui::{Event, Key};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    Copy,
    Cut,
    Paste,
}

/// What a key press asks for, when the browser sends an event for it as well.
fn asked(e: &Event) -> Option<Ask> {
    let Event::Key { key, pressed: true, modifiers: m, .. } = e else { return None };
    match key {
        Key::C if m.command && !m.shift && !m.alt => Some(Ask::Copy),
        Key::X if m.command && !m.shift && !m.alt => Some(Ask::Cut),
        Key::Delete if m.shift && !m.command && !m.alt => Some(Ask::Cut),
        Key::V if m.command && !m.alt => Some(Ask::Paste),
        _ => None,
    }
}

fn answers(e: &Event, ask: Ask) -> bool {
    match ask {
        Ask::Copy => matches!(e, Event::Copy),
        Ask::Cut => matches!(e, Event::Cut),
        Ask::Paste => matches!(e, Event::Paste(_) | Event::PasteImage(_)),
    }
}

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
        let mut all: Vec<(bool, Event)> = self.held.drain(..).map(|e| (true, e)).collect();
        all.extend(events.drain(..).map(|e| (false, e)));
        // Ctrl+Shift+V of our own text: only the key knows that it goes in without its look.
        let without_look = all.iter().any(|(_, e)| matches!(e, Event::Key { key: Key::V, modifiers, .. } if modifiers.shift) && asked(e).is_some());
        if without_look && let Some(own) = own {
            all.retain(|(_, e)| !matches!(e, Event::Paste(t) if t == own));
        }
        for ask in [Ask::Copy, Ask::Cut, Ask::Paste] {
            if all.iter().any(|(_, e)| answers(e, ask)) {
                all.retain(|(_, e)| asked(e) != Some(ask));
            }
        }
        if let Some(at) = all.iter().position(|(waited, e)| !waited && asked(e).is_some()) {
            self.held = all.split_off(at).into_iter().map(|(_, e)| e).collect();
        }
        events.extend(all.into_iter().map(|(_, e)| e));
        !self.held.is_empty()
    }
}
