//! The strip alone, over a page that writes down the keys it gets.

use super::*;
use egui_kittest::Harness;

#[derive(Default)]
struct Page {
    bar: FindBar,
    asked: Vec<FindAsked>,
    page: String,
    editable: bool,
    /// Nothing is found: the arrows are grey.
    none: bool,
    /// There is a button above the strip, which Tab can reach.
    button: bool,
}

fn strip() -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(vec2(1200.0, 400.0)).build_ui_state(
        |ui, p: &mut Page| {
            if p.button {
                let _ = ui.button("In the toolbar");
            }
            let asked = p.bar.keys(ui, FindKeys { can_replace: p.editable, ..Default::default() });
            if asked != FindAsked::default() {
                p.asked.push(asked);
            }
            if p.bar.open {
                let parts = FindBarParts {
                    look: &Look::LIGHT,
                    icons: FindBarIcons { up: None, down: None, replace: None, options: None, close: None },
                    count: "1 of 2",
                    can_step: !p.none,
                    can_replace: p.editable,
                    option_on: false,
                    said: "",
                    note: "",
                };
                p.bar.show(ui, parts, |_, _| {});
            }
            let ctx = ui.ctx().clone();
            if ctx.memory(|m| m.focused()).is_none() {
                ctx.input(|i| {
                    i.events.iter().for_each(|e| match e {
                        Event::Text(t) => p.page.push_str(t),
                        Event::Key { key, pressed: true, .. } => p.page.push_str(&format!("<{key:?}>")),
                        _ => {}
                    })
                });
            }
            p.bar.after_page(&ctx);
        },
        Page { editable: true, ..Default::default() },
    );
    h.step();
    h
}

fn key(key: Key, modifiers: egui::Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

fn plain(k: Key) -> Event {
    key(k, egui::Modifiers::NONE)
}

fn letters(t: &str) -> Event {
    Event::Text(t.into())
}

fn frame(h: &mut Harness<'static, Page>, events: Vec<Event>) {
    h.input_mut().events.extend(events);
    h.step();
}

const CTRL: egui::Modifiers = egui::Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// The same keys, all in one frame or one a frame, go to the same places.
#[test]
fn every_key_has_one_owner_however_the_frames_fall() {
    let keys = || {
        vec![
            letters("p"),
            key(Key::H, CTRL),
            letters("cat"),
            plain(Key::Tab),
            letters("dog"),
            key(Key::Tab, egui::Modifiers::SHIFT),
            letters("s"),
            plain(Key::Enter),
            plain(Key::Escape),
            letters("q"),
            plain(Key::Enter),
        ]
    };
    for together in [true, false] {
        let mut h = strip();
        if together {
            frame(&mut h, keys());
        } else {
            keys().into_iter().for_each(|k| frame(&mut h, vec![k]));
        }
        h.run_steps(4);
        let p = h.state();
        assert!(!p.bar.open);
        assert_eq!(p.page, "pq<Enter>", "together: {together}");
        assert_eq!((p.bar.find.as_str(), p.bar.with.as_str()), ("cats", "dog"), "together: {together}");
        assert_eq!(p.asked.iter().map(|a| a.step).sum::<i32>(), 1, "together: {together}");
    }
}

#[test]
fn letters_before_ctrl_f_stay_on_the_page() {
    let mut h = strip();
    // Let go between the two, or the second is a repeat.
    let up = Event::Key { key: Key::F, physical_key: None, pressed: false, repeat: false, modifiers: CTRL };
    frame(&mut h, vec![letters("a"), key(Key::F, CTRL), up, letters("b"), key(Key::F, CTRL), letters("c")]);
    frame(&mut h, vec![letters("d")]);
    assert_eq!((h.state().page.as_str(), h.state().bar.find.as_str()), ("a", "cd"), "the second Ctrl+F selected the b");
}

/// Escape held down closes the strip and is not the page's.
#[test]
fn a_held_escape_closes_only_the_strip() {
    let mut h = strip();
    frame(&mut h, vec![key(Key::F, CTRL)]);
    frame(&mut h, vec![plain(Key::Escape)]);
    for _ in 0..3 {
        frame(&mut h, vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: true, modifiers: egui::Modifiers::NONE }]);
    }
    assert_eq!(h.state().page, "");
    frame(&mut h, vec![Event::Key { key: Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }]);
    frame(&mut h, vec![plain(Key::Escape)]);
    assert_eq!(h.state().page, "<Escape>");
}

/// Somebody who may not change the file gets Find alone.
#[test]
fn a_viewer_gets_no_replace() {
    let mut h = strip();
    h.state_mut().editable = false;
    frame(&mut h, vec![key(Key::H, CTRL), letters("a"), plain(Key::Tab), letters("b")]);
    h.run_steps(2);
    assert_eq!((h.state().bar.find.as_str(), h.state().bar.with.as_str(), h.state().bar.replace), ("a", "", false), "Tab went to an arrow");
    assert_eq!(h.state().page, "", "and its letter not to the page");
}

/// An arrow that turns grey while it has the keyboard gives it to the Find box, not to the page.
#[test]
fn a_grey_arrow_gives_the_keyboard_to_the_find_box() {
    let mut h = strip();
    h.state_mut().editable = false;
    frame(&mut h, vec![key(Key::F, CTRL), letters("cat"), plain(Key::Tab)]);
    h.run_steps(2);
    assert!(matches!(h.state().bar.holds, Some(Place::Button(_))), "control: an arrow has it");
    h.state_mut().none = true;
    frame(&mut h, vec![]);
    frame(&mut h, vec![letters("s")]);
    h.run_steps(2);
    assert_eq!((h.state().bar.find.as_str(), h.state().page.as_str()), ("cats", ""));
    assert_eq!(h.state().bar.holds, Some(Place::Box(FIND)));
    // A click on the page as it turns grey is the page's.
    h.state_mut().none = false;
    frame(&mut h, vec![plain(Key::Tab)]);
    h.run_steps(2);
    assert!(matches!(h.state().bar.holds, Some(Place::Button(_))), "control: an arrow has it again");
    h.state_mut().none = true;
    let at = egui::pos2(600.0, 300.0);
    let click = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    frame(&mut h, vec![Event::PointerMoved(at), click(true)]);
    frame(&mut h, vec![click(false)]);
    frame(&mut h, vec![letters("p")]);
    assert_eq!((h.state().bar.find.as_str(), h.state().page.as_str()), ("cats", "p"));
}

/// Closed by the app, what still waited for a box is nobody's; what was typed after an Escape stays.
#[test]
fn closing_forgets_the_words_that_waited() {
    let mut h = strip();
    frame(&mut h, vec![key(Key::F, CTRL), letters("cat"), plain(Key::Enter), letters("s")]);
    assert!(!h.state().bar.held.is_empty(), "control: the s waits for the step");
    let ctx = h.ctx.clone();
    h.state_mut().bar.close(&ctx);
    h.run_steps(3);
    assert_eq!((h.state().page.as_str(), h.state().bar.find.as_str()), ("", "cat"));
    let mut h = strip();
    frame(&mut h, vec![key(Key::F, CTRL), letters("cat")]);
    let up = Event::Key { key: Key::F, physical_key: None, pressed: false, repeat: false, modifiers: CTRL };
    frame(&mut h, vec![up, plain(Key::Escape), letters("q"), key(Key::F, CTRL), letters("d")]);
    h.run_steps(3);
    assert_eq!((h.state().page.as_str(), h.state().bar.find.as_str(), h.state().bar.open), ("q", "d", true));
}

/// A menu row opens the strip as the mouse button comes up, far from the box: egui takes the keyboard from a box
/// that wasn't clicked, and the first letters went to the page.
#[test]
fn opened_by_a_click_elsewhere_the_find_box_has_the_keyboard() {
    for replace in [false, true] {
        let mut h = strip();
        let at = egui::pos2(600.0, 300.0);
        let click = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(&mut h, vec![Event::PointerMoved(at), click(true)]);
        h.state_mut().bar.open(replace);
        frame(&mut h, vec![click(false)]);
        assert_eq!(h.state().bar.holds, Some(Place::Box(FIND)), "with Replace: {replace}");
        frame(&mut h, vec![letters("cat")]);
        assert_eq!((h.state().bar.find.as_str(), h.state().page.as_str()), ("cat", ""), "with Replace: {replace}");
    }
}

/// Escape and Tab in one frame, right after the box got the keyboard: egui has gone on to a button above it
/// before the strip reads the Escape.
#[test]
fn escape_and_tab_together_close_the_strip() {
    for wait in 0..3 {
        let mut h = strip();
        h.state_mut().button = true;
        frame(&mut h, vec![key(Key::F, CTRL), letters("cat")]);
        h.run_steps(wait);
        frame(&mut h, vec![plain(Key::Escape), plain(Key::Tab)]);
        assert!(!h.state().bar.open, "after {wait} frames");
        assert_eq!(h.state().page, "<Tab>", "the Tab is the page's, after {wait} frames");
        assert_eq!(h.ctx.memory(|m| m.focused()), None, "the button wasn't picked, after {wait} frames");
    }
}
