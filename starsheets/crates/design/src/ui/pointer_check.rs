//! The lasting check of James's pointer rule (24 Dec 2026, cards 559 and 578), for kittests: an
//! arrow over every button, menu, chip, tab and row, a hand only over links, a text cursor only
//! where you can type or over words meant to be copied. Test code only. Docs and Slides, which
//! build in their own workspaces, take this same file in by path.

use egui::accesskit::{Action, Role};
use egui::{CursorIcon, Event, Pos2, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};

/// The pointer's shape after it has rested at `at`.
pub fn pointer_at<S>(h: &mut Harness<'_, S>, at: Pos2) -> CursorIcon {
    h.event(Event::PointerMoved(at));
    h.run_steps(2);
    h.output().platform_output.cursor_icon
}

/// The pointer's shape over the words `text`, which must be on screen.
#[allow(dead_code, clippy::panic, reason = "test code only; not every app that takes this file in asks for one text")]
pub fn over<S>(h: &mut Harness<'_, S>, text: &str) -> CursorIcon {
    let at = h.query_all(By::new().label(text)).next().unwrap_or_else(|| panic!("{text:?} is not on screen")).rect().center();
    h.event(Event::PointerGone);
    h.run_steps(1);
    pointer_at(h, at)
}

/// Rests the mouse on every enabled control in `area` (`Rect::EVERYTHING` for the whole window) that
/// has a name and takes a click, and fails, naming them all, when one shows a text cursor and is not
/// a field, or a hand and is not a link.
/// `copyable` names the words on this screen that are meant to be copied. Gives the names of the
/// controls it looked at, so a test can say which ones it must have seen: a control that is
/// scrolled away or lies under something else is not looked at. Fails when it looked at nothing.
#[must_use = "say which controls it must have looked at"]
pub fn pointer_check<S>(h: &mut Harness<'_, S>, area: Rect, copyable: &[&str]) -> Vec<String> {
    let mut unnamed = Vec::new();
    let controls: Vec<_> = h
        .query_all(By::new().predicate(|n| !n.is_disabled() && n.data().supports_action(Action::Click)))
        .filter_map(|n| {
            let n = n.accesskit_node();
            // Plain words carry their text as a value, not as a name.
            let name = n.label().or_else(|| if n.role() == Role::Label { n.value() } else { None });
            let Some(name) = name.filter(|l| !l.trim().is_empty()) else {
                unnamed.push(n.role());
                return None;
            };
            Some((n.locate().0, n.role(), name))
        })
        .collect();
    let mut seen = Vec::new();
    let mut wrong = Vec::new();
    let mut covered = Vec::new();
    for (id, role, name) in controls {
        // Where it can be clicked now: egui's own rect, cut to what is not scrolled away.
        let spot = |h: &Harness<'_, S>| {
            h.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w).find(|w| w.id.accesskit_id() == id).map(|w| (w.id, w.interact_rect)))
        };
        let Some((widget, rect)) = spot(h).filter(|(_, r)| r.width() >= 2.0 && r.height() >= 2.0 && area.contains(r.center())) else { continue };
        // Off the last control first, so that its hover text is gone and hides nothing.
        h.event(Event::PointerGone);
        h.run_steps(1);
        let icon = pointer_at(h, rect.center());
        if !h.ctx.viewport(|v| v.interact_widgets.hovered.contains(&widget)) {
            covered.push(name);
            continue;
        }
        let field = matches!(role, Role::TextInput | Role::MultilineTextInput | Role::SearchInput | Role::PasswordInput | Role::Document);
        match icon {
            CursorIcon::Text | CursorIcon::VerticalText if !field && !copyable.contains(&name.as_str()) => {
                wrong.push(format!("text cursor over {role:?} {name:?}"))
            }
            CursorIcon::PointingHand if role != Role::Link => wrong.push(format!("hand over {role:?} {name:?}")),
            _ => {}
        }
        seen.push(name);
    }
    h.event(Event::PointerGone);
    h.run_steps(1);
    let rest = format!("under something else: {covered:?}\nwithout a name: {unnamed:?}");
    assert!(wrong.is_empty(), "wrong pointer: {}\nlooked at {seen:?}\n{rest}", wrong.join("; "));
    assert!(!seen.is_empty(), "the pointer check looked at nothing in {area:?}\n{rest}");
    seen
}

/// Every pointer shape in `area` other than the arrow, on a grid of `step` points, leaving out what
/// lies in `fields`: a card or a panel must be all arrow between its controls too. Fails when there was
/// no point to look at.
#[must_use = "an empty list is what a test wants"]
#[allow(dead_code, reason = "not every app that takes this file in has a card to look at")]
pub fn not_arrow<S>(h: &mut Harness<'_, S>, area: Rect, fields: &[Rect], step: f32) -> Vec<(Pos2, CursorIcon)> {
    let area = area.shrink(2.0);
    let (mut out, mut points) = (Vec::new(), 0);
    let mut y = area.top();
    while y <= area.bottom() {
        let mut x = area.left();
        while x <= area.right() {
            let at = egui::pos2(x, y);
            if !fields.iter().any(|f| f.expand(2.0).contains(at)) {
                points += 1;
                let icon = pointer_at(h, at);
                if icon != CursorIcon::Default {
                    out.push((at, icon));
                }
            }
            x += step;
        }
        y += step;
    }
    assert!(points > 0, "no point to look at in {area:?}");
    out
}

/// Marks the whole of `words` with a drag, as a person does.
#[allow(dead_code, clippy::panic, reason = "test code only; not every app that takes this file in marks words")]
pub fn mark<S>(h: &mut Harness<'_, S>, words: &str) {
    let r = h.query_all(By::new().label(words)).next().unwrap_or_else(|| panic!("{words:?} is not on screen")).rect();
    let (from, to) = (r.left_center() + egui::vec2(1.0, 0.0), r.right_center() - egui::vec2(1.0, 0.0));
    let press = |h: &mut Harness<'_, S>, pos, pressed| {
        h.event(Event::PointerMoved(pos));
        h.event(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.step();
    };
    h.event(Event::PointerMoved(from));
    h.step();
    press(h, from, true);
    for x in [0.3, 0.7, 1.0] {
        h.event(Event::PointerMoved(from.lerp(to, x)));
        h.step();
    }
    press(h, to, false);
}

/// Ctrl+X as a browser sends it, the key and its Cut in one frame, through what the page does first with a
/// frame's events (`begin`, the design crate's `copy_out::begin`: this file is also taken in by path).
#[allow(dead_code, reason = "not every app that takes this file in cuts")]
pub fn press_cut<S>(h: &mut Harness<'_, S>, begin: impl Fn(&egui::Context, &mut Vec<Event>)) {
    let key = egui::Key::X;
    let mut events = vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }, Event::Cut];
    begin(&h.ctx, &mut events);
    h.input_mut().events.extend(events);
    h.step();
}

/// What the clipboard holds after this frame: the last text it copied, as the page hands them out in turn.
#[allow(dead_code, reason = "not every app that takes this file in copies")]
pub fn last_copied<S>(h: &Harness<'_, S>) -> Option<String> {
    h.output().platform_output.commands.iter().rev().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None })
}
