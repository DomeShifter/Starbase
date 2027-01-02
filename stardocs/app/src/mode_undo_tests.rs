//! Card 497: Ctrl+Z never switches Suggesting off. With the keys, as a person presses them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use wordcraft_doc::{Path, StoryRef};

use crate::shell_tests::{Win, body_text, keys, menu, type_text, window};

type H = Harness<'static, Win>;

fn mode(h: &mut H) -> String {
    h.state_mut().state()["mode"].as_str().unwrap_or_default().to_string()
}

/// Whether every letter of the first paragraph is a suggestion.
fn all_suggested(h: &H) -> bool {
    let p = h.state().app.session.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    !p.text.is_empty() && p.runs.iter().all(|r| r.len == 0 || r.props.ins.is_some())
}

#[test]
fn ctrl_z_too_often_leaves_suggesting_on() {
    let mut h = window(1400.0);
    menu(&mut h, &["View", "Mode", "Suggesting: edits become suggestions"]);
    type_text(&mut h, "first");
    for _ in 0..5 {
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        assert_eq!(mode(&mut h), "suggesting");
    }
    assert_eq!(body_text(&mut h), "");
    type_text(&mut h, "second");
    assert_eq!(body_text(&mut h), "second");
    assert!(all_suggested(&h), "typed after Undo: still a suggestion");
}

#[test]
fn redo_after_switching_to_editing_stays_in_editing() {
    let mut h = window(1400.0);
    menu(&mut h, &["View", "Mode", "Suggesting: edits become suggestions"]);
    type_text(&mut h, "first");
    keys(&mut h, Modifiers::COMMAND, Key::Z);
    menu(&mut h, &["View", "Mode", "Editing: edit the document directly"]);
    keys(&mut h, Modifiers::COMMAND, Key::Y);
    assert_eq!((body_text(&mut h).as_str(), mode(&mut h).as_str()), ("first", "editing"));
    assert!(all_suggested(&h), "the suggestion came back as one");
}
