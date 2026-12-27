//! Clicks and typing in their real order while a window with boxes is open (card 628).
//!
//! One drawn frame can bring a click in a box, a letter and a click on Save. egui looks at the mouse before
//! anything is drawn, and only at its last place, so the letter would miss the box that was clicked. Here
//! whatever the mouse does after something was typed waits for the next frame, and all that follows it too.

use super::is_typing;
use egui::{Context, Event, RawInput};

#[derive(Default)]
struct InOrder {
    /// A window was drawn in the last frame.
    on: bool,
    /// It keeps typing for the next frame, which comes before the mouse then.
    typed: bool,
    /// What waits.
    held: Vec<Event>,
}

fn is_mouse(e: &Event) -> bool {
    matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone)
}

impl egui::Plugin for InOrder {
    fn debug_name(&self) -> &'static str {
        "starbase_in_order"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let mut events = std::mem::take(&mut self.held);
        events.append(&mut input.events);
        let mut typed = std::mem::take(&mut self.typed);
        if std::mem::take(&mut self.on)
            && let Some(at) = events.iter().position(|e| {
                typed |= is_typing(e);
                typed && is_mouse(e)
            })
        {
            self.held = events.split_off(at);
            ctx.request_repaint();
        }
        input.events = events;
    }
}

/// At the end of each frame in which the window is open. `typed`: it keeps typing for the next one.
pub(super) fn keep(ctx: &Context, typed: bool) {
    let order = ctx.plugin_or_default::<InOrder>();
    let mut order = order.lock();
    (order.on, order.typed) = (true, typed);
}

/// The window closes: the typing that waits. The clicks that wait were meant for the window and go with it; a
/// button that is down already is still let go of.
pub(super) fn end(ctx: &Context) -> Vec<Event> {
    let Some(order) = ctx.plugin_opt::<InOrder>() else { return Vec::new() };
    let mut order = order.lock();
    (order.on, order.typed) = (false, false);
    let (typing, mut rest): (Vec<Event>, Vec<Event>) = std::mem::take(&mut order.held).into_iter().partition(is_typing);
    let mut gone = Vec::new();
    rest.retain(|e| match e {
        Event::PointerButton { button, pressed: true, .. } => {
            gone.push(*button);
            false
        }
        Event::PointerButton { button, pressed: false, .. } => !gone.contains(button),
        _ => true,
    });
    order.held = rest;
    typing
}
