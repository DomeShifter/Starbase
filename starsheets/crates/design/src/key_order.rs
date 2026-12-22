//! Keys are taken in the order they were pressed, however many arrive in one drawn frame (card 430).
//!
//! The browser hands egui its keys in the right order, but a widget looks for Enter, Tab, Escape or an
//! arrow anywhere among the frame's keys, not at its place between the letters. So when "11 Enter 22"
//! arrives within one frame (fast typing, or a page that draws slowly) the box takes all four digits and
//! then the Enter: "22" lands in the cell above, or is lost with the box that closed.
//!
//! [`step`] runs before each frame, on the browser's raw input. A key that ends or moves what is being
//! typed is the last one of its frame, and so is a mouse button; what came after it waits for the next
//! frame, ahead of the new events. Nothing is dropped and nothing changes places.

use egui::{Context, Event, Id, Key, Modifiers, RawInput, ViewportId};

/// Who has the keys as the frame begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Something that takes its keys one by one, in order: a page of Docs, a slide, a file list.
    Page,
    /// A text box.
    Box,
    /// Sheets' grid with no cell being typed in.
    Grid,
    /// A cell being typed in, in the grid or the formula bar. `arrows`: an arrow leaves the cell or
    /// picks from a list. `settle`: Enter and Tab depend on what the letters before them brought up
    /// (a formula's suggestions), so those letters are drawn first.
    Cell { arrows: bool, settle: bool },
}

/// [`Place::Box`] while a text box has the keys, else [`Place::Page`]: for an app without cells.
pub fn box_or_page(ctx: &Context) -> Place {
    if ctx.text_edit_focused() { Place::Box } else { Place::Page }
}

fn held_id() -> Id {
    Id::unique("starbase_key_order_held")
}

/// Leaves in `raw` what this frame may take and keeps the rest for the next one.
pub fn step(ctx: &Context, raw: &mut RawInput, place: Place) {
    #[cfg(target_arch = "wasm32")]
    crate::key_order_late::install();
    let mut events = ctx.data_mut(|d| d.remove_temp::<Vec<Event>>(held_id())).unwrap_or_default();
    let waited = !events.is_empty();
    events.append(&mut raw.events);
    // A hidden tab draws nothing: eframe puts these events back and hands them over again. Any kept
    // here would come out ahead of them next time.
    let hidden = raw.viewports.get(&ViewportId::ROOT).and_then(|v| v.visible()) == Some(false);
    let end = if hidden {
        events.len()
    } else {
        let end = cut(&events, place, waited);
        before_focus_key(ctx, &events[..end], place)
    };
    let rest = events.split_off(end);
    if place == Place::Grid && !hidden {
        composed_as_typed(&mut events);
    }
    raw.events = events;
    put_back(ctx, rest);
}

/// An accent or a word from an input method that was begun in a cell and finished after it closed: the
/// grid opens a cell only for typed text, and would drop it.
fn composed_as_typed(events: &mut [Event]) {
    for e in events {
        if let Event::Ime(egui::ImeEvent::Commit(text)) = e
            && !text.is_empty()
        {
            *e = Event::Text(std::mem::take(text));
        }
    }
}

/// A widget says which arrows and Tabs are its own only in the frame after it got the keyboard; before
/// that, egui takes the key as a wish to go to the next widget, and the letters after it are lost. Such
/// a key waits that one frame (not two empty ones in a row: a page that keeps moving the keyboard must
/// not hold it for ever). On the grid the letters before it wait too: "12 Tab" in one frame never opens
/// the cell, whose box would need a wait of its own, for every value.
fn before_focus_key(ctx: &Context, events: &[Event], place: Place) -> usize {
    let id = Id::unique("starbase_key_order_focus");
    let just_waited = ctx.data_mut(|d| d.remove_temp::<bool>(id)).unwrap_or(false);
    // Each cell's box has the same id as the one before it: that a cell has just opened shows in `place`.
    let in_cell = matches!(place, Place::Cell { .. });
    let was_in_cell = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or(id.with("cell"), in_cell), in_cell));
    let fresh = (in_cell && !was_in_cell) || ctx.memory(|m| m.focused().is_some_and(|f| !m.had_focus_last_frame(f)));
    let moves_focus = |e: &Event| match e {
        Event::Key { key: Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight, pressed: true, modifiers: m, .. } => !m.any(),
        Event::Key { key: Key::Tab, pressed: true, modifiers: m, .. } => !m.any() || m.shift_only(),
        _ => false,
    };
    match events.iter().position(moves_focus) {
        Some(i) if fresh && !just_waited => {
            let i = if place == Place::Grid { 0 } else { i };
            if i == 0 {
                ctx.data_mut(|d| d.insert_temp(id, true));
            }
            i
        }
        _ => events.len(),
    }
}

/// Events a frame was given and did not use: they come first in the next one.
pub fn put_back(ctx: &Context, mut events: Vec<Event>) {
    if events.is_empty() {
        return;
    }
    ctx.data_mut(|d| {
        events.extend(d.remove_temp::<Vec<Event>>(held_id()).unwrap_or_default());
        d.insert_temp(held_id(), events);
    });
    ctx.request_repaint();
}

/// How many of `events` this frame may take. `waited`: some of them are from an earlier frame.
fn cut(events: &[Event], place: Place, waited: bool) -> usize {
    let (mut typed, mut keyed, mut moved) = (false, false, false);
    // Whether something the person did follows `events[i]`.
    let more = |i: usize| (i + 1..events.len()).any(|j| is_input(events, j));
    for (i, e) in events.iter().enumerate() {
        match e {
            Event::PointerMoved(_) => moved = true,
            // The browser part draws a frame for each press and release: together they would be no
            // drag, and the grid takes no letters in the frame of a click. Moves that waited with
            // the release are the drag: they get their own frame too.
            Event::PointerButton { pressed, .. } => {
                if keyed || (waited && moved && !pressed) {
                    return i;
                }
                if more(i) {
                    return i + 1;
                }
            }
            // On the grid the first letter opens the cell: this is for the cell.
            Event::Paste(_) | Event::PasteImage(_) | Event::Ime(_) if typed && place == Place::Grid => return i,
            // Held Ctrl+V: its pastes stay in one frame, or a slow page would go on pasting after
            // the key is let go.
            Event::Paste(_) | Event::PasteImage(_) if paste_is_held(events, i) => continue,
            // Each use of the clipboard ends its frame too.
            Event::Copy | Event::Cut | Event::Paste(_) | Event::PasteImage(_) if more(i) => return i + 1,
            Event::Key { key, pressed: true, modifiers: m, .. } if !is_repeat(events, i) => {
                let shortcut = (m.ctrl || m.command) && !m.alt;
                if let Some(first_draw) = ends_typing(place, *key, *m, typed) {
                    if first_draw && typed {
                        return i;
                    }
                    // A widget reads Shift from the end of the frame, not from the key: Shift+Tab let
                    // go within the frame would go right instead of left.
                    let shift_goes = events[i + 1..].iter().any(|e| matches!(e, Event::ModifiersChanged(now) if now.shift != m.shift));
                    if more(i) || shift_goes {
                        return i + 1;
                    }
                } else if shortcut && typed && place == Place::Grid {
                    return i;
                } else if shortcut && !matches!(key, Key::C | Key::X | Key::V) && events[i + 1..].iter().any(is_text) {
                    // Ctrl+F, then letters: they are for what the shortcut opened. Copy, cut and
                    // paste keep the clipboard event that follows them.
                    return i + 1;
                }
            }
            _ => {}
        }
        typed |= is_text(e);
        keyed |= is_input(events, i);
    }
    events.len()
}

/// Whether `key` ends or moves what is typed in `place`; `Some(true)`: the letters before it are
/// drawn first. `typed`: letters came before it in the same frame.
fn ends_typing(place: Place, key: Key, m: Modifiers, typed: bool) -> Option<bool> {
    let plain = !m.alt && !m.ctrl && !m.command;
    let arrow = matches!(key, Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight);
    match place {
        Place::Page => None,
        Place::Box => match key {
            Key::Enter => Some(false),
            // egui moves the focus on these before the box has read its letters.
            Key::Tab | Key::Escape => Some(true),
            _ => None,
        },
        Place::Grid | Place::Cell { .. } => {
            let (in_cell, arrows, settle) = match place {
                Place::Cell { arrows, settle } => (true, arrows, settle),
                // The first letter opens the cell.
                _ => (typed, typed, false),
            };
            match key {
                // On the grid itself Enter opens the cell.
                Key::Enter => Some(settle || !plain),
                Key::Tab if in_cell => Some(settle || !plain),
                Key::Escape if in_cell => Some(true),
                Key::F2 | Key::F3 | Key::F4 => Some(true),
                Key::Home | Key::End | Key::Delete | Key::Insert | Key::PageUp | Key::PageDown if place == Place::Grid && typed => Some(true),
                _ if arrow && arrows => Some(true),
                _ => None,
            }
        }
    }
}

fn is_text(e: &Event) -> bool {
    matches!(e, Event::Text(_) | Event::Ime(_) | Event::Paste(_) | Event::PasteImage(_) | Event::Cut | Event::Copy)
}

/// A key pressed, something typed or pasted, or a mouse button: what must keep its place.
fn is_input(events: &[Event], i: usize) -> bool {
    match &events[i] {
        Event::Key { pressed, .. } => *pressed && !is_repeat(events, i),
        Event::PointerButton { .. } => true,
        e => is_text(e),
    }
}

/// A key held down sends presses without a release between them. They stay in one frame, or a slow
/// page would go on moving after the key is let go.
fn is_repeat(events: &[Event], i: usize) -> bool {
    let Event::Key { key, .. } = &events[i] else { return false };
    events[..i].iter().rev().find_map(|e| match e {
        Event::Key { key: k, pressed, .. } if k == key => Some(*pressed),
        _ => None,
    }) == Some(true)
}

/// Whether the paste at `i` is followed by another with only repeats of the same key between them
/// (the desktop sends no key with a paste).
fn paste_is_held(events: &[Event], i: usize) -> bool {
    let pressed = |e: &Event| match e {
        Event::Key { key, pressed: true, .. } => Some(*key),
        _ => None,
    };
    let held = events[..i].iter().rev().find_map(pressed);
    for e in &events[i + 1..] {
        match e {
            Event::Paste(_) | Event::PasteImage(_) => return true,
            Event::Key { .. } if pressed(e).is_some_and(|k| held.is_none_or(|h| h == k)) => {}
            Event::Key { .. } | Event::PointerButton { .. } => return false,
            e if is_text(e) => return false,
            _ => {}
        }
    }
    false
}
