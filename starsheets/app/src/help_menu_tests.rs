//! Card 639: Sheets' Help menu is the shared one, and its Keyboard shortcuts window lists keys that work.
use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_design::menus;

use crate::about_tests::{Sheet, sheet};
use crate::shell::{Item, MENUS, menu_icon_name};

/// Shared rows Sheets hasn't got, with the reason.
const MISSING: &[(&str, &str)] = &[];

#[test]
fn the_help_menu_is_the_shared_one() {
    let items = MENUS.iter().find(|(m, _)| *m == "Help").expect("a Help menu").1;
    let rows: Vec<menus::Seen> = items
        .iter()
        .map(|i| match i {
            Item::Cmd(name, _, keys) | Item::CmdWith(name, _, keys, _) => menus::Seen::Row { name, icon: menu_icon_name(name), keys },
            Item::Sub(name, _) => menus::Seen::Row { name, icon: menu_icon_name(name), keys: "" },
            Item::Sep => menus::Seen::Line,
        })
        .collect();
    let missing: Vec<&str> = MISSING.iter().map(|(n, _)| *n).collect();
    assert_eq!(menus::check("Sheets", "Help", &rows, &missing), Vec::<String>::new());
    for row in &rows {
        if let menus::Seen::Row { icon: Some(icon), .. } = row {
            assert!(crate::icons::has(icon), "no icon file {icon}");
        }
    }
}

/// The right-click menus and sheet tabs ask by the name alone, and keep the icons they had (the menu bar asks by
/// its menu too: `row_icon`).
#[test]
fn the_right_click_menus_keep_their_icons() {
    let has = |menu: &str, name: &str| match menu {
        "File" => !["Share", "Rename"].contains(&name),
        "Edit" => !["Paste without formatting", "Select all"].contains(&name),
        "Insert" => name != "Special characters",
        "Format" => ["Text", "Clear formatting"].contains(&name),
        _ => false,
    };
    for (menu, rows) in menus::ALL.iter().filter(|(m, _)| *m != "Help") {
        for s in *rows {
            assert_eq!(menu_icon_name(s.name), has(menu, s.name).then_some(s.icon), "{menu} › {}", s.name);
        }
    }
}

fn press(h: &mut Sheet, keys: &str) {
    let events = menus::press(keys).unwrap_or_else(|| panic!("no such key: {keys}"));
    h.input_mut().events.extend(events);
    h.run_steps(4);
}

fn type_text(h: &mut Sheet, t: &str) {
    h.event(Event::Text(t.into()));
    h.run_steps(2);
}

fn open(h: &Sheet) -> bool {
    crate::house::targets(&h.ctx).get("shortcuts:search").is_some()
}

fn book(h: &Sheet) -> String {
    serde_json::to_string(&*h.state().0.session.active().expect("a workbook").wb).expect("json")
}

#[test]
fn the_window_takes_the_keys_and_the_cells_get_them_again_after() {
    for by_menu in [false, true] {
        let mut h = sheet();
        let before = book(&h);
        if by_menu {
            h.get_by_label("Help").click();
            h.run_steps(3);
            h.get_by_label_contains(menus::SHORTCUTS.name).click();
            h.run_steps(4);
        } else {
            press(&mut h, menus::SHORTCUTS.keys);
        }
        assert!(open(&h), "by menu: {by_menu}");
        type_text(&mut h, "ctrl b");
        press(&mut h, "Enter");
        press(&mut h, "Ctrl+Alt+M");
        press(&mut h, "Ctrl+Shift+V");
        type_text(&mut h, "x");
        assert_eq!(book(&h), before, "nothing reached the cells; by menu: {by_menu}");
        assert!(h.state().0.editor.is_none());
        press(&mut h, "Escape");
        assert!(!open(&h));
        type_text(&mut h, "after");
        press(&mut h, "Enter");
        assert!(book(&h).contains("after"), "typing goes in the cell again; by menu: {by_menu}");
    }
}

#[test]
fn a_letter_right_after_the_key_is_the_search_boxs() {
    let mut h = sheet();
    let before = book(&h);
    h.input_mut().events.extend(menus::press(menus::SHORTCUTS.keys).expect("keys"));
    h.input_mut().events.push(Event::Text("bold".into()));
    h.run_steps(4);
    assert!(open(&h) && h.state().0.editor.is_none());
    assert_eq!(book(&h), before);
}

/// A user's picture: the list lay on top of Insert function.
#[test]
fn neither_help_key_opens_anything_over_a_window() {
    for keys in [menus::SHORTCUTS.keys, menus::SEARCH.keys] {
        for engine in [true, false] {
            let mut h = sheet();
            if engine {
                h.state_mut().0.open_dialog("insertFunction", json!({}));
            } else {
                starbase_design::about::open(&h.ctx);
            }
            h.run_steps(3);
            press(&mut h, keys);
            assert!(!open(&h) && !starbase_cmdsearch::last_state(&h.ctx).open, "{keys}, over the engine's: {engine}");
            h.state_mut().0.dialog = None;
            press(&mut h, "Escape");
            h.run_steps(6);
            assert!(!open(&h) && !starbase_cmdsearch::last_state(&h.ctx).open, "{keys}: nor when it has gone");
            press(&mut h, keys);
            assert!(open(&h) || starbase_cmdsearch::last_state(&h.ctx).open, "control: {keys} works now");
        }
    }
}

#[test]
fn it_opens_from_the_menu_search() {
    let mut h = sheet();
    press(&mut h, menus::SEARCH.keys);
    type_text(&mut h, "keyboard shortcuts");
    press(&mut h, "Enter");
    h.run_steps(5);
    assert!(open(&h));
}

/// Rows whose key can't be judged here, and why.
const ELSEWHERE: &[(&str, &str)] = &[
    ("File › Open (Ctrl+O)", "files.rs takes it, in the browser's page only"),
    ("View › Full screen (F11)", "the browser's own"),
    ("Tools › Suggestion controls › Smart Fill (Ctrl+Alt+Y)", "needs a column to fill: smartfill_quiet_tests presses it"),
    ("Grid › Next match (F3)", "opens the Find bar, which this window hasn't got: findstrip_tests presses it"),
];

/// All that a key may change: the workbook, what is selected, the open windows and what other parts of
/// the page are asked to do.
fn seen(h: &Sheet) -> String {
    let (app, ..) = h.state();
    let d = app.session.active().expect("a workbook");
    let asked = [crate::notes::COMMENT_REQUEST, crate::notes::REQUEST, crate::print::REQUEST]
        .map(|k| h.ctx.data(|m| m.get_temp::<bool>(egui::Id::unique(k))).is_some());
    let file = h.ctx.data(|m| m.get_temp::<String>(egui::Id::unique("starsheets_files_request")));
    let compact = h.ctx.data(|m| m.get_temp::<bool>(egui::Id::unique(crate::shell::COMPACT_STATE)));
    let windows = (app.dialog.as_ref().map(|d| d.name.clone()), app.message.is_some(), app.editor.is_some(), open(h));
    let copied = app.session.clipboard.as_ref().map(|c| (c.cut, c.range));
    format!("{}{:?}{copied:?}{asked:?}{file:?}{compact:?}{windows:?}{}", book(h), d.selection, starbase_cmdsearch::last_state(&h.ctx).open)
}

/// Some filled cells, a bold one picked, one thing undone.
fn ready() -> Sheet {
    let mut h = sheet();
    let s = &mut h.state_mut().0.session;
    for (cell, v) in [("A1", "1"), ("B2", "two"), ("C3", "3"), ("A5", "x")] {
        s.execute("cell.set", json!({"cell": cell, "input": v})).expect("cell.set");
    }
    s.execute("selection.set", json!({"range": "B2"})).expect("select");
    s.execute("home.bold", json!({})).expect("bold");
    s.execute("cell.set", json!({"cell": "A6", "input": "y"})).expect("cell.set");
    s.execute("edit.undo", json!({})).expect("undo");
    h.run_steps(2);
    h
}

#[test]
fn every_key_in_the_list_does_something() {
    let mut dead = Vec::new();
    for group in crate::shortcuts::groups() {
        for row in group.rows {
            let keys = row.keys.join("+");
            let mut h = ready();
            if row.name.ends_with("with what you typed") {
                type_text(&mut h, "typed");
            }
            let before = seen(&h);
            press(&mut h, &keys);
            if seen(&h) == before {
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
        let (mut a, mut b) = (sheet(), sheet());
        let state = |h: &Sheet| (open(h), starbase_cmdsearch::last_state(&h.ctx).open);
        press(&mut a, row.keys);
        b.get_by_label("Help").click();
        b.run_steps(3);
        b.get_by_label_contains(row.name).click();
        b.run_steps(4);
        assert_eq!(state(&a), state(&b), "{}", row.name);
        assert_ne!(state(&a), (false, false), "{}", row.name);
    }
}

/// While a cell is being typed in: nothing is typed or lost, and the cell goes on where it was.
#[test]
fn a_cell_being_typed_in_goes_on_after_the_window() {
    let mut h = sheet();
    type_text(&mut h, "ab");
    assert!(h.state().0.editor.is_some(), "control: a cell is being typed in");
    press(&mut h, menus::SHORTCUTS.keys);
    type_text(&mut h, "zz");
    h.key_press_modifiers(Modifiers::NONE, Key::Escape);
    h.run_steps(5);
    type_text(&mut h, "cd");
    press(&mut h, "Enter");
    let all = book(&h);
    assert!(all.contains("abcd") && !all.contains("zz"), "{all}");
}
