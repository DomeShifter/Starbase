//! Card 648: Ctrl+P prints wherever the keyboard is. While a cell was being typed in, nothing happened at all.

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// The page, and the PDFs it gave the browser to print.
fn printing() -> (Sheets, Rc<RefCell<Vec<Vec<u8>>>>) {
    let mut h = page();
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
