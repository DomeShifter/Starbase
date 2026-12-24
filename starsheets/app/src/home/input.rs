//! The home screen's dragging, mouse back/forward buttons and keyboard shortcuts.

use super::*;

impl Home {
    /// Dragging: a label follows the pointer; letting go over a folder (card, tree row or path)
    /// moves there.
    pub(super) fn drag_ui(&mut self, ctx: &egui::Context) {
        let target = ctx.data_mut(|m| m.remove_temp::<String>(egui::Id::unique("home_drop")));
        let Some(items) = self.dragging.clone() else { return };
        if let Some(pos) = ctx.pointer_latest_pos() {
            let label = if items.len() == 1 { self.label_of(&items[0]) } else { format!("{} items", items.len()) };
            egui::Area::new(egui::Id::unique("home_drag")).fixed_pos(pos + vec2(14.0, 10.0)).order(egui::Order::Tooltip).interactable(false).show(
                ctx,
                |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(label);
                    });
                },
            );
        }
        if ctx.input(|i| i.pointer.any_released()) {
            self.dragging = None;
            if let Some(to) = target {
                self.send_to(ctx, items, to, true);
            }
        }
    }

    /// The mouse's back and forward buttons go Back and Forward through the places you visited
    /// (not Up: Up is the parent folder, Back is where you came from), instead of the browser
    /// leaving the page: index.html stops the browser's own handling while the home screen is up
    /// (`__ssHomeActive`) and counts the presses (`__ssHomeUp` = back, `__ssHomeFwd`);
    /// `__ssAtTop` (nothing to go back to) lets the browser's back button leave.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn mouse_buttons(&mut self, _ctx: &egui::Context) {
        let Some(w) = web_sys::window() else { return };
        let get = |k: &str| js_sys::Reflect::get(&w, &k.into()).ok().and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
        let set = |k: &str, v: wasm_bindgen::JsValue| {
            let _ = js_sys::Reflect::set(&w, &k.into(), &v);
        };
        set("__ssHomeActive", true.into());
        let (up, fwd) = (get("__ssHomeUp"), get("__ssHomeFwd"));
        if up > 0 {
            set("__ssHomeUp", 0.into());
            for _ in 0..up {
                self.go_back();
            }
        }
        if fwd > 0 {
            set("__ssHomeFwd", 0.into());
            for _ in 0..fwd {
                self.go_forward();
            }
        }
        set("__ssAtTop", self.back.is_empty().into());
    }

    /// A browser that still went back (the history fallback in index.html) gives no input event,
    /// so the home screen looks once a second; a real button press wakes it at once.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn keep_listening(ctx: &egui::Context) {
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    /// The desktop app gets the mouse's back and forward buttons as input events.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn mouse_buttons(&mut self, ctx: &egui::Context) {
        let (back, fwd) =
            ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Extra1), i.pointer.button_pressed(egui::PointerButton::Extra2)));
        if back {
            self.go_back();
        }
        if fwd {
            self.go_forward();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn keep_listening(_ctx: &egui::Context) {}

    /// Card 446: other words in the search box, another list: what it doesn't show is no longer
    /// selected, so a key (Delete) never takes a file that is not on the screen.
    fn let_go_of_unseen(&mut self) {
        if self.finder.selected_for == self.finder.search {
            return;
        }
        self.finder.selected_for = self.finder.search.clone();
        if !self.selected.is_empty() {
            let shown = self.order();
            self.selected.retain(|i| shown.contains(i));
        }
    }

    pub(super) fn keys(&mut self, ctx: &egui::Context) {
        self.mouse_buttons(ctx);
        Self::keep_listening(ctx);
        self.let_go_of_unseen();
        if self.renaming.is_some()
            || ctx.memory(|m| m.focused()).is_some()
            || self.moves.pending_move.is_some()
            || self.moves.drive_move.as_ref().is_some_and(|d| d.ready())
            || self.moves.move_to.is_some()
            || self.details.is_some()
            // Any other window over the page (Share, Settings, a question) has the keys, not what is behind it.
            || ctx.memory(|m| m.top_modal_layer()).is_some()
        {
            return;
        }
        // Card 612: in Photos Drive's list is behind the page, never on it. Its keys do nothing there (the photo grid
        // has its own, photos.rs), only Undo goes on: it is for the whole app.
        let drive_shown = self.photo_folder().is_none();
        if drive_shown {
            let words = starbase_design::ui::words_selected(ctx);
            let (copy, cut, paste) = ctx.input_mut(|i| clip_keys(i, words));
            if (copy || cut) && !self.selected.is_empty() {
                self.set_clipboard(ctx, self.selected.clone(), cut);
            }
            if paste && self.view_only_here() {
                self.error = Some(super::VIEW_ONLY.into());
            } else if paste && let Some(h) = self.here() {
                self.paste_into(ctx, h);
            }
        }
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Key { key, pressed: true, repeat, modifiers, .. } = ev {
                match key {
                    _ if !drive_shown && !(key == Key::Z && modifiers.command) => {}
                    Key::Enter if self.selected.len() == 1 => {
                        let item = self.selected[0].clone();
                        self.activate(ctx, &item);
                    }
                    Key::F2 if self.selected.len() == 1 => {
                        let item = self.selected[0].clone();
                        if super::may_edit(self.role_of(&item)) {
                            self.start_rename(&item);
                        }
                    }
                    Key::Delete if !self.selected.is_empty() => {
                        let items = std::mem::take(&mut self.selected);
                        self.delete(ctx, items);
                    }
                    Key::Backspace => self.go_up(),
                    Key::A if modifiers.command => self.selected = self.order().to_vec(),
                    // Undo the last move, rename, New folder or Move to bin. Not while typing:
                    // a focused text box (rename, search) returned above and keeps its own undo.
                    // One undo per press: holding Ctrl+Z doesn't run through the whole list.
                    Key::Z if modifiers.command && !modifiers.shift && !repeat => self.undo(ctx),
                    _ => {}
                }
            }
        }
    }
}

/// Ctrl/⌘ + C, X, V pressed this frame: (copy, cut, paste) of Starbase's own file clipboard.
/// Read from the KEYS, not the browser's copy/paste events: Firefox fires no "paste" event on a page
/// with nothing editable focused, and eframe sends none when the computer's clipboard holds no text,
/// so a file copied inside Starbase never pasted (card #36). The browser's clipboard events for the
/// same keys are dropped here, so nothing acts twice. Words selected in a window or a panel on top
/// (`words`) come first: then Copy and Cut are theirs, and no file is copied or cut.
pub(super) fn clip_keys(i: &mut egui::InputState, words: bool) -> (bool, bool, bool) {
    let mut out = (false, false, false);
    for e in &i.events {
        if let egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } = e
            && modifiers.command
            && !modifiers.alt
        {
            match key {
                egui::Key::C => out.0 = !words,
                egui::Key::X => out.1 = !words,
                egui::Key::V => out.2 = true,
                _ => {}
            }
        }
    }
    i.events.retain(|e| match e {
        egui::Event::Copy | egui::Event::Cut => words,
        egui::Event::Paste(_) => false,
        _ => true,
    });
    out
}
