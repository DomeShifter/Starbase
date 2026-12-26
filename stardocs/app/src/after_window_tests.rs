//! Card 628: another document comes while a window is open. What the same frame brings was meant for the window
//! or for the document that is gone, never for the new one.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::Harness;
use serde_json::json;
use wordcraft_doc::Document;

use crate::shell_tests::{Win, body_text, keys, menu, run, steps, type_text, window};

type H = Harness<'static, Win>;

const NEW: &str = "Another document\nwith two lines";
const BESIDE: Pos2 = pos2(600.0, 700.0);

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

fn text(t: &str) -> Event {
    Event::Text(t.into())
}

fn click(at: Pos2) -> [Event; 3] {
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    [Event::PointerMoved(at), button(true), button(false)]
}

fn place(h: &H, name: &str) -> Pos2 {
    let at = crate::shell::targets(&h.ctx)[name].clone();
    pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32)
}

fn one_frame(h: &mut H, events: &[Event]) {
    h.input_mut().events.extend(events.iter().cloned());
    steps(h, 1);
}

/// Two on the common window form, with something typed that can be saved, and one that reads its keys itself.
const WINDOWS: [&str; 3] = ["Document details", "Link", "Page setup"];

/// With the window open: also where its button is.
fn with_window(name: &str) -> (H, Pos2) {
    let mut h = window(1200.0);
    h.state_mut().app.session.set_document(Document::from_text("The shared garden shed has a key."));
    steps(&mut h, 4);
    if name == "Link" {
        run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 4}, "focus": {"block": 0, "off": 10}}));
        keys(&mut h, Modifiers::COMMAND, Key::K);
    } else {
        menu(&mut h, &["File", name]);
    }
    steps(&mut h, 3);
    let save = match name {
        "Link" => "link:save",
        "Page setup" => return (h, BESIDE),
        _ => "details:save",
    };
    type_text(&mut h, "example.com");
    let save = place(&h, save);
    (h, save)
}

/// Another document, with a title of its own.
fn arrives(h: &mut H) -> String {
    let mut doc = Document::from_text(NEW);
    doc.core.title = "Other".into();
    h.state_mut().app.session.set_document(doc);
    at(h)
}

/// Everything that typing or a click could change.
fn at(h: &H) -> String {
    let s = &h.state().app.session;
    format!("{:?}", (s.doc.plain_text(wordcraft_doc::StoryRef::Body), &s.doc.core, s.undo_mark(), s.dirty, &s.sel))
}

#[test]
fn nothing_of_the_frame_in_which_another_document_comes_reaches_it() {
    for name in WINDOWS {
        let save = with_window(name).1;
        let frames: Vec<(&str, Vec<Event>)> = vec![
            ("letters", vec![text("lost")]),
            ("Enter, letters", vec![key(Key::Enter, Modifiers::NONE), text("lost")]),
            ("letters, Enter, letters", vec![text("a"), key(Key::Enter, Modifiers::NONE), text("lost")]),
            ("Escape, letters", vec![key(Key::Escape, Modifiers::NONE), text("lost")]),
            ("Enter, a key that deletes", vec![key(Key::Enter, Modifiers::NONE), key(Key::Delete, Modifiers::NONE)]),
            ("Enter, a shortcut", vec![key(Key::Enter, Modifiers::NONE), key(Key::A, Modifiers::COMMAND), Event::Paste("lost".into())]),
            ("a click on the button, letters", [&click(save)[..], &[text("lost")]].concat()),
            ("a click beside the window, letters", [&click(BESIDE)[..], &[text("lost")]].concat()),
            ("letters, a click", [&[text("lost")][..], &click(BESIDE)].concat()),
            ("a click, letters, a click, letters", [&click(save)[..], &[text("lost")], &click(BESIDE), &[text("more")]].concat()),
        ];
        for (what, events) in frames {
            let (mut h, _) = with_window(name);
            assert!(h.state().shell.over(), "{name}");
            let before = arrives(&mut h);
            one_frame(&mut h, &events);
            steps(&mut h, 10);
            assert!(!h.state().shell.over(), "{name}, {what}");
            assert_eq!(at(&h), before, "{name}, {what}");
            // It would have been seen: what is typed from now on arrives.
            type_text(&mut h, "ok");
            assert_eq!(body_text(&mut h).matches("ok").count(), 1, "{name}, {what}");
        }
    }
}

/// Typed right after the window closed, while the page hadn't the keyboard yet: for the document of that moment.
#[test]
fn what_still_waits_for_the_page_does_not_go_into_another_document() {
    for name in WINDOWS {
        let (mut h, _) = with_window(name);
        one_frame(&mut h, &[key(Key::Escape, Modifiers::NONE), text("lost")]);
        assert!(!h.state().shell.over());
        let before = arrives(&mut h);
        steps(&mut h, 10);
        assert_eq!(at(&h), before, "{name}");
    }
}

/// The clicks and letters that a window's own order made wait for the next frame go with it.
#[test]
fn what_waits_for_its_turn_does_not_go_into_another_document() {
    for name in WINDOWS {
        let (mut h, _) = with_window(name);
        one_frame(&mut h, &[&[text("a")][..], &click(BESIDE), &[text("lost")], &click(BESIDE), &[text("lost")]].concat());
        assert!(h.state().shell.over());
        let before = arrives(&mut h);
        steps(&mut h, 10);
        assert_eq!(at(&h), before, "{name}");
    }
}
