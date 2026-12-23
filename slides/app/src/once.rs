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

/// When DeckCraft's own copy goes in, which only the key press brings, and not what the browser hands over.
#[derive(Default)]
pub struct Own {
    /// The text copied last: Ctrl+Shift+V of it goes in without its look.
    text: Option<String>,
    /// The copy never reached the computer's clipboard (plain http), which still holds something older.
    only_here: bool,
}

impl Own {
    /// `only_here`: this page copied last, and could not put it on the computer's clipboard.
    pub fn of(ctx: &egui::Context, app: &SlideApp, only_here: bool) -> Self {
        // In a box of a dialog the browser's paste is the only one.
        if ctx.memory(|m| m.focused().is_some()) {
            return Self::default();
        }
        Self { text: Some(app.session.clipboard.plain.clone()).filter(|t| !t.is_empty()), only_here }
    }

    fn wins(&self, e: &Event) -> bool {
        let Event::Key { modifiers, .. } = e else { return false };
        asked(e) == Some(Ask::Paste) && (self.only_here || modifiers.shift)
    }
}

/// A key press that waits for the browser's event, with everything that came after it.
#[derive(Default)]
pub struct Once {
    held: Vec<Event>,
}

impl Once {
    /// Call with every frame's events, before anything else sees them. While a key press waits it asks for the
    /// next frame. Copy and Cut never wait: the browser takes the text for the clipboard only in that frame.
    pub fn frame(&mut self, ctx: &egui::Context, events: &mut Vec<Event>, own: &Own) {
        let mut all: Vec<(bool, Event)> = self.held.drain(..).map(|e| (true, e)).collect();
        all.extend(events.drain(..).map(|e| (false, e)));
        if all.iter().any(|(_, e)| own.wins(e)) {
            all.retain(|(_, e)| !matches!(e, Event::Paste(t) if own.only_here || own.text.as_ref() == Some(t)));
        }
        for ask in [Ask::Copy, Ask::Cut, Ask::Paste] {
            if all.iter().any(|(_, e)| answers(e, ask)) {
                all.retain(|(_, e)| asked(e) != Some(ask));
            }
        }
        let must_go = all.iter().any(|(_, e)| matches!(e, Event::Copy | Event::Cut));
        if !must_go && let Some(at) = all.iter().position(|(waited, e)| !waited && asked(e).is_some()) {
            self.held = all.split_off(at).into_iter().map(|(_, e)| e).collect();
            ctx.request_repaint();
        }
        events.extend(all.into_iter().map(|(_, e)| e));
    }
}
