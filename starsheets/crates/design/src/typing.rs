//! One shared answer to "is the person typing?" for every Escape key (card 167).
//!
//! egui lets go of the keyboard focus as the pass that carries Escape BEGINS (Memory::begin_pass),
//! before any widget runs, so "is a text box focused now?" is already false in the very frame the
//! Escape arrives: a panel then took the Escape and closed (found in Photos Info). The app calls
//! [`remember`] from its raw-input hook, which runs before that pass and still sees the focus.
//! Every Escape that closes, cancels or dismisses something asks [`escape`] / [`consume_escape`]
//! instead of reading the key itself: in a text box Escape only leaves the box.

use std::borrow::Borrow;

use egui::{Context, Id, Key, Modifiers};

fn flag() -> Id {
    Id::unique("starbase_typing_last_pass")
}

/// Call once per frame BEFORE egui starts the pass (the app's raw-input hook).
pub fn remember(ctx: &Context) {
    let now = ctx.text_edit_focused();
    ctx.data_mut(|d| d.insert_temp(flag(), now));
}

/// True while a text box has the keyboard, including the frame Escape (or Tab) took the focus away.
pub fn is_typing(ctx: &Context) -> bool {
    ctx.text_edit_focused() || ctx.data(|d| d.get_temp::<bool>(flag())).unwrap_or(false)
}

/// Escape was pressed and nobody is typing: the one test for "close the panel".
pub fn escape(ctx: impl Borrow<Context>) -> bool {
    let ctx: &Context = ctx.borrow();
    !is_typing(ctx) && ctx.input(|i| i.key_pressed(Key::Escape))
}

/// Like [`escape`] but takes the key so nothing else reacts to it. In a text box the key is left alone.
pub fn consume_escape(ctx: impl Borrow<Context>) -> bool {
    let ctx: &Context = ctx.borrow();
    !is_typing(ctx) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &Context, raw: egui::RawInput, mut f: impl FnMut(&mut egui::Ui)) {
        let mut out = ctx.run_ui(raw, &mut f);
        out.textures_delta.clear();
    }

    fn press(ctx: &Context) -> bool {
        let mut raw = egui::RawInput::default();
        raw.events.push(egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
        remember(ctx);
        let mut got = false;
        frame(ctx, raw, |ui| got = escape(ui.ctx()));
        got
    }

    #[test]
    fn escape_alone_counts() {
        let ctx = Context::default();
        frame(&ctx, Default::default(), |_| {});
        assert!(press(&ctx));
    }

    #[test]
    fn escape_in_a_text_box_does_not() {
        let ctx = Context::default();
        let mut text = String::new();
        let id = Id::unique("box");
        frame(&ctx, Default::default(), |ui| {
            ui.add(egui::TextEdit::singleline(&mut text).id(id));
        });
        ctx.memory_mut(|m| m.request_focus(id));
        frame(&ctx, Default::default(), |ui| {
            ui.add(egui::TextEdit::singleline(&mut text).id(id));
        });
        assert!(ctx.text_edit_focused(), "box has the focus");
        assert!(!press(&ctx), "Escape inside the box is not a close");
        // the next, quiet frame: focus is gone, typing is over
        remember(&ctx);
        frame(&ctx, Default::default(), |_| {});
        assert!(!is_typing(&ctx));
        assert!(press(&ctx), "a second Escape now closes");
    }
}
