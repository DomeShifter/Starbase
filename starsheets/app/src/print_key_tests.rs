//! Card 648: Ctrl+P prints wherever the keyboard is. While a cell was being typed in, nothing happened at all.

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// The page, and the PDFs it gave the browser to print.
fn printing() -> (Sheets, Rc<RefCell<Vec<Vec<u8>>>>) {
    printing_on(page())
}

fn printing_on(mut h: Sheets) -> (Sheets, Rc<RefCell<Vec<Vec<u8>>>>) {
    put(&mut h, "A1", "above");
    select(&mut h, "B3");
    let got = Rc::new(RefCell::new(Vec::new()));
    let keep = got.clone();
    h.state_mut().app.services.print = Some(Box::new(move |pdf: &[u8]| keep.borrow_mut().push(pdf.to_vec())));
    (h, got)
}

fn ctrl_p(h: &mut Sheets, repeat: bool) {
    h.input_mut().events.push(Event::Key { key: Key::P, physical_key: None, pressed: true, repeat, modifiers: CTRL });
}

/// Lets go of the key: egui takes the next press for a repeat otherwise.
fn let_go(h: &mut Sheets) {
    h.input_mut().events.push(Event::Key { key: Key::P, physical_key: None, pressed: false, repeat: false, modifiers: CTRL });
    h.run_steps(1);
}

fn text(h: &mut Sheets, t: &str) {
    h.input_mut().events.push(Event::Text(t.into()));
}

fn cell(h: &Sheets, at: &str) -> String {
    let d = h.state().app.session.active().unwrap();
    let at = gridcraft_engine::core::CellRef::parse(at).unwrap();
    d.wb.sheets[d.wb.active_sheet()].cell(at).map(|c| c.input_text()).unwrap_or_default()
}

fn holds(pdf: &[u8], words: &str) -> bool {
    pdf.windows(words.len()).any(|w| w == words.as_bytes())
}

#[test]
fn ctrl_p_prints_once_from_the_grid() {
    let (mut h, got) = printing();
    ctrl_p(&mut h, false);
    h.run_steps(1);
    ctrl_p(&mut h, true); // held down
    h.run_steps(3);
    assert_eq!(got.borrow().len(), 1);
    assert!(holds(&got.borrow()[0], "above"));
}

#[test]
fn ctrl_p_in_a_half_typed_cell_prints_what_is_on_the_page() {
    let (mut h, got) = printing();
    text(&mut h, "half");
    h.run_steps(2);
    assert!(h.state().app.editor.is_some(), "control: the cell is open");
    ctrl_p(&mut h, false);
    h.run_steps(3);
    assert_eq!((got.borrow().len(), cell(&h, "B3").as_str()), (1, "half"));
    assert!(holds(&got.borrow()[0], "half"));
}

/// A browser puts the last letters and Ctrl+P in one frame when the page is slow.
#[test]
fn letters_in_the_same_frame_as_ctrl_p_are_printed() {
    for open in [false, true] {
        let (mut h, got) = printing();
        text(&mut h, "ha");
        if open {
            h.run_steps(2);
        }
        text(&mut h, "lf");
        ctrl_p(&mut h, false);
        h.run_steps(4);
        assert_eq!((got.borrow().len(), cell(&h, "B3").as_str()), (1, "half"), "open before: {open}");
        assert!(holds(&got.borrow()[0], "half"), "open before: {open}");
    }
}

/// What the sheet refuses stays open with the reason, as with File > Print: nothing is printed or lost.
#[test]
fn ctrl_p_on_a_value_the_sheet_refuses_says_why() {
    let (mut h, got) = printing();
    let rule = json!({"range": "B3", "type": "decimal", "operator": "greaterThan", "formula1": "77"});
    h.state_mut().app.session.execute("data.validation", rule).unwrap();
    text(&mut h, "5");
    h.run_steps(2);
    ctrl_p(&mut h, false);
    h.run_steps(3);
    assert_eq!((got.borrow().len(), cell(&h, "B3").as_str()), (0, ""));
    assert!(h.query_all_by_label("Close").count() > 0, "the box with the reason is on the screen");
    assert!(h.state().app.editor.as_ref().is_some_and(|e| e.text == "5"), "what was typed is still there");
}

/// While the file is being read, or can't be opened, an empty spreadsheet stands there: a blank page came out.
#[test]
fn a_file_that_is_not_open_is_not_printed() {
    for (key, failed) in [(true, false), (true, true), (false, false), (false, true)] {
        let (mut h, got) = printing();
        let mut absent = crate::notopen::Absent::opening();
        if failed {
            absent.failed(starbase_design::ui::not_open::Why::Away);
        }
        h.state_mut().absent = Some(absent);
        h.run_steps(2);
        if key {
            ctrl_p(&mut h, false);
        } else {
            let ctx = h.ctx.clone();
            crate::shell::run_entry(&mut h.state_mut().app, &ctx, "file.print");
        }
        h.run_steps(3);
        assert_eq!(got.borrow().len(), 0, "key: {key}");
        assert!(h.query_by_label(crate::notopen::NOT_OPEN).is_some(), "key: {key}");
        // Once the file is there it prints.
        let_go(&mut h);
        h.state_mut().absent = None;
        h.run_steps(2);
        ctrl_p(&mut h, false);
        h.run_steps(3);
        assert_eq!(got.borrow().len(), 1, "key: {key}");
    }
}

/// Nor does File > Download give an empty file with the name of the one that isn't there. Everything of the File
/// menu that hands out the workbook is in `MENUS`: a new row is tried here by itself.
#[test]
fn a_file_that_is_not_open_is_not_downloaded() {
    fn commands(items: &'static [crate::shell::Item], out: &mut Vec<&'static str>) {
        for item in items {
            match item {
                crate::shell::Item::Cmd(_, id, _) if id.starts_with("file.") && *id != "file.open" => out.push(id),
                crate::shell::Item::Sub(_, inner) => commands(inner, out),
                _ => {}
            }
        }
    }
    let mut ids = Vec::new();
    for (_, items) in crate::shell::MENUS {
        commands(items, &mut ids);
    }
    assert!(ids.len() >= 5, "the four downloads and Print: {ids:?}");
    let mut wrong = Vec::new();
    for id in ids {
        let (mut h, printed) = printing();
        let got = Rc::new(RefCell::new(0));
        let keep = got.clone();
        h.state_mut().app.services.download = Some(Box::new(move |_: &str, _: &[u8]| *keep.borrow_mut() += 1));
        let run = |h: &mut Sheets| {
            let ctx = h.ctx.clone();
            crate::shell::run_entry(&mut h.state_mut().app, &ctx, id);
            h.run_steps(3);
            *got.borrow() + printed.borrow().len()
        };
        h.state_mut().absent = Some(crate::notopen::Absent::opening());
        h.run_steps(2);
        let files = run(&mut h);
        if files != 0 || h.query_by_label(crate::notopen::NOT_OPEN).is_none() {
            wrong.push(format!("{id}: {files} given out, or not said why"));
        }
        // With a spreadsheet on the page it works as always.
        h.state_mut().absent = None;
        h.run_steps(2);
        let files = run(&mut h);
        if files != 1 {
            wrong.push(format!("{id}: {files} given out once the file is there"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Pressed in the very frame a window opened: it must not print when that window is closed.
#[test]
fn a_window_that_opens_in_between_drops_the_print() {
    let (mut h, got) = printing();
    ctrl_p(&mut h, false);
    h.state_mut().dialog = Some(Default::default());
    h.run_steps(3);
    h.state_mut().dialog = None;
    h.run_steps(3);
    assert_eq!(got.borrow().len(), 0);
}

/// The print has just entered the cell when an arrow and letters come in that same frame: they go in the next cell
/// and never over the one that was printed.
#[test]
fn letters_after_an_arrow_go_in_the_next_cell() {
    let (mut h, got) = printing();
    text(&mut h, "half");
    h.run_steps(2);
    ctrl_p(&mut h, false);
    h.run_steps(1);
    push(&mut h, Key::ArrowRight, Modifiers::NONE);
    text(&mut h, "next");
    h.run_steps(4);
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert_eq!((cell(&h, "B3").as_str(), cell(&h, "C3").as_str()), ("half", "next"));
    assert_eq!(got.borrow().len(), 1);
}

/// All of it in ONE frame: an open cell takes a frame's letters before its arrow, so they end up in the cell that
/// was open. That is the grid's own, with or without Ctrl+P: the print changes nothing of it, and nothing is lost.
#[test]
fn an_arrow_and_letters_in_the_frame_of_ctrl_p_do_what_they_do_without_it() {
    let cells = [false, true].map(|print| {
        let (mut h, got) = printing();
        text(&mut h, "half");
        h.run_steps(2);
        if print {
            ctrl_p(&mut h, false);
        }
        push(&mut h, Key::ArrowRight, Modifiers::NONE);
        text(&mut h, "next");
        h.run_steps(4);
        press(&mut h, Key::Enter);
        h.run_steps(2);
        assert_eq!(got.borrow().len(), usize::from(print));
        (cell(&h, "B3"), cell(&h, "C3"))
    });
    assert_eq!(cells[0], cells[1], "without and with Ctrl+P");
    let all = format!("{}{}", cells[1].0, cells[1].1);
    assert!(all.contains("half") && all.contains("next"), "{all}");
}

/// The browser knows a double press by the pages (`starbase_design::browser_print`).
#[test]
fn the_same_page_gives_the_same_pdf() {
    // The browser brings the fonts of the screen along (card 671), the tests' window doesn't by itself.
    for own_fonts in [false, true] {
        let (mut h, got) = printing();
        h.state_mut().app.services.own_print_fonts = own_fonts;
        for (at, words) in [("A2", "Łukasz"), ("B2", "≠ ½"), ("C2", "plain")] {
            put(&mut h, at, words);
        }
        for _ in 0..2 {
            ctrl_p(&mut h, false);
            h.run_steps(3);
            let_go(&mut h);
        }
        let got = got.borrow();
        assert_eq!(got.len(), 2, "two presses");
        assert!(got[0] == got[1], "the same bytes, fonts brought along: {own_fonts}");
    }
}

/// Presses Print in the toolbar, or in its "..." menu on a page too narrow for it.
fn press_print(h: &mut Sheets, more: bool) {
    for name in if more { &["toolbar:more", "more:print"][..] } else { &["toolbar:print"] } {
        let at = spot(h, name).unwrap_or_else(|| panic!("no {name}")).center();
        click(h, at);
        h.run_steps(4);
    }
}

/// Print is one of the first buttons, so it is one of the last to go in the "..." menu.
fn page_too_narrow_for_print() -> Sheets {
    let mut pages = (7_u8..=15).rev().map(|n| page_sized(20.0 * f32::from(n), 800.0));
    pages.find(|h| spot(h, "toolbar:print").is_none() && spot(h, "toolbar:more").is_some()).expect("a width at which Print is in the menu")
}

/// The toolbar's Print had its own way to the print, past the question whether the file is open.
#[test]
fn the_toolbar_does_not_print_a_file_that_is_not_open() {
    for (more, failed) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut h, got) = printing_on(if more { page_too_narrow_for_print() } else { page() });
        let mut absent = crate::notopen::Absent::opening();
        if failed {
            absent.failed(starbase_design::ui::not_open::Why::Away);
        }
        h.state_mut().absent = Some(absent);
        h.run_steps(2);
        press_print(&mut h, more);
        assert_eq!(got.borrow().len(), 0, "in the menu: {more}, failed: {failed}");
        assert!(h.query_by_label(crate::notopen::NOT_OPEN).is_some(), "in the menu: {more}, failed: {failed}");
        // The same press prints once the file is there.
        arrived::empty();
        h.state_mut().absent = None;
        h.run_steps(2);
        press_print(&mut h, more);
        assert_eq!(got.borrow().len(), 1, "in the menu: {more}, failed: {failed}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Key,
    Toolbar,
    Pdf,
}

/// The page of `printing`, with a font of the sheet still on its way. A PDF that is saved counts as a print.
fn waiting_for_a_font() -> (Sheets, Rc<RefCell<Vec<Vec<u8>>>>) {
    let (mut h, got) = printing();
    h.state_mut().app.session.execute("home.fontName", json!({"range": "A1", "name": "Georgia"})).unwrap();
    let (wait, fonts) = h.state().waits.clone();
    for name in h.state().app.used_fonts() {
        fonts.ask(&name);
    }
    let (ctx, saved) = (h.ctx.clone(), got.clone());
    let services = &mut h.state_mut().app.services;
    services.download = Some(Box::new(move |_: &str, pdf: &[u8]| saved.borrow_mut().push(pdf.to_vec())));
    services.hold_pdf = Some(Box::new(move |app, id, params| wait.hold(app, id, params, &fonts, &ctx)));
    (h, got)
}

fn ask_for(h: &mut Sheets, way: Way) {
    match way {
        Way::Key => ctrl_p(h, false),
        Way::Toolbar => press_print(h, false),
        Way::Pdf => {
            let ctx = h.ctx.clone();
            crate::shell::run_entry(&mut h.state_mut().app, &ctx, "file.exportPdf");
        }
    }
    h.run_steps(3);
    let_go(h);
}

/// Every font comes, and the screen draws in it.
fn fonts_come(h: &mut Sheets) {
    let fonts = h.state().waits.1.clone();
    for name in h.state().app.used_fonts() {
        for face in crate::pdf_wait::Face::ALL {
            fonts.answered(&name, face, 200);
            fonts.on_screen.borrow_mut().get_or_insert_default().push((name.clone(), face));
        }
    }
    h.run_steps(3);
}

/// What was typed is entered by the press, not when the font has come: by then another cell may be open, and it was
/// entered half typed, with the rest over it.
#[test]
fn typing_goes_on_while_a_print_waits_for_a_font() {
    for way in [Way::Key, Way::Toolbar, Way::Pdf] {
        let (mut h, got) = waiting_for_a_font();
        type_text(&mut h, "half");
        ask_for(&mut h, way);
        assert_eq!((got.borrow().len(), cell(&h, "B3").as_str()), (0, "half"), "{way:?}: entered by the press, and it waits");
        assert!(h.state().app.editor.is_none(), "{way:?}");
        press(&mut h, Key::ArrowDown);
        type_text(&mut h, "firstpart");
        fonts_come(&mut h);
        assert_eq!(got.borrow().len(), 1, "{way:?}: made once the font is there");
        assert!(holds(&got.borrow()[0], "half") && !holds(&got.borrow()[0], "firstpart"), "{way:?}: what was entered");
        assert_eq!(cell(&h, "B4"), "", "{way:?}: the cell being typed in was not entered");
        type_text(&mut h, "second");
        press(&mut h, Key::Enter);
        h.run_steps(2);
        assert_eq!((cell(&h, "B3").as_str(), cell(&h, "B4").as_str()), ("half", "firstpartsecond"), "{way:?}");
        assert_eq!(got.borrow().len(), 1, "{way:?}: once");
    }
}

/// A half formula would have been an error for everybody, and a value the sheet refuses stopped the print.
#[test]
fn a_draft_that_cannot_be_entered_does_not_stop_a_waiting_print() {
    for draft in ["=SUM(", "5"] {
        let (mut h, got) = waiting_for_a_font();
        let rule = json!({"range": "B3", "type": "decimal", "operator": "greaterThan", "formula1": "77"});
        h.state_mut().app.session.execute("data.validation", rule).unwrap();
        ask_for(&mut h, Way::Key);
        type_text(&mut h, draft);
        let before = h.state().app.editor.as_ref().map(|e| (e.text.clone(), e.caret));
        let mode = h.state().app.session.mode;
        fonts_come(&mut h);
        assert_eq!((got.borrow().len(), cell(&h, "B3").as_str()), (1, ""), "{draft}");
        assert_eq!(h.state().app.editor.as_ref().map(|e| (e.text.clone(), e.caret)), before, "{draft}: open as it was");
        assert_eq!(h.state().app.session.mode, mode, "{draft}");
        assert!(h.state().app.message.is_none(), "{draft}: no box over it");
    }
}

/// At the press: what the sheet refuses stays open with the reason, and nothing waits.
#[test]
fn a_value_the_sheet_refuses_is_said_at_the_press_not_after_the_wait() {
    let (mut h, got) = waiting_for_a_font();
    let rule = json!({"range": "B3", "type": "decimal", "operator": "greaterThan", "formula1": "77"});
    h.state_mut().app.session.execute("data.validation", rule).unwrap();
    type_text(&mut h, "5");
    ask_for(&mut h, Way::Key);
    assert!(h.query_all_by_label("Close").count() > 0, "the box with the reason is on the screen");
    fonts_come(&mut h);
    assert_eq!((got.borrow().len(), cell(&h, "B3").as_str()), (0, ""));
    assert!(h.state().app.editor.as_ref().is_some_and(|e| e.text == "5"), "what was typed is still there");
}

/// The words of a text box, as those of a cell.
#[test]
fn a_text_box_is_entered_at_the_press_and_one_opened_later_stays_open() {
    let (mut h, got) = waiting_for_a_font();
    let made = h.state_mut().app.session.execute("insert.textBox", json!({"text": "was"})).unwrap();
    let id = u32::try_from(made["shape"].as_u64().unwrap()).unwrap();
    let write = |h: &mut Sheets, words: &str| {
        let app = &mut h.state_mut().app;
        assert!(app.begin_text_box_edit(id));
        app.text_box_editor.as_mut().unwrap().text = words.into();
    };
    write(&mut h, "atpress");
    ask_for(&mut h, Way::Pdf);
    assert!(h.state().app.text_box_editor.is_none(), "entered at the press");
    write(&mut h, "later");
    fonts_come(&mut h);
    assert_eq!(got.borrow().len(), 1);
    assert_eq!(h.state().app.text_box_editor.as_ref().map(|e| e.text.as_str()), Some("later"));
}

/// What the engine has to say of a late print comes as a message that takes no keys: a box took them from the cell.
#[test]
fn a_late_print_that_fails_says_so_beside_the_open_cell() {
    let (mut h, _) = waiting_for_a_font();
    ask_for(&mut h, Way::Key);
    type_text(&mut h, "on");
    h.state_mut().app.services.print = None;
    fonts_come(&mut h);
    assert!(h.state().app.message.is_none(), "no box");
    assert_eq!(waiting(&h), 1, "said");
    type_text(&mut h, "going");
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert_eq!(cell(&h, "B3"), "ongoing");
}
