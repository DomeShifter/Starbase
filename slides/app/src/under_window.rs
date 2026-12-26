//! Card 639: while a window of ours lies over the slides, DeckCraft gets no keys and no text. It stops them
//! itself only for its own windows, so Delete under Share threw away the picked shape. The windows are drawn
//! first and have had their keys by then.

use deckcraft_ui_egui::SlideApp;
use egui::{Context, Event, Key, Modifiers};
use starbase_design::ui::is_typing;

use crate::waiting::from_keyboard;

/// What was typed as a window closed. egui tells one frame late that it has gone, so this waits until then:
/// when the window turns out to be there still, it was the window's and is dropped.
#[derive(Default)]
pub struct UnderWindow {
    over: bool,
    /// After an Escape in the frame now drawn, and in the one before it.
    after_esc: [Vec<Event>; 2],
    /// All of the frame before.
    last: Vec<Event>,
}

/// A window of ours, and not one that DeckCraft draws and reads the keys for.
fn covered(app: &SlideApp, ctx: &Context) -> bool {
    app.show.is_none() && ctx.memory(|m| m.top_modal_layer()).is_some_and(|l| l.id != egui::Id::unique("deckcraft-opening"))
}

fn after_esc(events: &[Event]) -> Vec<Event> {
    let esc = |e: &Event| matches!(e, Event::Key { key: Key::Escape, pressed: true, modifiers: Modifiers::NONE, .. });
    let at = events.iter().position(esc).map_or(events.len(), |i| i + 1);
    events[at..].iter().filter(|e| is_typing(e)).cloned().collect()
}

impl UnderWindow {
    /// Before our windows are drawn.
    /// `rest`: nothing may be changed now (a viewer), so our own keys mean nothing.
    pub fn begin(&mut self, app: &SlideApp, ctx: &Context, rest: bool) {
        self.over = covered(app, ctx);
        if self.over {
            let now = ctx.input(|i| after_esc(&i.events));
            let [before, _] = std::mem::replace(&mut self.after_esc, [now, Vec::new()]);
            self.after_esc[1] = before;
            return;
        }
        let [now, mut typed] = std::mem::take(&mut self.after_esc);
        // The last frame was drawn without the window: all of it is the slides'. What came after the Escape in
        // that frame is in it.
        drop(now);
        typed.append(&mut self.last);
        if !typed.is_empty() {
            let words = app.session.active().is_some_and(|d| d.selection.text.is_some());
            if !rest {
                crate::menu_keys::translate(&mut typed, words);
            }
            ctx.input_mut(|i| {
                typed.append(&mut i.events);
                i.events = typed;
            });
        }
    }

    /// After they are drawn, before DeckCraft reads the keys.
    pub fn end(&mut self, app: &SlideApp, ctx: &Context) {
        if self.over {
            // Also a key let go: DeckCraft takes the V of a Ctrl+V for a paste when it saw no press.
            let (keys, rest): (Vec<_>, Vec<_>) = ctx.input_mut(|i| std::mem::take(&mut i.events)).into_iter().partition(from_keyboard);
            ctx.input_mut(|i| i.events = rest);
            self.last = keys;
            if !self.last.is_empty() {
                ctx.request_repaint();
            }
        } else if app.backstage_open() && !ctx.text_edit_focused() {
            // Print and Export hide the slides, but DeckCraft still ran the commands of its Ctrl and Alt keys.
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { pressed: true, modifiers: m, .. } if m.command || m.ctrl || m.alt)));
        }
    }
}
