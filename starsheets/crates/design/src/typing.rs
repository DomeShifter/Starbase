//! "Is the person typing?": the one check every app's Escape key asks first (card 167).
//!
//! Escape in a text box cancels the edit; it must never also close the panel, dialog or window
//! around the box. egui lets go of the focus on Escape (and moves it on Tab) as the pass with the
//! key BEGINS (`Memory::begin_pass`), before any widget runs, so "is a text box focused now?" is
//! already false in the very frame the Escape arrives. That is how Photos Info closed itself, and
//! how the first Escape in a big dialog's field asked "Save changes?" (card 171, PR #412).
//! So this remembers whether a text box still had the keys when the previous pass ENDED.
//!
//! Use [`escape_pressed`] (or [`consume_escape`]) instead of `key_pressed(Key::Escape)` wherever
//! Escape closes something that can hold a text box. The second Escape (nothing being typed any
//! more) then closes it as before.

use std::sync::Arc;

/// Where the end of the previous pass left "a text box had the keys".
fn last_pass_id() -> egui::Id {
    egui::Id::unique("starbase_typing_last_pass")
}

/// Records at the end of every pass of `ctx` whether a text box had the keys; once however often
/// it is called. [`is_typing`] calls it, so an app need not; calling it at start-up as well makes
/// even the very first Escape after start right.
pub fn install(ctx: &egui::Context) {
    let id = egui::Id::unique("starbase_typing_installed");
    if ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, true));
    ctx.on_end_pass(
        "starbase_typing",
        Arc::new(|ui: &mut egui::Ui| {
            let ctx = ui.ctx();
            let now = ctx.text_edit_focused();
            ctx.data_mut(|d| d.insert_temp(last_pass_id(), now));
        }),
    );
}

/// True while the keys belong to a text box: one has the focus now, or had it when the previous
/// pass ended (so the Escape that just took the focus away still counts as typing).
pub fn is_typing(ctx: &egui::Context) -> bool {
    install(ctx);
    ctx.text_edit_focused() || ctx.data(|d| d.get_temp::<bool>(last_pass_id())).unwrap_or(false)
}

/// Escape was pressed this frame and nobody was typing: the panel or dialog may close.
pub fn escape_pressed(ctx: &egui::Context) -> bool {
    !is_typing(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

/// As [`escape_pressed`], and the key is used up so nothing under the panel sees it too.
/// While typing the key is left alone (the text box has already let go of the focus).
pub fn consume_escape(ctx: &egui::Context) -> bool {
    !is_typing(ctx) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

/// Escape for something that sits above the text box that has the focus (a right-click menu): the key
/// is used up even while typing, so the first Escape closes the menu and the box keeps its focus.
pub fn consume_escape_over_text(ctx: &egui::Context) -> bool {
    ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A panel with one text box that closes on [`escape_pressed`].
    fn panel() -> (Harness<'static>, Rc<Cell<bool>>) {
        panel_with(false)
    }

    /// `consume`: close on [`consume_escape`] instead.
    fn panel_with(consume: bool) -> (Harness<'static>, Rc<Cell<bool>>) {
        let open = Rc::new(Cell::new(true));
        let shown = open.clone();
        let mut text = String::from("name");
        let h = Harness::builder().with_accessibility_check(false).with_size(egui::vec2(400.0, 200.0)).build_ui(move |ui| {
            if !shown.get() {
                return;
            }
            ui.add(egui::TextEdit::singleline(&mut text).id_salt("box"));
            ui.label("Panel");
            let esc = if consume { consume_escape(ui.ctx()) } else { escape_pressed(ui.ctx()) };
            if esc {
                shown.set(false);
            }
        });
        (h, open)
    }

    #[test]
    fn escape_in_a_text_box_only_leaves_the_box() {
        let (mut h, open) = panel();
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput).click();
        h.run();
        assert!(h.ctx.text_edit_focused(), "the box has the keys");
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(open.get(), "the first Escape only left the text box");
        assert!(!h.ctx.text_edit_focused(), "the box let go");
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(!open.get(), "the second Escape closed the panel");
    }

    #[test]
    fn escape_with_no_text_box_closes_at_once() {
        let (mut h, open) = panel();
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(!open.get(), "nothing was being typed, so Escape closed the panel");
    }

    #[test]
    fn consume_escape_leaves_the_key_while_typing() {
        let (mut h, open) = panel_with(true);
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput).click();
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(open.get(), "the first Escape only left the text box");
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(!open.get(), "the second Escape was used to close the panel");
    }

    #[test]
    fn consume_escape_over_text_works_while_a_box_has_the_focus() {
        let ctx = egui::Context::default();
        let mut text = String::from("name");
        let key = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let mut got = (false, false);
        // Pass 1 gives the box the focus; pass 2 presses Escape.
        for (n, events) in [vec![], vec![key]].into_iter().enumerate() {
            let input = egui::RawInput { events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = ui.text_edit_singleline(&mut text);
                    if n == 0 {
                        r.request_focus();
                    }
                });
                if n == 1 {
                    got = (is_typing(ctx), consume_escape_over_text(ctx));
                }
            });
        }
        assert!(got.0, "the box had the focus");
        assert!(got.1, "Escape was still used up for the menu");
    }
}
