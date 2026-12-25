//! Card 639: Slides' Help menu is the shared one, with the Keyboard shortcuts window the other apps have.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::Event;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use starbase_design::menus;

use crate::shell::{Item, MENUS, Shell, menu_icon};
use crate::shell_tests::{FakeDrive, State, harness_on_server};

type Deck = Harness<'static, (State, FakeDrive)>;

/// Shared rows Slides hasn't got, with the reason.
const MISSING: &[(&str, &str)] = &[];

#[test]
fn the_help_menu_is_the_shared_one() {
    let (_, items) = MENUS.iter().find(|(m, _)| *m == "Help").unwrap();
    let rows: Vec<menus::Seen> = items
        .iter()
        .map(|i| match i {
            Item::Cmd(name, id, _, keys) => menus::Seen::Row { name, icon: menu_icon(id, name), keys },
            Item::Sep => menus::Seen::Line,
            _ => panic!("a row this check doesn't know"),
        })
        .collect();
    let missing: Vec<&str> = MISSING.iter().map(|(n, _)| *n).collect();
    assert_eq!(menus::check("Help", &rows, &missing), Vec::<String>::new());
    for row in &rows {
        if let menus::Seen::Row { icon: Some(icon), .. } = row {
            assert!(crate::icons::has(icon), "no icon file {icon}");
        }
    }
}

/// Frames with the input going first through our own keys and then DeckCraft's, as in the browser.
fn steps(h: &mut Deck, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        let ctx = h.ctx.clone();
        let State { app, shell } = &mut h.state_mut().0;
        shell.help_keys(app, &ctx, &mut raw.events);
        app.raw_input_hook(&ctx, &mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn press(h: &mut Deck, keys: &str) {
    let events = menus::press(keys).unwrap_or_else(|| panic!("no such key: {keys}"));
    h.input_mut().events.extend(events);
    steps(h, 4);
}

fn type_text(h: &mut Deck, t: &str) {
    h.input_mut().events.push(Event::Text(t.into()));
    steps(h, 2);
}

fn shell(h: &Deck) -> &Shell {
    &h.state().0.shell
}

/// The window is on the screen, not only asked for.
fn open(h: &Deck) -> bool {
    shell(h).shortcuts.open && h.query_by_label("Close the list").is_some()
}

fn searching(h: &Deck) -> bool {
    starbase_cmdsearch::last_state(&h.ctx).open
}

fn slides(h: &Deck) -> String {
    let d = h.state().0.app.session.active().unwrap();
    format!("{:?} {:?}", d.doc.slides.iter().map(|s| (&s.shapes, s.hidden)).collect::<Vec<_>>(), d.selection)
}

/// An editor's deck with two slides and a shape picked on the second.
fn ready() -> Deck {
    let mut h = harness_on_server(false);
    let app = &mut h.state_mut().0.app;
    app.run("slide.new", json!({})).unwrap();
    app.run("shape.insert", json!({"preset": "rect", "rect": [40, 40, 120, 80]})).unwrap();
    steps(&mut h, 3);
    h
}

#[test]
fn ctrl_slash_opens_it_and_the_slide_gets_no_keys() {
    let mut h = ready();
    let before = slides(&h);
    press(&mut h, menus::SHORTCUTS.keys);
    assert!(open(&h));
    type_text(&mut h, "zz");
    for keys in ["Delete", "Ctrl+M", "Ctrl+D", "Enter", "Page Up", "Ctrl+X"] {
        press(&mut h, keys);
    }
    assert_eq!(slides(&h), before, "the slide is as it was, the shape still picked");
    press(&mut h, "Escape");
    assert!(!open(&h));
    assert_eq!(slides(&h), before, "Esc closed the window and did nothing else");
    press(&mut h, "Delete");
    assert_ne!(slides(&h), before, "the slide has the keys again");
}

#[test]
fn what_is_typed_in_the_same_frame_waits_for_the_window() {
    let mut h = ready();
    let before = slides(&h);
    let mut events = menus::press(menus::SHORTCUTS.keys).unwrap();
    events.push(Event::Text("nothing has this name".into()));
    h.input_mut().events.extend(events);
    steps(&mut h, 4);
    assert!(open(&h));
    assert!(h.query_by_label("No shortcuts match your search.").is_some(), "it is in the search box");
    assert_eq!(slides(&h), before);
    let mut events = menus::press("Escape").unwrap();
    events.extend(menus::press("Delete").unwrap());
    h.input_mut().events.extend(events);
    steps(&mut h, 4);
    assert!(!open(&h));
    assert_ne!(slides(&h), before, "a key after the Esc is the slide's");
}

#[test]
fn neither_help_key_opens_anything_over_a_window() {
    for keys in [menus::SHORTCUTS.keys, menus::SEARCH.keys] {
        for engine in [true, false] {
            let mut h = ready();
            if engine {
                h.state_mut().0.app.run("app.dialog", json!({"id": "table"})).unwrap();
            } else {
                starbase_design::about::open(&h.ctx);
            }
            steps(&mut h, 3);
            press(&mut h, keys);
            assert!(!open(&h) && !searching(&h), "{keys}, over the engine's: {engine}");
            h.state_mut().0.app.dialog = None;
            press(&mut h, "Escape");
            steps(&mut h, 6);
            assert!(!open(&h) && !searching(&h), "{keys}: nor when it has gone");
            press(&mut h, keys);
            assert!(open(&h) || searching(&h), "control: {keys} works now");
        }
    }
}

#[test]
fn nothing_opens_in_a_show_nor_after_it() {
    for keys in [menus::SHORTCUTS.keys, menus::SEARCH.keys] {
        let mut h = ready();
        h.state_mut().0.app.run("show.fromStart", json!({})).unwrap();
        steps(&mut h, 2);
        assert!(h.state().0.app.show.is_some(), "control: the show runs");
        press(&mut h, keys);
        h.state_mut().0.app.show = None;
        steps(&mut h, 5);
        assert!(!open(&h) && !searching(&h), "{keys}");
    }
}

/// A viewer may look the keys up too, by the menu and by the key.
#[test]
fn a_viewer_can_open_it() {
    for by_menu in [true, false] {
        let mut h = harness_on_server(true);
        if by_menu {
            h.get_by_label("Help").click();
            steps(&mut h, 3);
            let row = h.get_by_label_contains(menus::SHORTCUTS.name);
            assert!(!row.accesskit_node().is_disabled());
            row.click();
            steps(&mut h, 4);
        } else {
            press(&mut h, menus::SHORTCUTS.keys);
        }
        assert!(open(&h), "by menu: {by_menu}");
    }
}

#[test]
fn it_opens_from_the_menu_search_and_while_the_file_loads() {
    assert!(crate::waiting::works_without("slides.shortcuts"));
    let mut h = ready();
    press(&mut h, menus::SEARCH.keys);
    type_text(&mut h, "keyboard shortcuts");
    press(&mut h, "Enter");
    steps(&mut h, 5);
    assert!(open(&h) && !searching(&h));
}

/// Rows whose key can't be judged here, and why. The browser script presses these.
const ELSEWHERE: &[(&str, &str)] = &[];

/// All that a key may change: the slides, what is selected, the view and the open windows.
fn seen(h: &mut Deck) -> String {
    let format = h.state_mut().0.app.session.execute("format.state", &json!({})).unwrap_or_default();
    let app = &h.state().0.app;
    let view = (serde_json::to_value(app.ui.view).unwrap_or_default(), app.ui.notes, app.show.is_some(), app.ui.zoom);
    let dialog = app.dialog.as_ref().map(|d| d.id.clone());
    format!("{}{format}{view:?}{dialog:?}{}{}", slides(h), open(h), searching(h))
}

#[test]
fn every_key_in_the_list_does_something() {
    let mut dead = Vec::new();
    for group in crate::shell::shortcut_groups() {
        for row in group.rows {
            let keys = row.keys.join("+");
            let mut h = ready();
            // Something to undo and to redo, to paste, and a slide to go to on both sides.
            match keys.as_str() {
                "Ctrl+Y" => press(&mut h, "Ctrl+Z"),
                "Ctrl+V" | "Ctrl+Shift+V" => press(&mut h, "Ctrl+C"),
                "Page Down" => press(&mut h, "Page Up"),
                _ => {}
            }
            let before = seen(&mut h);
            press(&mut h, &keys);
            if seen(&mut h) == before {
                dead.push(format!("{} › {} ({keys})", group.title, row.name));
            }
        }
    }
    let known: Vec<String> = ELSEWHERE.iter().map(|(n, _)| (*n).to_string()).collect();
    assert_eq!(dead, known, "keys shown that do nothing");
}

#[test]
fn the_two_help_keys_do_what_their_rows_do() {
    for row in [&menus::SEARCH, &menus::SHORTCUTS] {
        let (mut a, mut b) = (ready(), ready());
        press(&mut a, row.keys);
        b.get_by_label("Help").click();
        steps(&mut b, 3);
        b.get_by_label_contains(row.name).click();
        steps(&mut b, 4);
        assert_eq!((open(&a), searching(&a)), (open(&b), searching(&b)), "{}", row.name);
        assert!(open(&a) != searching(&a), "{}", row.name);
    }
}
