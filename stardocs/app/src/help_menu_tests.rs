//! Card 639: Docs' Help menu is the shared one, and its Keyboard shortcuts window lists keys that work.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{Event, Key, Modifiers, Rect};
use egui_kittest::Harness;
use serde_json::{Value, json};
use starbase_design::menus;

use crate::shell::{Item, MENUS};
use crate::shell_tests::{Win, body_text, keys, menu, steps, type_text, window};

/// Shared rows Docs hasn't got, with the reason.
const MISSING: &[(&str, &str)] = &[];

#[test]
fn the_help_menu_is_the_shared_one() {
    let (_, items) = MENUS.iter().find(|(m, _)| *m == "Help").unwrap();
    let rows: Vec<menus::Seen> = items
        .iter()
        .map(|i| match i {
            Item::Cmd(name, _, _, keys) => menus::Seen::Row { name, icon: crate::icons::menu_icon_name(name), keys },
            Item::Sep => menus::Seen::Line,
            _ => panic!("a row this check doesn't know"),
        })
        .collect();
    let missing: Vec<&str> = MISSING.iter().map(|(n, _)| *n).collect();
    assert_eq!(menus::check("Docs", "Help", &rows, &missing), Vec::<String>::new());
    for row in &rows {
        if let menus::Seen::Row { icon: Some(icon), .. } = row {
            assert!(crate::icons::icon(icon).is_some(), "no icon file {icon}");
        }
    }
}

fn open(h: &mut Harness<'static, Win>) -> bool {
    h.state_mut().state()["dialogs"]["shortcuts"] == true
}

fn target(h: &Harness<'static, Win>, name: &str) -> Option<Rect> {
    let at = crate::shell::targets(&h.ctx)[name].clone();
    Some(Rect::from_center_size(egui::pos2(at[0].as_f64()? as f32, at[1].as_f64()? as f32), egui::Vec2::ZERO))
}

fn text(h: &mut Harness<'static, Win>) -> String {
    body_text(h).trim().to_string()
}

#[test]
fn the_window_takes_the_keys_and_gives_them_back_to_the_text() {
    for by_menu in [false, true] {
        let mut h = window(1400.0);
        type_text(&mut h, "Kept");
        if by_menu {
            menu(&mut h, &["Help", menus::SHORTCUTS.name]);
        } else {
            keys(&mut h, Modifiers::COMMAND, Key::Slash);
        }
        steps(&mut h, 3);
        assert!(open(&mut h) && target(&h, "shortcuts:search").is_some(), "by menu: {by_menu}");
        type_text(&mut h, "ctrl b");
        keys(&mut h, Modifiers::NONE, Key::Backspace);
        keys(&mut h, Modifiers::COMMAND, Key::A);
        keys(&mut h, Modifiers::COMMAND, Key::Enter);
        // Docs' own keys, which are read before the window is drawn.
        keys(&mut h, Modifiers::COMMAND, Key::Period);
        keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
        let s = h.state_mut().app.run("format.state", json!({})).unwrap();
        assert_ne!(s["superscript"], json!(true), "{s}");
        assert!(target(&h, "menu:Help").is_some(), "the menus stay");
        assert_eq!(text(&mut h), "Kept", "by menu: {by_menu}");
        assert!(open(&mut h));
        keys(&mut h, Modifiers::NONE, Key::Escape);
        assert!(!open(&mut h));
        type_text(&mut h, " on");
        assert_eq!(text(&mut h), "Kept on", "typing goes on where the cursor was; by menu: {by_menu}");
    }
}

/// Somebody fast, or a slow frame: letters in the frame of the Esc and in each one after it.
#[test]
fn what_is_typed_right_after_the_esc_is_all_in_the_text() {
    for by_menu in [false, true] {
        let mut h = window(1400.0);
        type_text(&mut h, "Kept");
        if by_menu {
            menu(&mut h, &["Help", menus::SHORTCUTS.name]);
        } else {
            keys(&mut h, Modifiers::COMMAND, Key::Slash);
        }
        steps(&mut h, 3);
        assert!(open(&mut h));
        let mut events = menus::press("Escape").unwrap();
        events.push(Event::Text("a".into()));
        h.input_mut().events.extend(events);
        steps(&mut h, 1);
        for letter in ["b", "c", "d", "e", "f", "g", "h"] {
            h.input_mut().events.push(Event::Text(letter.into()));
            steps(&mut h, 1);
        }
        steps(&mut h, 3);
        assert!(!open(&mut h));
        assert_eq!(text(&mut h), "Keptabcdefgh", "by menu: {by_menu}");
    }
}

#[test]
fn a_letter_right_after_the_key_is_the_search_boxs() {
    let mut h = window(1400.0);
    type_text(&mut h, "Kept");
    let mut events = menus::press(menus::SHORTCUTS.keys).unwrap();
    events.push(Event::Text("bold".into()));
    h.input_mut().events.extend(events);
    steps(&mut h, 3);
    assert!(open(&mut h));
    assert_eq!(text(&mut h), "Kept");
}

/// From the menu search too, whose own box is still closing then; and never over another window.
#[test]
fn it_opens_from_the_menu_search_but_not_over_another_window() {
    let mut h = window(1400.0);
    keys(&mut h, Modifiers::ALT, Key::Slash);
    type_text(&mut h, "keyboard shortcuts");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 5);
    assert!(open(&mut h) && target(&h, "shortcuts:search").is_some());
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 5);
    starbase_design::about::open(&h.ctx);
    steps(&mut h, 2);
    keys(&mut h, Modifiers::COMMAND, Key::Slash);
    steps(&mut h, 5);
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 5);
    assert!(!open(&mut h) && target(&h, "shortcuts:search").is_none());
}

/// Rows whose key can't be judged here, and why.
const ELSEWHERE: &[(&str, &str)] = &[("File › Open (Ctrl+O)", "the page around WordCraft takes it: web.rs")];

/// All that a key may change: the document, what is selected, the view and the open windows.
fn seen(h: &mut Harness<'static, Win>) -> String {
    let format = h.state_mut().app.run("format.state", json!({})).unwrap_or_default();
    let Win { app, .. } = h.state();
    let doc = format!("{:?}{:?}{:?}", app.session.doc, app.session.sel, app.session.view);
    let dialog = app.dialog.is_some();
    let mut state = h.state_mut().state();
    if let Some(o) = state.as_object_mut() {
        o.remove("targets");
    }
    let copied = h.state().app.session.clipboard_text.clone();
    format!("{doc}{dialog}{copied}{format}{state}")
}

/// A line with a word selected, and something undone, so that every command has work to do.
fn ready() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    type_text(&mut h, "one two three");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    keys(&mut h, Modifiers::COMMAND, Key::B);
    keys(&mut h, Modifiers::COMMAND, Key::Z);
    keys(&mut h, Modifiers::COMMAND, Key::End);
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowLeft);
    h
}

#[test]
fn every_key_in_the_list_does_something() {
    let mut dead = Vec::new();
    for group in crate::shortcuts::groups(MENUS) {
        for row in group.rows {
            let shown = row.keys.join("+");
            // "Arrow keys" and "Left/Right" stand for several keys: press one of them.
            let pressed = shown.replace("Arrow keys", "Left").replace("Left/Right", "Left");
            let mut h = ready();
            // Not every move shows from the end of a selection.
            if ["Right", "End", "Delete"].iter().any(|k| pressed.ends_with(k)) {
                keys(&mut h, Modifiers::COMMAND, Key::Home);
            }
            let before = seen(&mut h);
            h.input_mut().events.extend(menus::press(&pressed).unwrap_or_else(|| panic!("no such key: {shown}")));
            steps(&mut h, 4);
            if seen(&mut h) == before {
                dead.push(format!("{} › {} ({shown})", group.title, row.name));
            }
        }
    }
    let known: Vec<String> = ELSEWHERE.iter().map(|(n, _)| (*n).to_string()).collect();
    assert_eq!(dead, known, "keys shown that do nothing");
}

#[test]
fn the_two_help_keys_do_what_their_rows_do() {
    let state = |h: &mut Harness<'static, Win>| -> Value {
        let s = h.state_mut().state();
        json!([s["dialogs"]["shortcuts"], s["cmdsearch"]["open"]])
    };
    for row in [&menus::SEARCH, &menus::SHORTCUTS] {
        let (mut a, mut b) = (window(1400.0), window(1400.0));
        let before = state(&mut a);
        a.input_mut().events.extend(menus::press(row.keys).unwrap());
        steps(&mut a, 4);
        menu(&mut b, &["Help", row.name]);
        steps(&mut b, 2);
        assert_eq!(state(&mut a), state(&mut b), "{}", row.name);
        assert_ne!(state(&mut a), before, "{}", row.name);
    }
}

/// The windows of ours that no menu row opens.
const NO_ROW: [&str; 2] = ["Custom colour", "New document"];
/// Rows this file doesn't run: they write a file or leave the document.
const NOT_RUN: [&str; 4] = ["stardocs.download", "stardocs.makeCopy", "stardocs.bin", "file."];
/// Must be among what the menus open, or the search for windows is blind.
const KNOWN: [&str; 13] = [
    "Settings",
    "Borders and shading",
    "Page border",
    "Page setup",
    "Document details",
    "Word, without names",
    "PDF, without names",
    "Link",
    "Name current version",
    "Restart numbering",
    "Word count",
    menus::SHORTCUTS.name,
    menus::ABOUT.name,
];

fn all_rows(items: &'static [Item], out: &mut Vec<(&'static str, &'static str, &'static str)>) {
    for i in items {
        match i {
            Item::Cmd(name, id, params, _) if !NOT_RUN.iter().any(|n| id.starts_with(n)) => out.push((name, id, params)),
            Item::Sub(_, inner) => all_rows(inner, out),
            _ => {}
        }
    }
}

/// "Kept" in a numbered list, and `row` opened over it. None when that opens no window of ours.
fn opened(row: (&str, &str, &str)) -> Option<Harness<'static, Win>> {
    let mut h = window(1400.0);
    type_text(&mut h, "Kept");
    crate::shell_tests::run(&mut h, "para.numbering", json!({}));
    let win = h.state_mut();
    if NO_ROW.contains(&row.0) {
        win.shell.open_window(row.0);
    } else {
        win.shell.row(&mut win.app, row.1, serde_json::from_str(row.2).unwrap());
    }
    steps(&mut h, 4);
    let modal = h.ctx.memory(|m| m.top_modal_layer()).is_some();
    // The menu search isn't a window over the text; it gives the keyboard back itself.
    let ours = modal && h.state().app.dialog.is_none() && !h.state().shell.searching();
    ours.then_some(h)
}

/// Every window the menus open, so a new one is tried by itself.
#[test]
fn what_is_typed_right_after_any_window_closes_is_all_in_the_text() {
    let mut rows = Vec::new();
    MENUS.iter().for_each(|(_, items)| all_rows(items, &mut rows));
    rows.extend(NO_ROW.map(|n| (n, "", "")));
    let (mut found, mut bad) = (Vec::new(), Vec::new());
    for row in rows {
        let Some(mut h) = opened(row) else { continue };
        found.push(row.0);
        let known = h.state().shell.over();
        type_text(&mut h, "w");
        // How many Escapes it takes: the first may only leave a box.
        let mut needed = 0;
        while needed < 5 && h.ctx.memory(|m| m.top_modal_layer()).is_some() {
            keys(&mut h, Modifiers::NONE, Key::Escape);
            needed += 1;
        }
        let mut h = opened(row).unwrap();
        type_text(&mut h, "w");
        for _ in 1..needed {
            keys(&mut h, Modifiers::NONE, Key::Escape);
        }
        // A letter for the window, the Escape and a letter for the text, all in one frame.
        let mut events = vec![Event::Text("w".into())];
        events.extend(menus::press("Escape").unwrap());
        events.push(Event::Text("a".into()));
        h.input_mut().events.extend(events);
        steps(&mut h, 1);
        for letter in ["b", "c", "d", "e", "f", "g", "h"] {
            h.input_mut().events.push(Event::Text(letter.into()));
            steps(&mut h, 1);
        }
        steps(&mut h, 3);
        let now = text(&mut h);
        if !known || h.state().shell.over() || !now.ends_with("Keptabcdefgh") {
            bad.push(format!("{}: known {known}, {needed} Escapes, text {now:?}", row.0));
        }
    }
    for name in KNOWN.into_iter().chain(NO_ROW) {
        assert!(found.contains(&name), "{name} did not open: {found:?}");
    }
    assert_eq!(bad, Vec::<String>::new());
}

/// Closed by Enter in its box: what came before it was the window's, what comes after it is the text's.
#[test]
fn enter_closes_a_window_and_the_next_letter_is_the_texts() {
    let mut h = opened(("Restart numbering", "stardocs.restartNumbering", "{}")).unwrap();
    let mut events = vec![Event::Text("2".into())];
    events.extend(menus::press("Enter").unwrap());
    events.push(Event::Text("a".into()));
    h.input_mut().events.extend(events);
    steps(&mut h, 1);
    h.input_mut().events.push(Event::Text("b".into()));
    steps(&mut h, 8);
    assert!(!h.state().shell.over());
    assert!(text(&mut h).ends_with("Keptab"), "{:?}", text(&mut h));
}
