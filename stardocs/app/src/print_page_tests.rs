//! Card 540: File > Print is the only one of the engine's File pages in our program. Nothing
//! opens another one, Print has one way back, and it prints the open document.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::RefCell;
use std::rc::Rc;

use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::json;

use crate::shell_tests::{Win, body_text, keys, run, steps, type_text, window, without_pdf_clock};

const COLOUR: &str = "Print the page colour";
const FIELDS: &str = "Update fields before printing";

/// A toolbar button, to see whether the toolbar is there.
const BOLD: &str = "Bold (Ctrl+B)";

type Printed = Rc<RefCell<Vec<Vec<u8>>>>;

/// A window with some text and a print hook that keeps what was printed.
fn printer(text: &str) -> (Harness<'static, Win>, Printed) {
    let mut h = window(1400.0);
    if !text.is_empty() {
        type_text(&mut h, text);
    }
    let got = Printed::default();
    let seen = got.clone();
    h.state_mut().app.services.print = Some(Box::new(move |bytes| {
        seen.borrow_mut().push(bytes.to_vec());
        Ok(())
    }));
    (h, got)
}

fn open_print(h: &mut Harness<'static, Win>) {
    keys(h, Modifiers::COMMAND, Key::P);
    steps(h, 3);
    assert!(is_open(h), "Ctrl+P opens Print");
}

fn is_open(h: &Harness<'static, Win>) -> bool {
    h.state().app.ui.backstage
}

fn count(h: &Harness<'static, Win>, role: Role, label: &str) -> usize {
    h.query_all(By::new().role(role).label(label)).count()
}

fn press(h: &mut Harness<'static, Win>, role: Role, label: &str) {
    h.get(By::new().role(role).label(label)).click();
    steps(h, 3);
}

fn ticked(h: &Harness<'static, Win>, label: &str) -> bool {
    h.get(By::new().role(Role::CheckBox).label(label)).accesskit_node().toggled() == Some(Toggled::True)
}

/// The PDF the document gives by itself, without the Print page.
fn plain_pdf(h: &Harness<'static, Win>) -> Vec<u8> {
    let app = &h.state().app;
    without_pdf_clock(&app.session.print_job_pdf(&app.ui.print.params()).unwrap().0)
}

/// Presses Print and gives back the one job it sent.
fn print(h: &mut Harness<'static, Win>, got: &Printed) -> Vec<u8> {
    got.borrow_mut().clear();
    press(h, Role::Button, "Print");
    assert_eq!(got.borrow().len(), 1, "one press, one job");
    without_pdf_clock(&got.borrow()[0])
}

#[test]
fn no_command_opens_another_file_page() {
    let (mut h, _) = printer("Some text");
    for page in ["home", "new", "open", "info", "recover", "save", "saveAs", "export", "close", "options", "nonsense"] {
        run(&mut h, "ui.backstage", json!({"value": true, "page": page}));
        assert!(!is_open(&h), "ui.backstage {page}");
        // The same asked past the command, as a start-up check or a new way in would.
        h.state_mut().app.ui.backstage = true;
        h.state_mut().app.ui.backstage_page = page.into();
        steps(&mut h, 2);
        assert!(!is_open(&h), "{page} set directly");
        assert_eq!(count(&h, Role::Button, BOLD), 1, "{page}: the document and its toolbar are there");
    }
    let _ = h.state_mut().app.run("file.recover", json!({}));
    steps(&mut h, 2);
    assert!(!is_open(&h), "file.recover");
    run(&mut h, "ui.tab", json!({"tab": "File"}));
    assert!(!is_open(&h), "ui.tab File");
    assert_eq!(body_text(&mut h).trim(), "Some text");
}

#[test]
fn no_key_opens_another_file_page() {
    let (alt, ctrl) = (Modifiers::ALT, Modifiers::COMMAND);
    let presses = [
        (alt, Key::F),
        (Modifiers::NONE, Key::F10),
        (Modifiers::NONE, Key::F12),
        (alt, Key::F2),
        (ctrl, Key::O),
        (ctrl, Key::F12),
        (ctrl | alt, Key::F2),
        (ctrl | Modifiers::SHIFT, Key::S),
        (ctrl, Key::Comma),
    ];
    for (m, key) in presses {
        let (mut h, _) = printer("");
        keys(&mut h, m, key);
        steps(&mut h, 3);
        assert!(!is_open(&h), "{m:?} {key:?}");
        // Key tips would take these letters: File, then Options, Info and Save As.
        for k in [Key::T, Key::I, Key::A] {
            keys(&mut h, Modifiers::NONE, k);
            assert!(!is_open(&h), "{m:?} {key:?} then {k:?}");
        }
    }
}

#[test]
fn no_menu_row_opens_another_file_page() {
    for (label, id, params) in crate::shell::menu_rows() {
        // These open a file window of the computer the test runs on.
        if id == "file.open" || id.starts_with("ui.openFileDialog") {
            continue;
        }
        let (mut h, _) = printer("");
        let _ = h.state_mut().app.run(id, serde_json::from_str(params).unwrap_or_default());
        steps(&mut h, 2);
        assert!(!is_open(&h) || label.ends_with("› Print"), "{label} ({id}) opens a File page");
    }
}

#[test]
fn the_settings_and_details_commands_still_answer() {
    let (mut h, _) = printer("");
    let app = &mut h.state_mut().app;
    assert!(app.run("file.options", json!({})).unwrap().is_object());
    app.run("file.properties", json!({"title": "Report"})).unwrap();
    assert_eq!(app.session.doc.core.title, "Report");
    run(&mut h, "tools.autocorrect", json!({}));
    assert!(h.state().app.dialog.is_some() && !is_open(&h));
}

#[test]
fn print_fills_the_window_with_one_way_back() {
    let (mut h, _) = printer("Some text");
    open_print(&mut h);
    for gone in ["Home", "New", "Open", "Info", "Recover", "Save", "Save As", "Export", "Close", "Options", BOLD] {
        assert_eq!(count(&h, Role::Button, gone), 0, "{gone} beside Print");
    }
    assert_eq!(count(&h, Role::Button, "Back"), 1);
    press(&mut h, Role::Button, "Back");
    assert!(!is_open(&h));
    assert_eq!(count(&h, Role::Button, BOLD), 1, "the toolbar is back");

    open_print(&mut h);
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!is_open(&h), "Esc goes back too");
    type_text(&mut h, " more");
    assert_eq!(body_text(&mut h).trim(), "Some text more", "and the keyboard is on the page again");
}

#[test]
fn escape_closes_an_open_list_before_print() {
    let (mut h, _) = printer("Some text");
    open_print(&mut h);
    press(&mut h, Role::ComboBox, "Pages");
    assert!(h.query_by_label("Custom range").is_some(), "the list is open");
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 2);
    assert!(h.query_by_label("Custom range").is_none(), "Esc closed the list");
    assert!(is_open(&h), "and only the list");
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!is_open(&h));
}

#[test]
fn keys_do_not_change_the_document_behind_print() {
    let (mut h, _) = printer("Some text");
    open_print(&mut h);
    let rev = h.state().app.session.rev();
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Num9);
    keys(&mut h, Modifiers::COMMAND | Modifiers::ALT, Key::Num4);
    type_text(&mut h, "x");
    assert_eq!(h.state().app.session.rev(), rev);
    assert_eq!(body_text(&mut h).trim(), "Some text");
}

#[test]
fn the_menu_search_asked_for_during_print_shows_over_the_document() {
    let (mut h, _) = printer("Some text");
    open_print(&mut h);
    let ctx = h.ctx.clone();
    let win = h.state_mut();
    win.shell.door(&mut win.app, &ctx, None, starbase_design::own_doc::Door::Search);
    steps(&mut h, 2);
    assert!(!is_open(&h));
    assert!(h.state().shell.searching());
}

#[test]
fn print_sends_the_open_document() {
    let (mut h, got) = printer("Some text");
    let before = plain_pdf(&h);
    open_print(&mut h);
    assert_eq!(print(&mut h, &got), before);
}

#[test]
fn the_page_colour_is_printed_only_when_chosen() {
    let (mut h, got) = printer("Some text");
    let white = plain_pdf(&h);
    run(&mut h, "design.pageColor", json!({"color": "FFCC00"}));
    let coloured = plain_pdf(&h);
    assert_ne!(white, coloured);
    open_print(&mut h);
    assert!(!ticked(&h, COLOUR));
    assert_eq!(print(&mut h, &got), white, "not chosen: white paper");
    press(&mut h, Role::CheckBox, COLOUR);
    assert!(ticked(&h, COLOUR));
    assert_eq!(print(&mut h, &got), coloured, "chosen: in colour");
    assert!(h.state().app.session.doc.settings.page_color.is_some(), "the document keeps its colour");
    assert!(h.state().app.prefs().print_backgrounds, "remembered with the other settings");
}

/// A document whose author field still says "Old", by an author called Ada.
fn stale_field() -> (Harness<'static, Win>, Printed) {
    let (mut h, got) = printer("By ");
    // Inserting a field works it out, so the author changes afterwards.
    h.state_mut().app.session.doc.core.creator = "Old".into();
    run(&mut h, "insert.field", json!({"instr": "AUTHOR"}));
    h.state_mut().app.session.doc.core.creator = "Ada".into();
    (h, got)
}

fn field(h: &Harness<'static, Win>) -> String {
    let body = &h.state().app.session.doc.body;
    let para = body.first().and_then(|b| b.as_para()).unwrap();
    let results = para.objects.iter().filter_map(|o| match o {
        wordcraft_doc::para::InlineObject::Field { result, .. } => Some(result.clone()),
        _ => None,
    });
    results.collect()
}

#[test]
fn fields_are_updated_before_printing_only_when_chosen() {
    let (mut h, got) = stale_field();
    open_print(&mut h);
    let old = print(&mut h, &got);
    assert_eq!(field(&h), "Old");
    press(&mut h, Role::CheckBox, FIELDS);
    assert!(ticked(&h, FIELDS));
    let new = print(&mut h, &got);
    assert_eq!(field(&h), "Ada");
    assert_ne!(old, new, "the paper has the new text");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(field(&h), "Old", "one step to undo");
}

#[test]
fn somebody_who_may_only_read_prints_without_changing_fields() {
    let (mut h, got) = stale_field();
    h.state_mut().app.ui.update_fields_before_print = true;
    run(&mut h, "view.viewing", json!({"value": true}));
    open_print(&mut h);
    let node = h.get(By::new().role(Role::CheckBox).label(FIELDS));
    assert!(node.accesskit_node().is_disabled());
    print(&mut h, &got);
    assert_eq!(field(&h), "Old");
}
