//! Card 570: the photo grid's keys, in the order they were pressed.
//!
//! Everything pressed since the last drawing arrives together. The keys pressed before a click act before
//! anything of this frame is drawn ([`PhotoMode::keys_first`]): the page is then still as it was when they
//! were pressed (who had the caret, which window was open, what was ticked). A click acts while the page is
//! drawn, so what was pressed after it waits for the next frame, when what the click did is there to see.

use egui::{Event, Key, Modifiers, PointerButton};

use super::pick::Act;
use super::{Out, PhotoMode, typing};
use crate::store::Backend;

#[derive(Default)]
pub(in crate::home) struct GridKeys {
    /// The last frame (`PhotoMode::frame`) the grid was drawn in; None: never.
    drawn: Option<u64>,
    /// Space or Enter clicks this frame on what has the focus.
    space: bool,
    /// Pressed after a click, for the next frame.
    later: Vec<Event>,
    /// The picture the mouse button went down on, and where it was then.
    pub(super) down: Option<(String, egui::Rect)>,
}

/// What a key does in the grid.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    Clear,
    All,
    Delete,
    /// Out of the open album; in a folder or view without one as Delete.
    Remove,
    Copy,
    Paste,
    Undo,
    /// The grid's key, but nothing to do: Ctrl+X, a Delete held down.
    Nothing,
}

/// What `key` does in the grid; None: not one of its keys.
fn grid_key(m: Modifiers, key: Key, repeat: bool) -> Option<Does> {
    let (command, plain) = (m.matches_logically(Modifiers::COMMAND), m.matches_logically(Modifiers::NONE));
    let does = match key {
        Key::Escape if plain => Does::Clear,
        Key::A if command => Does::All,
        Key::Delete if plain && m.shift => Does::Remove,
        Key::Delete if plain => Does::Delete,
        Key::C if command && !m.alt => Does::Copy,
        Key::X if command && !m.alt => Does::Nothing,
        Key::V if command && !m.alt => Does::Paste,
        Key::Z if command => Does::Undo,
        _ => return None,
    };
    Some(if repeat && !matches!(does, Does::Clear | Does::All) { Does::Nothing } else { does })
}

/// The key pressed by `e`.
fn pressed(e: &Event) -> Option<(Modifiers, Key, bool)> {
    match e {
        Event::Key { key, modifiers, pressed: true, repeat, .. } => Some((*modifiers, *key, *repeat)),
        _ => None,
    }
}

fn is_grid_key(e: &Event) -> bool {
    pressed(e).is_some_and(|(m, k, r)| grid_key(m, k, r).is_some())
}

/// Alt+/ and Ctrl+/ open the command search: what is pressed after them is for its box.
fn opens_search(e: &Event) -> bool {
    use starbase_cmdsearch::{SEARCH_KEYS, SHORTCUT_KEYS};
    pressed(e).is_some_and(|(m, k, _)| [SEARCH_KEYS, SHORTCUT_KEYS].iter().any(|s| s.logical_key == k && m.matches_logically(s.modifiers)))
}

/// Space and Enter click on what has the focus.
fn is_space(e: &Event) -> bool {
    pressed(e).is_some_and(|(_, k, _)| matches!(k, Key::Space | Key::Enter))
}

/// The browser's own copy, cut and paste for the same keys: dropped, or Drive would act too (`clip_keys`).
fn is_clip(e: &Event) -> bool {
    matches!(e, Event::Copy | Event::Cut | Event::Paste(_))
}

/// Copy and Cut: the words' own when words are marked in a window or a panel (card 578, as in `clip_keys`).
fn is_copy(e: &Event) -> bool {
    matches!(e, Event::Copy | Event::Cut) || pressed(e).is_some_and(|(m, k, r)| matches!(k, Key::C | Key::X) && grid_key(m, k, r).is_some())
}

/// A mouse button came up: a click.
fn is_click(e: &Event) -> bool {
    matches!(e, Event::PointerButton { pressed: false, .. })
}

impl PhotoMode {
    /// Before anything of this frame is drawn: the grid's keys pressed before the first click, one after the
    /// other, each on what is ticked at that moment. Those left over from the last frame come first. True
    /// when there were any (what they ask for is in `out`).
    pub(in crate::home) fn keys_first(&mut self, ctx: &egui::Context, store: &Backend) -> bool {
        let mut events = std::mem::take(&mut self.grid_keys.later);
        self.grid_keys.space = false;
        // Asked every frame, so that it knows who had the caret when the last one ended.
        let caret = starbase_design::typing::is_typing(ctx);
        // The grid was on the screen when they were pressed.
        let shown = self.grid_keys.drawn.is_some_and(|f| f + 1 >= self.frame);
        if !shown || caret || !self.grid_free(ctx) {
            return false;
        }
        events.append(&mut ctx.input_mut(|i| std::mem::take(&mut i.events)));
        let focus = ctx.memory(|m| m.focused()).is_some();
        let menu = egui::Popup::is_any_open(ctx);
        let words = starbase_design::ui::words_selected(ctx);
        // `moved`: an arrow takes the focus along at the end of this frame. `hold`: Space after it is for there.
        let (mut clicked, mut moved, mut hold, mut ran) = (false, false, false, false);
        let mut keep = Vec::new();
        for e in events {
            let key = pressed(&e);
            if is_click(&e) || opens_search(&e) {
                clicked = true;
            } else if words && is_copy(&e) {
                // Stays where it is, for the words.
            } else if focus && is_space(&e) {
                hold |= moved && !clicked;
                if hold {
                    self.grid_keys.later.push(e);
                    continue;
                }
                clicked = true;
                self.grid_keys.space = true;
            } else if hold && (is_grid_key(&e) || is_clip(&e)) {
                if is_grid_key(&e) {
                    self.grid_keys.later.push(e);
                }
                continue;
            } else if !clicked && is_clip(&e) {
                continue;
            } else if !clicked && let Some(does) = key.and_then(|(m, k, r)| grid_key(m, k, r)) {
                // Escape is for the menu that is open; with nothing ticked it isn't the grid's.
                let mine = does != Does::Clear || (!menu && (!self.alb.selected.is_empty() || self.selecting_all()));
                if mine {
                    self.grid_does(ctx, store, does);
                    ran = true;
                    continue;
                }
            } else if key.is_some_and(|(_, k, _)| matches!(k, Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::Tab)) {
                moved = true;
            }
            keep.push(e);
        }
        ctx.input_mut(|i| i.events = keep);
        if !self.grid_keys.later.is_empty() {
            ctx.request_repaint();
        }
        ran
    }

    /// The grid was drawn, and the frame's click has acted: the keys pressed after it wait for the next frame.
    /// When the click opened something or went into a text box they stay where they are, for that.
    pub(super) fn keys_after(&mut self, ctx: &egui::Context) {
        self.grid_keys.drawn = Some(self.frame);
        self.keys_free = self.grid_free(ctx) && !typing(ctx);
        if !self.keys_free {
            return;
        }
        let space = self.grid_keys.space;
        let words = starbase_design::ui::words_selected(ctx);
        let (mut clicked, mut menu) = (false, false);
        let later = &mut self.grid_keys.later;
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                if is_click(e) || (space && is_space(e)) {
                    clicked = true;
                    menu |= matches!(e, Event::PointerButton { button: PointerButton::Secondary, .. });
                    return true;
                }
                // Escape behind a right-click is for the menu it opened.
                // Copy is for the words that are marked.
                if !clicked || (words && is_copy(e)) || (menu && pressed(e).is_some_and(|k| k.1 == Key::Escape)) {
                    return true;
                }
                if is_grid_key(e) {
                    later.push(e.clone());
                }
                !is_grid_key(e) && !is_clip(e)
            });
        });
        if !later.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Nothing lies over the grid: no opened picture, no window (Share, a question, Move to Locked: card 612).
    /// Who has the caret is asked beside it.
    fn grid_free(&self, ctx: &egui::Context) -> bool {
        self.viewer.is_none()
            && ctx.memory(|m| m.top_modal_layer()).is_none()
            && !self.alb.share.is_open()
            && self.pick.dialog.is_none()
            && self.pick.picker.is_none()
            && self.lk.ask.is_none()
    }

    fn grid_does(&mut self, ctx: &egui::Context, store: &Backend, does: Does) {
        match does {
            Does::Clear => self.clear_selection(),
            Does::All => self.select_all(),
            Does::Remove if self.open_album().is_some() => self.act(ctx, store, Act::Remove, self.selection(), None),
            Does::Delete | Does::Remove => self.act(ctx, store, Act::Delete, self.selection(), None),
            Does::Copy => self.act(ctx, store, Act::Copy, self.selection(), None),
            // These pages are no folder: there is nowhere to paste (card 586).
            Does::Paste if self.shared_page().is_some() => {}
            Does::Paste => {
                self.paste_keys += 1;
                self.out.push(Out::Paste(true));
            }
            Does::Undo => self.out.push(Out::Undo(None)),
            Does::Nothing => {}
        }
    }
}

/// A click (or Space) has just opened a picture: the keys pressed before it were not for that picture.
pub(super) fn drop_keys_before_opening(ctx: &egui::Context) {
    ctx.input_mut(|i| {
        let opener = i.events.iter().rposition(is_click).or_else(|| i.events.iter().rposition(is_space));
        let mut n = 0;
        i.events.retain(|e| {
            n += 1;
            opener.is_none_or(|o| n - 1 > o) || pressed(e).is_none()
        });
    });
}
