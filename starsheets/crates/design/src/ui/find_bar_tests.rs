//! The strip alone, over a page that writes down the keys it gets.

use super::*;
use egui_kittest::Harness;

#[derive(Default)]
struct Page {
    bar: FindBar,
    asked: Vec<FindAsked>,
    page: String,
    editable: bool,
}

fn strip() -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(vec2(1200.0, 400.0)).build_ui_state(
        |ui, p: &mut Page| {
            let asked = p.bar.keys(ui, FindKeys { can_replace: p.editable, ..Default::default() });
            if asked != FindAsked::default() {
                p.asked.push(asked);
            }
            if p.bar.open {
                let parts = FindBarParts {
                    look: &Look::LIGHT,
                    icons: FindBarIcons { up: None, down: None, replace: None, options: None, close: None },
                    count: "1 of 2",
                    can_step: true,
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
            plain(Key::Tab),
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
    frame(&mut h, vec![letters("a"), key(Key::F, CTRL), letters("b"), key(Key::F, CTRL), letters("c")]);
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
    assert_eq!((h.state().bar.find.as_str(), h.state().bar.with.as_str(), h.state().bar.replace), ("ab", "", false));
}

#[test]
fn zz_probe() {
    let mut out = String::new();
    for evs in [
        vec![key(Key::F, CTRL), letters("b"), key(Key::F, CTRL), letters("c")],
        vec![key(Key::F, CTRL), letters("b"), select_all(), letters("c")],
        vec![key(Key::F, CTRL), letters("b"), letters("x"), key(Key::ArrowLeft, egui::Modifiers::NONE), letters("c")],
    ] {
        let mut h = strip();
        frame(&mut h, evs);
        out += &format!("{:?} ", h.state().bar.find);
        frame(&mut h, vec![key(Key::F, CTRL), letters("m")]);
        out += &format!("{:?} ", h.state().bar.find);
        frame(&mut h, vec![letters("n"), key(Key::F, CTRL), letters("o")]);
        out += &format!("{:?} | ", h.state().bar.find);
    }
    panic!("{out}");
}
