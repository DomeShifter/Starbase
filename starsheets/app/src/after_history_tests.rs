//! Card 639: version history takes the whole window, so the box that was being typed in isn't drawn meanwhile.
//! Closing it gives the keyboard back to that box, whichever it was; never to the cells under it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;
use starbase_design::menus;

use crate::shell::{self, SaveState, SaveStatus};

const HISTORY: &str = "Ctrl+Alt+Shift+H";
const HELD: &str = "what A1 held";

struct Page {
    app: SheetApp,
    shell: shell::Shell,
    find: crate::findreplace::FindReplace,
    notes: crate::notes::Notes,
    keys: crate::input::Router,
    history: crate::versions::History,
}
type Sheets = Harness<'static, Page>;

/// The page as web.rs draws it, with words in A1, where the cell pointer is.
fn page() -> Sheets {
    let mut session = gridcraft_engine::Session::new();
    session.new_workbook();
    session.execute("cell.set", json!({"cell": "A1", "input": HELD})).unwrap();
    let mut app = SheetApp::new(session, Services::default());
    app.ui.sheets_keys = true;
    let start = Page {
        app,
        shell: Default::default(),
        find: Default::default(),
        notes: Default::default(),
        keys: Default::default(),
        history: Default::default(),
    };
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut Page| {
            let ctx = ui.ctx().clone();
            egui_extras::install_image_loaders(&ctx);
            p.app.logic(&ctx);
            if ctx.data_mut(|m| m.remove_temp::<String>(egui::Id::unique("starsheets_files_request"))).as_deref() == Some("versions") {
                p.history.show(&ctx);
            }
            if p.history.open {
                return p.history.over(&mut p.app, ui);
            }
            let focus = ctx.memory(|m| m.focused());
            p.history.page_paste(&ctx);
            p.shell.ui(&mut p.app, ui);
            let focus = p.find.ui(&mut p.app, ui, focus);
            p.history.page_keys(&ctx);
            p.keys.before_grid(&ctx, focus);
            p.app.ui(ui);
            p.keys.after_grid(&ctx);
            p.find.after_page(&mut p.app, &ctx);
            p.notes.intercept(&mut p.app, &ctx);
            p.notes.ui(&mut p.app, ui);
            p.keys.end_frame(&ctx);
        },
        start,
    );
    h.run_steps(4);
    h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique(shell::CAN_SHARE), true));
    shell::set_save_status(&h.ctx, Some(SaveStatus::new(SaveState::Saved, "")));
    h.run_steps(2);
    h
}

fn press(h: &mut Sheets, keys: &str) {
    h.input_mut().events.extend(menus::press(keys).unwrap_or_else(|| panic!("no such key: {keys}")));
    h.run_steps(4);
}

/// Letter by letter, a frame each, as a person types.
fn type_text(h: &mut Sheets, t: &str) {
    for c in t.chars() {
        h.event(Event::Text(c.into()));
        h.step();
    }
    h.run_steps(2);
}

/// Opens history by its key and leaves it by Escape, not waiting for anything after that.
fn history_and_back(h: &mut Sheets) {
    press(h, HISTORY);
    assert!(h.state().history.open, "the key opens history");
    h.key_press(Key::Escape);
    h.step();
    h.step();
    assert!(!h.state().history.open, "Escape closes it");
}

/// What the box with the keyboard holds; `None` when no box has it.
fn in_box(h: &Sheets) -> Option<String> {
    use egui::accesskit::Role;
    let boxes = h.get_all_by(|n| matches!(n.role(), Role::TextInput | Role::MultilineTextInput | Role::SearchInput));
    boxes.into_iter().find(|n| n.accesskit_node().is_focused()).map(|n| n.accesskit_node().value().unwrap_or_default())
}

fn a1(h: &Sheets) -> String {
    let d = h.state().app.session.active().unwrap();
    let a1 = gridcraft_engine::core::CellRef::new(0, 0);
    d.wb.sheets[0].cell(a1).map(|c| format!("{:?}", c.value)).unwrap_or_default()
}

fn untouched(h: &Sheets, name: &str) {
    assert!(h.state().app.editor.is_none(), "{name}: no cell is being typed in");
    assert!(a1(h).contains(HELD), "{name}: A1 holds {}", a1(h));
}

/// A name, and what puts the keyboard in that box.
type Boxed = (&'static str, fn(&mut Sheets));

const BOXES: [Boxed; 4] = [
    ("comment", |h| press(h, "Ctrl+Alt+M")),
    ("note", |h| press(h, "Shift+F2")),
    ("file name", |h| {
        let ctx = h.ctx.clone();
        shell::run_entry(&mut h.state_mut().app, &ctx, "panel:rename");
        h.run_steps(4);
    }),
    ("Find bar", |h| press(h, "Ctrl+F")),
];

#[test]
fn typing_goes_on_in_the_box_it_was_in() {
    for (name, open) in BOXES {
        let mut h = page();
        open(&mut h);
        type_text(&mut h, "abc");
        assert_eq!(in_box(&h).as_deref(), Some("abc"), "{name}: control");
        history_and_back(&mut h);
        type_text(&mut h, "xyz");
        assert_eq!(in_box(&h).as_deref(), Some("abcxyz"), "{name}");
        untouched(&h, name);
    }
}

/// In the middle of the words, where it was; and twice in a row.
#[test]
fn it_goes_on_at_the_same_place() {
    for (name, open) in BOXES {
        let mut h = page();
        open(&mut h);
        type_text(&mut h, "abc");
        press(&mut h, "←");
        for _ in 0..2 {
            history_and_back(&mut h);
            type_text(&mut h, "x");
        }
        assert_eq!(in_box(&h).as_deref(), Some("abxxc"), "{name}");
        untouched(&h, name);
    }
}

#[test]
fn typing_goes_on_in_the_cell() {
    let mut h = page();
    type_text(&mut h, "half a wor");
    history_and_back(&mut h);
    type_text(&mut h, "d");
    press(&mut h, "Enter");
    assert!(a1(&h).contains("half a word"), "{}", a1(&h));
}

/// Opens history while a box is typed in, takes every box away and leaves history again.
fn box_gone(open: fn(&mut Sheets)) -> Sheets {
    let mut h = page();
    open(&mut h);
    type_text(&mut h, "abc");
    press(&mut h, HISTORY);
    let ctx = h.ctx.clone();
    let p = h.state_mut();
    (p.notes, p.shell) = Default::default();
    p.find.close(&ctx);
    h.key_press(Key::Escape);
    h.step();
    h
}

/// Ctrl+V, and Ctrl+Shift+V (values only), which Sheets takes before the cells do.
fn paste(h: &mut Sheets, held: Modifiers) {
    h.input_mut().modifiers = held;
    h.event(Event::Paste("pasted".into()));
    h.run_steps(2);
    h.input_mut().modifiers = Modifiers::NONE;
    h.run_steps(1);
}

#[test]
fn letters_right_after_history_do_not_reach_the_cells_either() {
    for (name, open) in BOXES {
        for wait in 0..6 {
            let mut h = box_gone(open);
            for _ in 0..wait {
                h.step();
            }
            type_text(&mut h, "xyz");
            h.key_press(Key::Enter);
            h.run_steps(4);
            assert!(!h.state().history.open);
            untouched(&h, &format!("{name}, {wait} frames"));
            let mut h = box_gone(open);
            for _ in 0..wait {
                h.step();
            }
            paste(&mut h, Modifiers::COMMAND | Modifiers::SHIFT);
            h.run_steps(4);
            untouched(&h, &format!("{name}, pasted after {wait} frames"));
        }
    }
}

/// Values only go into the cells once they are meant: the control for the pasting here.
#[test]
fn after_a_press_on_an_arrow_values_only_goes_into_the_cells() {
    let mut h = box_gone(BOXES[0].1);
    h.run_steps(10);
    h.key_press(Key::ArrowDown);
    h.run_steps(2);
    paste(&mut h, Modifiers::COMMAND | Modifiers::SHIFT);
    let d = h.state().app.session.active().unwrap();
    let a2 = gridcraft_engine::core::CellRef::new(1, 0);
    assert!(d.wb.sheets[0].cell(a2).is_some_and(|c| format!("{:?}", c.value).contains("pasted")));
}

#[test]
fn history_opened_twice_still_keeps_the_letters_from_the_cells() {
    for (name, open) in BOXES {
        for wait in [0, 1, 2, 10] {
            let mut h = box_gone(open);
            for _ in 0..wait {
                h.step();
            }
            history_and_back(&mut h);
            type_text(&mut h, "xyz");
            h.run_steps(10);
            type_text(&mut h, "more");
            untouched(&h, &format!("{name}, {wait} frames"));
        }
    }
}

/// Deleted with its cell, say, while history stood over it.
#[test]
fn letters_for_a_box_that_is_gone_go_nowhere() {
    for (name, open) in BOXES {
        let mut h = box_gone(open);
        h.run_steps(2);
        type_text(&mut h, "xyz");
        h.run_steps(20);
        type_text(&mut h, "more");
        for key in [Key::Delete, Key::Backspace, Key::Enter] {
            h.key_press(key);
            h.run_steps(2);
        }
        paste(&mut h, Modifiers::COMMAND);
        paste(&mut h, Modifiers::COMMAND | Modifiers::SHIFT);
        assert_eq!(in_box(&h), None, "{name}");
        untouched(&h, name);
        // A press on a cell, or going to another one, says that the cells are meant now.
        h.key_press(Key::ArrowDown);
        h.run_steps(2);
        type_text(&mut h, "new");
        assert_eq!(h.state().app.editor.as_ref().map(|e| e.text.as_str()), Some("new"), "{name}");
        assert!(a1(&h).contains(HELD), "{name}");
    }
}

/// Nothing was being typed: the cells have the keyboard, as before history.
#[test]
fn without_a_box_the_cells_have_the_keyboard() {
    let mut h = page();
    history_and_back(&mut h);
    type_text(&mut h, "new");
    assert_eq!(h.state().app.editor.as_ref().map(|e| e.text.as_str()), Some("new"));
}

/// The menu search was only the way there; it isn't open any more.
#[test]
fn found_by_the_menu_search_the_cells_have_the_keyboard() {
    let mut h = page();
    press(&mut h, menus::SEARCH.keys);
    type_text(&mut h, "version history");
    press(&mut h, "Enter");
    h.run_steps(4);
    assert!(h.state().history.open);
    h.key_press_modifiers(Modifiers::NONE, Key::Escape);
    h.run_steps(3);
    type_text(&mut h, "new");
    assert_eq!(h.state().app.editor.as_ref().map(|e| e.text.as_str()), Some("new"));
}
