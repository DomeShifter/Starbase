//! Who gets the keyboard each frame: one place instead of a fix per widget (review item 5).
//!
//! GridCraft's grid takes every key when no text box has the keyboard. Our dialogs are drawn
//! after the grid (they sit on top of it), so without this a dialog with only buttons and
//! drop-downs (Settings, the merge warning, "Open link?") let typing, Delete or Enter edit the
//! cells behind it. egui's Modal stops clicks reaching the grid, but not keys.
//!
//! The rules, in order, decided just before the grid draws:
//! 1. A one-line box let go of the keyboard this frame (Enter or Tab in a panel, menu or the
//!    toolbar): the key was the box's, so the grid doesn't see this frame's keys (to-do row 57).
//! 2. A house dialog was showing last frame: the keys are held back while the grid draws and
//!    handed on to the dialogs drawn after it. If no dialog was drawn after all (it closed just
//!    before the key came), the held keys are replayed to the grid on the next frame, so a key
//!    typed right after closing a dialog is never lost.
//! 3. A menu of ours was drawn before the grid in this frame (the menu bar, the toolbar, the sheet
//!    tabs): the keys are held back too, but never replayed: a letter or Delete over an open menu is
//!    for no cell, nor is the Escape that closes it. Not while a text box has the keyboard: an open
//!    cell keeps its letters, and the grid takes none then anyway.
//! 4. Keys after the one that closed a menu or Share, in the same frame (somebody fast), are for the
//!    cells: they are replayed on the next frame. What came before it stays with what was open.
//!    A cell that was open under a menu has the keyboard again ([`Router::cell_again`]).
//! 5. Otherwise the grid gets the keys as usual.
//!
//! Every house dialog marks itself with [`note_modal`] (house::dialog does it), so a new dialog
//! is covered without being listed anywhere. Menus do so with [`note_menu`] (house::menu does it).

use egui::{Context, Event, Id, Key, RawInput};

const MODAL_FRAME: &str = "starsheets_input_modal_frame";
const MENU_FRAME: &str = "starsheets_input_menu_frame";
const CLOSED_FRAME: &str = "starsheets_input_closed_frame";

/// Marks that a modal dialog is showing in this frame (called by house::dialog).
pub fn note_modal(ctx: &Context) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(Id::unique(MODAL_FRAME), frame));
}

/// Marks that an open menu is drawn in this frame (called by house::menu).
pub fn note_menu(ctx: &Context) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(Id::unique(MENU_FRAME), frame));
}

/// Draws a menu that stays open while the cells are typed in (the borders): it takes no keys.
pub fn not_a_menu<R>(ctx: &Context, draw: impl FnOnce() -> R) -> R {
    let id = Id::unique(MENU_FRAME);
    let before = ctx.data(|d| d.get_temp::<u64>(id));
    let r = draw();
    ctx.data_mut(|d| match before {
        Some(frame) => {
            d.insert_temp(id, frame);
        }
        None => d.remove::<u64>(id),
    });
    r
}

/// Marks that the dialog drawn in this frame closed in it (rule 4).
#[cfg(any(test, target_arch = "wasm32"))]
pub fn note_closed(ctx: &Context) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(Id::unique(CLOSED_FRAME), frame));
}

/// What came after the key that closed a menu or dialog: the first Escape, else the first Enter or
/// Space (a pick; Space brings its own text along). Nothing if no such key is there.
fn after_closing(mut keys: Vec<Event>) -> Vec<Event> {
    let first = |which: &[Key]| keys.iter().position(|e| matches!(e, Event::Key { key, pressed: true, .. } if which.contains(key)));
    let Some(at) = first(&[Key::Escape]).or_else(|| first(&[Key::Enter, Key::Space])) else { return Vec::new() };
    let space = matches!(keys[at], Event::Key { key: Key::Space, .. }) && matches!(keys.get(at + 1), Some(Event::Text(t)) if t == " ");
    keys.split_off(at + 1 + usize::from(space))
}

/// Whether a house dialog showed in this frame or the last (cards hide behind no dialog).
pub fn modal_showing(ctx: &Context) -> bool {
    modal_frame(ctx).is_some_and(|f| f + 1 >= ctx.cumulative_frame_nr())
}

/// Whether one showed in this frame: asked at the end of it.
#[cfg(target_arch = "wasm32")]
pub fn modal_now(ctx: &Context) -> bool {
    modal_frame(ctx) == Some(ctx.cumulative_frame_nr())
}

/// The last frame a modal dialog was shown in.
fn modal_frame(ctx: &Context) -> Option<u64> {
    ctx.data(|d| d.get_temp::<u64>(Id::unique(MODAL_FRAME)))
}

/// Keyboard events: the ones the grid would act on.
pub fn is_key(e: &Event) -> bool {
    matches!(e, Event::Key { .. } | Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_))
}

#[derive(Default)]
pub struct Router {
    /// Keys kept from the grid this frame (rules 2 and 3).
    held: Vec<Event>,
    /// They were an open menu's (rule 3): the grid doesn't get them later either.
    for_menu: bool,
    /// A menu closed in this frame.
    menu_closed: bool,
    /// Keys to give the grid next frame: held for a dialog or menu that turned out to be closed.
    replay: Vec<Event>,
}

impl Router {
    /// Puts last frame's unused held keys back at the front of this frame's input.
    pub fn raw_input(&mut self, raw: &mut RawInput) {
        if !self.replay.is_empty() {
            let mut events = std::mem::take(&mut self.replay);
            events.append(&mut raw.events);
            raw.events = events;
        }
    }

    /// Just before the grid draws: rules 1 to 4. `focus_at_start` is which widget had the
    /// keyboard as the frame began.
    pub fn before_grid(&mut self, ctx: &Context, focus_at_start: Option<Id>) {
        self.held.clear();
        self.for_menu = false;
        self.menu_closed = false;
        if focus_at_start.is_some() && ctx.memory(|m| m.focused()).is_none() {
            ctx.input_mut(|i| i.events.retain(|e| !is_key(e)));
            return;
        }
        let frame = ctx.cumulative_frame_nr();
        let dialog = modal_frame(ctx).is_some_and(|f| f + 1 >= frame);
        self.for_menu = !dialog && !ctx.text_edit_focused() && ctx.data(|d| d.get_temp::<u64>(Id::unique(MENU_FRAME))) == Some(frame);
        if dialog || self.for_menu {
            ctx.input_mut(|i| {
                let (keys, rest): (Vec<Event>, Vec<Event>) = std::mem::take(&mut i.events).into_iter().partition(is_key);
                i.events = rest;
                self.held = keys;
            });
        }
        // Rule 4, a menu: it was drawn just now, so it has closed already.
        self.menu_closed = self.for_menu && !egui::Popup::is_any_open(ctx);
        if self.menu_closed {
            // The row picked with Enter has gone, but would keep the keyboard for a frame more.
            if let Some(row) = focus_at_start {
                ctx.memory_mut(|m| m.surrender_focus(row));
            }
            self.replay_after_closing(ctx);
        }
    }

    /// After [`Self::before_grid`]: the click on the menu took the keyboard from the open cell, so
    /// it gets it back once the menu is closed, unless the row picked gave it to something else.
    pub fn cell_again(&self, ctx: &Context, app: &mut gridcraft_ui_egui::SheetApp) {
        if self.menu_closed
            && ctx.memory(|m| m.focused()).is_none()
            && let Some(cell) = app.editor.as_mut()
        {
            cell.request_focus = true;
            cell.keep_selection = true;
        }
    }

    fn replay_after_closing(&mut self, ctx: &Context) {
        // Added, not set: a frame drawn a second time has no keys of its own.
        self.replay.extend(after_closing(std::mem::take(&mut self.held)));
        if !self.replay.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Right after the grid: the held keys go back for the dialogs drawn next.
    pub fn after_grid(&mut self, ctx: &Context) {
        if !self.held.is_empty() {
            let held = self.held.clone();
            ctx.input_mut(|i| i.events.extend(held));
        }
    }

    /// At the end of the frame: held keys that no dialog was there to take go to the grid next
    /// frame; of a dialog that closed in this one, those after the key that closed it (rule 4).
    pub fn end_frame(&mut self, ctx: &Context) {
        if self.held.is_empty() {
            return;
        }
        let now = Some(ctx.cumulative_frame_nr());
        let shown_now = modal_frame(ctx) == now;
        if shown_now && ctx.data(|d| d.get_temp::<u64>(Id::unique(CLOSED_FRAME))) == now {
            return self.replay_after_closing(ctx);
        }
        let held = std::mem::take(&mut self.held);
        if !shown_now && !self.for_menu {
            self.replay = held;
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> RawInput {
        RawInput { events: vec![Event::Text(text.into())], ..Default::default() }
    }

    /// One frame: the "grid" collects the text it sees, then a dialog (when `dialog`) draws.
    fn frame(ctx: &Context, router: &mut Router, mut raw: RawInput, dialog: bool) -> (String, String) {
        router.raw_input(&mut raw);
        let (mut grid, mut after) = (String::new(), String::new());
        let mut out = ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            router.before_grid(&ctx, None);
            ctx.input(|i| {
                i.events.iter().for_each(|e| {
                    if let Event::Text(t) = e {
                        grid.push_str(t)
                    }
                })
            });
            router.after_grid(&ctx);
            if dialog {
                note_modal(&ctx);
                ctx.input(|i| {
                    i.events.iter().for_each(|e| {
                        if let Event::Text(t) = e {
                            after.push_str(t)
                        }
                    })
                });
            }
            router.end_frame(&ctx);
        });
        // The test has no painter: drop the frame's texture changes on purpose.
        out.textures_delta.clear();
        (grid, after)
    }

    #[test]
    fn keys_go_to_an_open_dialog_not_the_grid() {
        let ctx = Context::default();
        let mut r = Router::default();
        assert_eq!(frame(&ctx, &mut r, typed("a"), false).0, "a", "no dialog: the grid types");
        frame(&ctx, &mut r, RawInput::default(), true);
        assert_eq!(frame(&ctx, &mut r, typed("b"), true), (String::new(), "b".into()), "dialog open: it gets the key");
    }

    #[test]
    fn a_key_right_after_a_dialog_closes_reaches_the_grid() {
        let ctx = Context::default();
        let mut r = Router::default();
        frame(&ctx, &mut r, RawInput::default(), true);
        // The dialog closed without drawing again; the key waits one frame, then the grid has it.
        assert_eq!(frame(&ctx, &mut r, typed("c"), false).0, "");
        assert_eq!(frame(&ctx, &mut r, RawInput::default(), false).0, "c");
    }

    /// Rule 3: what is drawn after the grid still gets the key, the grid neither now nor later.
    #[test]
    fn a_key_over_an_open_menu_never_reaches_the_grid() {
        let ctx = Context::default();
        let mut r = Router::default();
        let menu = |ctx: &Context, r: &mut Router, raw: RawInput| {
            let (mut grid, mut after) = (0, 0);
            let mut out = ctx.run_ui(raw, |ui| {
                note_menu(ui.ctx());
                egui::Popup::open_id(ui.ctx(), Id::unique("a menu"));
                r.before_grid(ui.ctx(), None);
                grid += ui.input(|i| i.events.len());
                r.after_grid(ui.ctx());
                after += ui.input(|i| i.events.len());
                r.end_frame(ui.ctx());
            });
            out.textures_delta.clear();
            (grid, after)
        };
        assert_eq!(menu(&ctx, &mut r, typed("q")), (0, 1));
        assert_eq!(frame(&ctx, &mut r, RawInput::default(), false).0, "");
        assert_eq!(frame(&ctx, &mut r, typed("c"), false).0, "c");
    }

    fn key(key: Key) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
    }

    fn text(t: &str) -> Event {
        Event::Text(t.into())
    }

    /// Rule 4: the rest of the frame, in order, once.
    #[test]
    fn what_comes_after_the_key_that_closes_is_kept() {
        let rest = || vec![text("x"), key(Key::Delete), text("y")];
        let after = |closing: Vec<Event>| after_closing([vec![text("a")], closing, rest()].concat());
        assert_eq!(after(vec![key(Key::Escape)]), rest());
        assert_eq!(after(vec![key(Key::Enter)]), rest());
        assert_eq!(after(vec![key(Key::Space), text(" ")]), rest(), "Space's own text stays with it");
        assert_eq!(after(vec![key(Key::Enter), key(Key::Escape)]), rest(), "Escape is the one that closes");
        assert_eq!(after(vec![]), vec![], "closed by something else");
    }

    /// Rule 4 for a dialog (Share): typed in the frame of its Escape.
    #[test]
    fn keys_in_the_frame_a_dialog_closes_reach_the_grid_once() {
        for closes in [true, false] {
            let ctx = Context::default();
            let mut r = Router::default();
            let mut dialog = |raw: RawInput, closes: bool| {
                let mut out = ctx.run_ui(raw, |ui| {
                    r.before_grid(ui.ctx(), None);
                    r.after_grid(ui.ctx());
                    note_modal(ui.ctx());
                    if closes {
                        note_closed(ui.ctx());
                    }
                    r.end_frame(ui.ctx());
                });
                out.textures_delta.clear();
            };
            dialog(RawInput::default(), false);
            dialog(RawInput { events: vec![text("a"), key(Key::Escape), text("1"), text("2")], ..Default::default() }, closes);
            // The mark of the dialog is a frame old now: held once more, then the grid has them.
            let seen: Vec<String> = [typed("3"), RawInput::default(), RawInput::default()].map(|raw| frame(&ctx, &mut r, raw, false).0).into();
            assert_eq!(seen.concat(), if closes { "123" } else { "3" }, "{seen:?}");
        }
    }

    /// An open cell (a text box with the keyboard) keeps its letters while a menu is open.
    #[test]
    fn a_text_box_keeps_its_keys_while_a_menu_is_open() {
        let ctx = Context::default();
        let mut r = Router::default();
        let mut text = String::new();
        let mut cell = |raw: RawInput| {
            let mut seen = 0;
            let mut out = ctx.run_ui(raw, |ui| {
                crate::house::text_box(ui, "cell", &mut starbase_design::half_written::WindowField(&mut text), "").request_focus();
                note_menu(ui.ctx());
                r.before_grid(ui.ctx(), None);
                seen += ui.input(|i| i.events.len());
                r.after_grid(ui.ctx());
                r.end_frame(ui.ctx());
            });
            out.textures_delta.clear();
            seen
        };
        cell(RawInput::default());
        cell(RawInput::default());
        assert_eq!(cell(typed("q")), 1);
    }
}
