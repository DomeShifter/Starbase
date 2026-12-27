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
    let app = &h.state().app;
    assert!(app.message.is_some() || app.dialog.is_some(), "the reason is on the screen");
    assert!(app.editor.as_ref().is_some_and(|e| e.text == "5"), "what was typed is still there");
}
