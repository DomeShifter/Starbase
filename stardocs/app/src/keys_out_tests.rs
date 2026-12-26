//! Card 631 (0a): the engine's keys that have no place in Docs do nothing, typed text stays, and nothing
//! on the screen still names them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Key, Modifiers, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::json;

use crate::keys_out::{OUT, shown, take};
use crate::shell_tests::{Win, body_text, catch_downloads, keys, run, steps, type_text, window};

fn mods(bits: u8) -> Modifiers {
    let ctrl = bits & 1 != 0;
    Modifiers { ctrl, command: ctrl, mac_cmd: false, alt: bits & 2 != 0, shift: bits & 4 != 0 }
}

/// "Ctrl+Alt+V", as Docs' menus write it, and "Mod+Alt+V", as the engine does.
fn name(bits: u8, key: Key, ctrl: &str) -> String {
    let mut parts = Vec::new();
    for (bit, word) in [(1, ctrl), (2, "Alt"), (4, "Shift")] {
        if bits & bit != 0 {
            parts.push(word);
        }
    }
    // The engine and the menus write the character.
    parts.push(match key {
        Key::Minus => "-",
        Key::Equals | Key::Plus => "=",
        k => k.name(),
    });
    parts.join("+")
}

fn press(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
}

/// What a key could have changed: the document, the view, the selection, the open window.
fn all_of(h: &mut Harness<'static, Win>) -> String {
    let view = h.state_mut().app.run("view.state", json!({})).unwrap();
    let text = body_text(h);
    let app = &h.state().app;
    let window = app.dialog.is_some();
    format!("{text:?} rev {} {:?} window {window} {view}", app.session.rev(), app.session.sel)
}

#[test]
fn every_key_that_is_out_leaves_everything_as_it_was() {
    let mut wrong = Vec::new();
    for &(bits, key, did) in OUT {
        let mut h = window(1400.0);
        let got = catch_downloads(&mut h);
        type_text(&mut h, "Alpha beta");
        run(&mut h, "select.all", json!({}));
        let reg = h.state().app.session.registry.clone();
        let engine = name(bits, key, "Mod");
        assert!(h.state().app.session.keymap.resolve(&reg, &engine).is_some(), "control: the engine has {engine} ({did})");
        let before = all_of(&mut h);
        keys(&mut h, mods(bits), key);
        let after = all_of(&mut h);
        if before != after {
            wrong.push(format!("{}: {before} -> {after}", name(bits, key, "Ctrl")));
        }
        let copies = got.borrow().iter().filter(|(n, _)| n.starts_with("Copy of ")).count();
        assert_eq!(copies, usize::from(key == Key::F2), "{engine}: only Alt+F2 makes a copy");
        assert_eq!(got.borrow().len(), copies, "{engine}: nothing else is saved");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The browser zooms in on these and back to 100%: the document stays as it is.
#[test]
fn zooming_in_and_back_changes_no_text() {
    for (bits, key) in [(1, Key::Equals), (1, Key::Plus), (5, Key::Equals), (5, Key::Plus), (1, Key::Num0)] {
        let mut h = window(1400.0);
        type_text(&mut h, "Alpha beta");
        run(&mut h, "select.all", json!({}));
        let before = all_of(&mut h);
        keys(&mut h, mods(bits), key);
        assert_eq!(all_of(&mut h), before, "{}", name(bits, key, "Ctrl"));
    }
}

/// The keys the menu names for them did nothing: only the two that zoom as well did.
#[test]
fn ctrl_full_stop_and_comma_are_superscript_and_subscript() {
    use wordcraft_doc::props::VertAlign::{Baseline, Subscript, Superscript};
    for (key, on) in [(Key::Period, Superscript), (Key::Comma, Subscript)] {
        let mut h = window(1400.0);
        type_text(&mut h, "Alpha beta");
        run(&mut h, "select.all", json!({}));
        let is = |h: &Harness<'static, Win>| h.state().app.session.caret_props().vert_align;
        for want in [on, Baseline] {
            keys(&mut h, mods(1), key);
            assert_eq!(is(&h), Some(want), "Ctrl+{}", key.name());
        }
        // Alt Gr is Ctrl+Alt in Windows browsers, and types a character with these.
        keys(&mut h, mods(3), key);
        assert_eq!(is(&h), Some(Baseline), "Alt Gr+{}", key.name());
    }
}

/// The browser zooms out on the first two as well: a press meant for that left a hyphen in the text.
#[test]
fn zooming_out_writes_no_hyphen_and_no_key_hides_text() {
    for (bits, key) in [(1, Key::Minus), (5, Key::Minus), (5, Key::H)] {
        let mut h = window(1400.0);
        type_text(&mut h, "Alpha beta");
        if key == Key::H {
            run(&mut h, "select.all", json!({}));
        }
        let before = all_of(&mut h);
        keys(&mut h, mods(bits), key);
        assert_eq!(all_of(&mut h), before, "{}", name(bits, key, "Ctrl"));
        // Control: the character itself is typed.
        type_text(&mut h, "-");
        assert!(body_text(&mut h).contains('-'), "a typed hyphen");
    }
}

#[test]
fn the_keys_beside_them_still_work() {
    let mut h = window(1400.0);
    type_text(&mut h, "Alpha beta");
    keys(&mut h, mods(1), Key::Z);
    assert_eq!(body_text(&mut h).trim(), "", "Ctrl+Z");
    type_text(&mut h, "alpha");
    run(&mut h, "select.all", json!({}));
    keys(&mut h, mods(4), Key::F3);
    assert_ne!(body_text(&mut h).trim(), "alpha", "Shift+F3 changes the capitals");
    for key in [Key::K, Key::H] {
        keys(&mut h, mods(1), key);
        steps(&mut h, 2);
        // Ctrl+K's is Docs' own window (card 645), the other is WordCraft's.
        let open = if key == Key::K { h.state().shell.link_window.is_open() } else { h.state().app.dialog.is_some() };
        assert!(open, "Ctrl+{} opens its window", key.name());
        h.state_mut().app.dialog = None;
        keys(&mut h, Modifiers::NONE, Key::Escape);
        steps(&mut h, 2);
    }
    let reg = h.state().app.session.registry.clone();
    assert!(h.state().app.session.keymap.resolve(&reg, "F9").is_some(), "control: F9 updates the fields");
    let mut events = vec![press(Key::F9, Modifiers::NONE, true), press(Key::D, mods(1), true)];
    assert!(!take(&mut events, Modifiers::NONE));
    assert_eq!(events.len(), 2, "F9 and Ctrl+D stay");
}

#[test]
fn a_letter_typed_with_alt_gr_is_typed() {
    let mut h = window(1400.0);
    type_text(&mut h, "a");
    // Alt Gr is Ctrl+Alt in Windows browsers: Polish Alt Gr+S, N and O.
    for (key, letter) in [(Key::S, "ś"), (Key::N, "ń"), (Key::O, "ó")] {
        h.input_mut().events.push(Event::ModifiersChanged(mods(3)));
        h.input_mut().events.extend([press(key, mods(3), true), Event::Text(letter.into()), press(key, mods(3), false)]);
        steps(&mut h, 2);
        h.input_mut().events.push(Event::ModifiersChanged(Modifiers::NONE));
        steps(&mut h, 1);
    }
    assert_eq!(body_text(&mut h).trim(), "aśńó");
}

#[test]
fn ctrl_alt_v_that_arrives_as_a_paste_does_nothing_and_a_paste_pastes() {
    let mut h = window(1400.0);
    type_text(&mut h, "one ");
    h.input_mut().events.push(Event::ModifiersChanged(mods(3)));
    h.input_mut().events.extend([press(Key::V, mods(3), true), Event::Paste("two".into()), press(Key::V, mods(3), false)]);
    steps(&mut h, 2);
    assert!(h.state().app.dialog.is_none(), "no Paste Special");
    assert_eq!(body_text(&mut h).trim(), "one");
    h.input_mut().events.push(Event::ModifiersChanged(mods(1)));
    h.input_mut().events.extend([press(Key::V, mods(1), true), Event::Paste("two".into()), press(Key::V, mods(1), false)]);
    steps(&mut h, 2);
    h.input_mut().events.push(Event::ModifiersChanged(Modifiers::NONE));
    steps(&mut h, 1);
    assert_eq!(body_text(&mut h).trim(), "one two", "control: Ctrl+V");
    // Pressed and let go within one frame.
    let mut quick = vec![press(Key::V, mods(3), true), Event::Paste("two".into()), Event::ModifiersChanged(Modifiers::NONE)];
    take(&mut quick, Modifiers::NONE);
    assert_eq!(quick, [Event::ModifiersChanged(Modifiers::NONE)]);
}

#[test]
fn a_held_alt_f2_makes_one_copy_and_a_window_in_front_none() {
    let mut held = vec![Event::Key { key: Key::F2, physical_key: None, pressed: true, repeat: true, modifiers: mods(2) }];
    assert!(!take(&mut held, mods(2)) && held.is_empty());
    let mut h = window(1400.0);
    let got = catch_downloads(&mut h);
    type_text(&mut h, "words");
    run(&mut h, "ui.dialog", json!({"name": "link"}));
    keys(&mut h, mods(2), Key::F2);
    assert!(got.borrow().is_empty(), "no copy behind an open window");
    assert!(h.state().shell.link_window.is_open(), "which stays open");
}

#[test]
fn no_menu_or_tooltip_names_a_key_that_is_out() {
    fn walk(items: &[crate::shell::Item], out: &mut Vec<&'static str>) {
        use crate::shell::Item::{Cmd, Sub, Toggle};
        for item in items {
            match item {
                Cmd(_, _, _, k) | Toggle(_, _, _, k) => out.push(k),
                Sub(_, sub) => walk(sub, out),
                _ => {}
            }
        }
    }
    let mut named = Vec::new();
    for (_, items) in crate::shell::MENUS {
        walk(items, &mut named);
    }
    assert!(named.contains(&"Ctrl+Z"), "control");
    let gone: Vec<String> = OUT.iter().map(|&(b, k, _)| name(b, k, "Ctrl")).collect();
    assert!(!named.iter().any(|k| gone.iter().any(|g| g == k)), "a menu names one of {gone:?}");
    // Tooltips write a key in brackets, the shortcuts list in quotes.
    for source in [include_str!("shell.rs"), include_str!("shortcuts.rs"), include_str!("icons.rs")] {
        for g in &gone {
            assert!(!source.contains(&format!("({g})")) && !source.contains(&format!("\"{g}\"")), "{g} is still named");
        }
    }
    assert_eq!((shown("Ctrl+Alt+V"), shown("Ctrl+V"), shown("F5"), shown("")), ("", "Ctrl+V", "", ""));
    // The page's right-click menu, whose rows are the engine's.
    let mut h = window(1400.0);
    type_text(&mut h, "Some words");
    h.state_mut().app.canvas.context_menu_from_keys = true;
    steps(&mut h, 3);
    let labels: Vec<String> =
        h.query_all(By::new().role(Role::Button)).map(|n| n.accesskit_node().label().unwrap_or_default().trim().to_string()).collect();
    assert!(labels.iter().any(|l| l == "Paste special"), "the row, without its key: {labels:?}");
    for g in &gone {
        assert!(!labels.iter().any(|l| l.ends_with(&format!(" {g}"))), "{g} in the right-click menu: {labels:?}");
    }
}
