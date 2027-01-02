//! Card 639: Slides' Help menu is the shared one, with the Keyboard shortcuts window the other apps have.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::Event;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use starbase_design::menus;

use crate::shell::Shell;
use crate::shell_tests::{FakeDrive, State, harness_on_server};

pub(crate) type Deck = Harness<'static, (State, FakeDrive)>;

/// Frames with the input going first through our own keys and then DeckCraft's, as in the browser.
pub(crate) fn steps(h: &mut Deck, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        let ctx = h.ctx.clone();
        let State { app, shell } = &mut h.state_mut().0;
        shell.show_start.before(app, &ctx, &mut raw);
        shell.help_keys(app, &ctx, &mut raw.events);
        app.raw_input_hook(&ctx, &mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

pub(crate) fn press(h: &mut Deck, keys: &str) {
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

pub(crate) fn slides(h: &Deck) -> String {
    let d = h.state().0.app.session.active().unwrap();
    format!("{:?} {:?}", d.doc.slides.iter().map(|s| (&s.shapes, s.hidden)).collect::<Vec<_>>(), d.selection)
}

/// An editor's deck with two slides and a shape picked on the second.
pub(crate) fn ready() -> Deck {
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

/// Rows whose key can't be judged here, and why. Nothing in this card's tests presses them.
const ELSEWHERE: &[(&str, &str)] =
    &[("File › Open (Ctrl+O)", "web.rs takes it; the browser script presses it"), ("View › Full screen (F11)", "the browser's own window")];

/// All that a key may change: the slides, what is selected, the view, the open windows, what was copied, whether
/// the menus are shown and how often Version history was opened.
fn seen(h: &mut Deck) -> String {
    let format = h.state_mut().0.app.session.execute("format.state", &json!({})).unwrap_or_default();
    let app = &h.state().0.app;
    let copied = app.session.clipboard.shapes.len();
    let view = (serde_json::to_value(app.ui.view).unwrap_or_default(), app.ui.notes, app.show.is_some(), app.ui.zoom, app.backstage_open());
    let dialog = app.dialog.as_ref().map(|d| d.id.clone());
    let state = shell(h).state(app, None);
    let bars = (state["compact"].clone(), state["comment"].clone(), shell(h).find.is_open(), shell(h).print.is_open(), h.state().1.histories.get());
    format!("{}{format}{view:?}{dialog:?}{copied}{bars:?}{}{}", slides(h), open(h), searching(h))
}

/// `ready`, with words in two shapes on the slide, and picked what the row is for.
pub(crate) fn ready_for(row: &str) -> Deck {
    let mut h = ready();
    let app = &mut h.state_mut().0.app;
    app.run("text.set", json!({"text": "Some words"})).unwrap();
    app.run("shape.insert", json!({"preset": "rect", "rect": [80, 60, 120, 80]})).unwrap();
    app.run("text.set", json!({"text": "More words"})).unwrap();
    let ids: Vec<_> = {
        let d = app.session.active().unwrap();
        d.doc.slides[d.selection.slide].shapes.iter().map(|s| s.id.0).collect()
    };
    let (back, front) = (ids[ids.len() - 2], ids[ids.len() - 1]);
    let row = row.rsplit(" › ").next().unwrap();
    let picked = match row {
        "Bring to front" | "Bring forward" => json!([back]),
        "Send to back" | "Send backward" => json!([front]),
        _ => json!([back, front]),
    };
    app.run("edit.select", json!({"ids": picked})).unwrap();
    match row {
        "Ungroup" => app.run("arrange.group", json!({})).map(drop),
        "Clear formatting" => app.run("format.bold", json!({"on": true})).map(drop),
        // Everything but this stands on the left already.
        "Left" => app.run("format.alignRight", json!({})).map(drop),
        // The keys of the list of slides; the deck's last slide is the one chosen.
        "Duplicate the chosen slides" | "Choose the slide above too" => app.run("view.sorter", json!({})).map(drop),
        "Choose the slide below too" => app.run("view.sorter", json!({})).and_then(|_| app.run("slide.go", json!({"index": 0}))).map(drop),
        _ => Ok(()),
    }
    .unwrap();
    steps(&mut h, 3);
    h
}

#[test]
fn every_key_in_the_list_does_something() {
    let mut dead = Vec::new();
    for group in crate::shell::shortcut_groups() {
        for row in group.rows {
            let keys = row.keys.join("+");
            let mut h = ready_for(&row.name);
            // Something to undo and to redo, to paste, and a slide to go to on both sides.
            match keys.as_str() {
                "Ctrl+Y" => press(&mut h, "Ctrl+Z"),
                "Ctrl+V" | "Ctrl+Shift+V" => press(&mut h, "Ctrl+C"),
                "Page Down" | "Page Up" => {
                    press(&mut h, "Escape");
                    if keys == "Page Down" {
                        press(&mut h, "Page Up");
                    }
                }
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

/// The keys of the list of slides stand in no menu under what they do there.
#[test]
fn the_window_names_the_keys_of_the_list_of_slides() {
    let groups = crate::shell::shortcut_groups();
    let rows = &groups.iter().find(|g| g.title == "Slide").unwrap().rows;
    for (name, keys) in
        [("Duplicate the chosen slides", "Ctrl+D"), ("Choose the slide above too", "Shift+↑"), ("Choose the slide below too", "Shift+↓")]
    {
        assert!(rows.iter().any(|r| r.name == name && r.keys.join("+") == keys), "{name}");
    }
}

/// A key in the list isn't also the browser's (Ctrl+G opened its find bar, and that got what was typed next).
#[test]
fn the_browser_leaves_the_listed_keys_to_the_slides() {
    // The clipboard comes with the browser's own keys; its zoom stays the reader's.
    let theirs = ["Ctrl+X", "Ctrl+C", "Ctrl+V", "Ctrl+Shift+V", "Ctrl++", "Ctrl+-"];
    for row in crate::shell::shortcut_groups().iter().flat_map(|g| &g.rows) {
        let keys = row.keys.join("+");
        let Some(name) = row.keys.last().filter(|_| keys.starts_with("Ctrl")) else { continue };
        let code = match name.as_str() {
            "." => "Period",
            "," => "Comma",
            "/" => "Slash",
            "↑" => "ArrowUp",
            "↓" => "ArrowDown",
            other => other,
        };
        let (alt, shift) = (keys.contains("Alt"), keys.contains("Shift"));
        assert_eq!(crate::menu_keys::ours(name, code, true, alt, shift), !theirs.contains(&keys.as_str()), "{keys}");
        assert!(!crate::menu_keys::ours(name, code, false, false, shift), "typing {name}");
        // Ctrl+Alt is AltGr on many keyboards, where it types € and @: of those only the comment key is ours.
        assert_eq!(crate::menu_keys::ours(name, code, true, true, false), name == "M", "AltGr+{name}");
    }
    for key in ["e", "q", "x", "f", "m", "l"] {
        assert!(!crate::menu_keys::ours(key, "", true, true, true), "AltGr+Shift+{key}");
    }
    // Where AltGr+M types a letter, the browser says that letter, and it stays typing.
    assert!(!crate::menu_keys::ours("µ", "KeyM", true, true, false));
}

/// The key does the command its row names, not just something.
#[test]
fn a_key_does_what_its_row_does() {
    for (row, id, keys) in [
        ("New slide", "slide.new", "Ctrl+M"),
        ("Left", "format.alignLeft", "Ctrl+Shift+L"),
        ("Centre", "format.alignCenter", "Ctrl+Shift+E"),
        ("Right", "format.alignRight", "Ctrl+Shift+R"),
        ("Justified", "format.justify", "Ctrl+Shift+J"),
        ("Bring to front", "arrange.bringToFront", "Ctrl+Shift+↑"),
        ("Bring forward", "arrange.bringForward", "Ctrl+↑"),
        ("Send backward", "arrange.sendBackward", "Ctrl+↓"),
        ("Send to back", "arrange.sendToBack", "Ctrl+Shift+↓"),
        ("Strikethrough", "format.strikethrough", "Ctrl+Shift+X"),
        ("Group", "arrange.group", "Ctrl+G"),
        ("Ungroup", "arrange.ungroup", "Ctrl+Shift+G"),
    ] {
        let (mut by_key, mut by_row) = (ready_for(row), ready_for(row));
        let before = slides(&by_key);
        press(&mut by_key, keys);
        by_row.state_mut().0.app.run(id, json!({})).unwrap();
        steps(&mut by_row, 4);
        assert_eq!(slides(&by_key), slides(&by_row), "{keys}");
        assert_ne!(slides(&by_key), before, "{keys}");
    }
}

#[test]
fn the_keys_of_the_menus_leave_words_and_windows_alone() {
    // While words are edited Ctrl+arrow goes by paragraph and the shapes keep their order.
    let mut h = ready_for("Bring forward");
    h.state_mut().0.app.run("text.edit", json!({})).unwrap();
    steps(&mut h, 2);
    let order = |h: &Deck| {
        let d = h.state().0.app.session.active().unwrap();
        d.doc.slides[d.selection.slide].shapes.iter().map(|s| s.id).collect::<Vec<_>>()
    };
    let before = order(&h);
    press(&mut h, "Ctrl+↑");
    press(&mut h, "Ctrl+Shift+↑");
    assert_eq!(order(&h), before);
    // Under the shortcuts window no key reaches the slides.
    let mut h = ready();
    let before = slides(&h);
    press(&mut h, menus::SHORTCUTS.keys);
    press(&mut h, "Ctrl+M");
    assert!(open(&h));
    assert_eq!(slides(&h), before);
    // Who may only look changes nothing.
    let mut h = harness_on_server(true);
    let before = slides(&h);
    press(&mut h, "Ctrl+M");
    assert_eq!(slides(&h), before);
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

/// Our windows that can lie over the slides, and how each is opened.
pub(crate) const WINDOWS: &[(&str, fn(&mut Deck))] = &[
    ("Share", |h| *h.state().1.window.borrow_mut() = Some(String::new())),
    ("New presentation", |h| h.state_mut().0.shell.open_new("ann/Home projects", "ann")),
    ("About", |h| starbase_design::about::open(&h.ctx)),
    ("Keyboard shortcuts", |h| press(h, menus::SHORTCUTS.keys)),
    ("Search the menus", |h| press(h, menus::SEARCH.keys)),
    ("Print", |h| press(h, menus::PRINT.keys)),
];

/// Two shapes picked, and `name` open over them.
fn under(name: &str) -> Deck {
    let mut h = ready_for("Group");
    let (_, open_it) = WINDOWS.iter().find(|(n, _)| *n == name).unwrap();
    open_it(&mut h);
    steps(&mut h, 4);
    assert!(over(&h), "control: {name} is open");
    h
}

fn over(h: &Deck) -> bool {
    h.ctx.memory(|m| m.top_modal_layer()).is_some()
}

/// No box has the keyboard, as after a click beside it.
fn no_box(h: &Deck) {
    h.ctx.memory_mut(|m| m.focused().inspect(|id| m.surrender_focus(*id)));
}

const STRAY: [&str; 8] = ["Ctrl+M", "Ctrl+G", "Ctrl+Shift+L", "Ctrl+↑", "Ctrl+D", "Ctrl+X", "Ctrl+V", "Delete"];

#[test]
fn the_slides_get_no_keys_under_any_window_of_ours() {
    for (name, _) in WINDOWS {
        let mut h = under(name);
        let before = slides(&h);
        for keys in STRAY {
            no_box(&h);
            press(&mut h, keys);
            assert!(slides(&h) == before, "{keys} under {name}");
        }
        no_box(&h);
        type_text(&mut h, "z");
        assert!(slides(&h) == before, "a letter under {name}");
        assert!(over(&h), "{name} is still there");
        for _ in 0..3 {
            if over(&h) {
                press(&mut h, "Escape");
            }
        }
        assert!(!over(&h), "Escape closes {name}");
        assert!(slides(&h) == before, "closing {name}");
        press(&mut h, "Ctrl+M");
        assert!(slides(&h) != before, "control: the keys work again after {name}");
    }
}

/// Somebody fast: a key in the frame of the Escape, or in the one after it, is the slides', and once.
#[test]
fn a_key_right_after_a_window_closes_is_the_slides() {
    for (name, _) in WINDOWS {
        for together in [true, false] {
            let mut h = under(name);
            let count = |h: &Deck| h.state().0.app.session.active().unwrap().doc.slides.len();
            let before = count(&h);
            let mut events = menus::press("Escape").unwrap();
            if together {
                events.extend(menus::press("Ctrl+M").unwrap());
            }
            h.input_mut().events.extend(events);
            steps(&mut h, 1);
            if !together {
                h.input_mut().events.extend(menus::press("Ctrl+M").unwrap());
            }
            steps(&mut h, 6);
            assert!(!over(&h), "{name}");
            assert_eq!(count(&h), before + 1, "{name}, in one frame: {together}");
        }
    }
}

#[test]
fn a_box_in_a_window_gets_what_is_typed_and_the_slides_do_not() {
    let mut h = under("Share");
    let before = slides(&h);
    h.get_by_label("Add people").focus();
    steps(&mut h, 2);
    type_text(&mut h, "bob");
    press(&mut h, "Ctrl+V");
    press(&mut h, "Backspace");
    assert_eq!(h.state().1.window.borrow().as_deref(), Some("bobpaste"));
    // A letter and the Escape after it in one frame: the letter was the window's.
    let mut events = vec![Event::Text("z".into())];
    events.extend(menus::press("Escape").unwrap());
    h.input_mut().events.extend(events);
    steps(&mut h, 6);
    assert!(!over(&h));
    assert!(slides(&h) == before);
}

/// The print screen covers the slides, so no key may change them there.
#[test]
fn the_print_screen_gets_no_keys_that_change_the_slides() {
    let mut h = ready_for("Group");
    press(&mut h, "Ctrl+P");
    let open = |h: &Deck| h.state().0.shell.print.is_open();
    assert!(open(&h) && !h.state().0.app.backstage_open(), "control: our screen, not DeckCraft's page");
    let before = slides(&h);
    for keys in STRAY {
        no_box(&h);
        press(&mut h, keys);
        assert!(slides(&h) == before, "{keys}");
    }
    type_text(&mut h, "z");
    assert!(slides(&h) == before, "a letter");
    assert!(open(&h), "the screen is still there");
    press(&mut h, "Escape");
    assert!(!open(&h), "Escape goes back");
    press(&mut h, "Ctrl+M");
    assert!(slides(&h) != before, "control: the key works again");
}
