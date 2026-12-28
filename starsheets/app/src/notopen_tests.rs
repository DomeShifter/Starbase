//! Card 647, around the real engine: nothing typed, clicked or run reaches the empty spreadsheet that
//! stands there for a file that isn't open.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]
use egui::{Event, Key, Modifiers, PointerButton, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::Session;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use super::*;

struct Page {
    app: SheetApp,
    absent: Option<Absent>,
    pressed: Vec<Act>,
}

type Window = Harness<'static, Page>;

/// The page as WebShell runs it: the state first, then the app's logic, then what is drawn.
fn window(absent: Option<Absent>) -> Window {
    let app = SheetApp::new(Session::new(), Services::default());
    let mut h = Harness::builder()
        .with_size(vec2(1200.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .allow_missing_glyphs()
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, p: &mut Page| {
                if p.absent.as_mut().is_some_and(|a| !a.holds(&mut p.app)) {
                    p.absent = None;
                }
                p.app.logic(ui.ctx());
                if p.absent.is_some() {
                    Absent::reword(&mut p.app);
                }
                match p.absent.as_mut() {
                    Some(a) => p.pressed.extend(a.ui(ui)),
                    None => p.app.ui(ui),
                }
            },
            Page { app, absent, pressed: Vec::new() },
        );
    egui_extras::install_image_loaders(&h.ctx);
    h.run_steps(5);
    h
}

fn failed(why: Why) -> Absent {
    let mut a = Absent::opening();
    a.failed(why);
    a
}

fn has_data(h: &Window) -> bool {
    crate::store::has_data(&h.state().app.session.active().unwrap().wb)
}

/// What somebody does who starts at once: click a cell, type, Enter.
fn type_in_a_cell(h: &mut Window) {
    let at = pos2(400.0, 400.0);
    h.event(Event::PointerMoved(at));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    h.event(Event::Text("budget".into()));
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    }
    h.run_steps(3);
}

#[test]
fn nothing_can_be_typed_while_the_file_is_not_open() {
    let mut h = window(None);
    type_in_a_cell(&mut h);
    assert!(has_data(&h), "control: a new spreadsheet takes it");
    for absent in [Absent::opening(), failed(Why::NotHere), failed(Why::Away), failed(Why::Damaged)] {
        let mut h = window(Some(absent));
        type_in_a_cell(&mut h);
        assert!(!has_data(&h));
        assert!(h.state().app.editor.is_none(), "no cell is being typed in");
        assert!(h.state_mut().app.run("range.setValues", json!({"range": "A1", "values": [["x"]]})).is_err(), "nor by a menu entry");
        assert!(!has_data(&h));
    }
}

#[test]
fn the_page_says_why_and_leads_on() {
    let mut h = window(Some(failed(Why::NotHere)));
    assert!(h.query_by_label("This spreadsheet isn't open").is_some());
    assert!(h.query_by_label_contains("may have been deleted").is_some());
    h.get_by_label("Open Drive").click();
    h.run_steps(3);
    h.get_by_label("New spreadsheet").click();
    h.run_steps(3);
    assert_eq!(h.state().pressed, [Act::Home, Act::New]);
    let mut h = window(Some(failed(Why::Away)));
    assert!(h.query_by_label_contains("may have been deleted").is_none());
    h.get_by_label("Try again").click();
    h.run_steps(3);
    assert_eq!(h.state().pressed, [Act::Again]);
}

#[test]
fn a_loading_sign_only_once_it_takes_long() {
    let mut h = window(Some(Absent::opening()));
    assert!(h.query_by_label_contains("Opening the spreadsheet").is_none());
    h.run_steps(60);
    assert!(h.query_by_label_contains("Opening the spreadsheet").is_some());
}

/// A file dropped on the page is that person's own: it opens and can be typed in.
#[test]
fn another_spreadsheet_on_the_page_works_as_ever() {
    let mut h = window(Some(failed(Why::NotHere)));
    h.state_mut().app.run("file.new", json!({})).unwrap();
    h.run_steps(5);
    assert!(h.state().absent.is_none());
    type_in_a_cell(&mut h);
    assert!(has_data(&h));
}

/// Card 648: and it is printed and downloaded, by the menu's own way.
#[test]
fn another_spreadsheet_on_the_page_is_printed_and_downloaded() {
    let mut h = window(Some(failed(Why::NotHere)));
    let given = std::rc::Rc::new(std::cell::Cell::new((0, 0)));
    let (asked, saved) = (given.clone(), given.clone());
    let services = &mut h.state_mut().app.services;
    services.download = Some(Box::new(move |_: &str, _: &[u8]| saved.set((saved.get().0, saved.get().1 + 1))));
    let both = |h: &mut Window| {
        let ctx = h.ctx.clone();
        for id in ["file.print", "file.exportCsv"] {
            crate::shell::run_entry(&mut h.state_mut().app, &ctx, id);
            h.run_steps(2);
        }
        // The print screen itself: print_tests.rs.
        if crate::print::take_asked(&h.ctx) {
            asked.set((asked.get().0 + 1, asked.get().1));
        }
    };
    both(&mut h);
    assert_eq!(given.get(), (0, 0), "nothing of the file that isn't there");
    h.state_mut().app.run("file.new", json!({})).unwrap();
    h.run_steps(2);
    h.state_mut().app.run("cell.set", json!({"cell": "A1", "input": "mine"})).unwrap();
    h.run_steps(3);
    both(&mut h);
    assert_eq!(given.get(), (1, 1));
}

/// The answer comes after all (Try again): the file replaces the stand-in and can be edited.
#[test]
fn the_file_that_comes_after_all_can_be_edited() {
    let mut a = failed(Why::Away);
    a.again();
    assert_eq!(a.status(), None);
    let mut h = window(Some(a));
    let bytes = {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "Plan.xlsx").unwrap()
    };
    let b64 = gridcraft_engine::io::base64_encode(&bytes);
    h.state_mut().app.run("file.open", json!({"name": "Plan.xlsx", "base64": b64})).unwrap();
    h.run_steps(5);
    assert!(h.state().absent.is_none());
    type_in_a_cell(&mut h);
    assert!(has_data(&h));
}

#[test]
fn what_was_being_typed_at_the_last_reload_can_be_read() {
    let mut a = Absent::opening();
    a.failed(Why::NotHere);
    assert!(a.looks_for_kept());
    a.found(Some("half a sentence".into()));
    assert!(!a.looks_for_kept(), "once");
    let h = window(Some(a));
    assert!(h.query_by_label("half a sentence").is_some());
}

/// A menu entry pressed then is answered in words about this, not about viewing.
#[test]
fn a_refused_menu_entry_does_not_speak_of_viewing() {
    let mut h = window(Some(failed(Why::NotHere)));
    h.state_mut().app.message = Some(("GridCraft".into(), gridcraft_engine::VIEW_ONLY.into()));
    h.run_steps(1);
    assert_eq!(h.state().app.message.as_ref().unwrap().1, NOT_OPEN);
}

#[test]
fn kept_words_are_not_looked_for_while_somebody_else_is_signed_in() {
    let mut a = failed(Why::Away);
    a.found(Some("half a sentence".into()));
    a.failed(Why::SomebodyElse);
    assert!(!a.looks_for_kept());
    let h = window(Some(a));
    assert!(h.query_by_label("half a sentence").is_none());
    assert!(h.query_by_label("Try again").is_some());
    let mut a = failed(Why::SomebodyElse);
    a.again();
    assert!(!a.looks_for_kept(), "nor while it is being read");
}

/// The sign-in had ended: the file opens once the same person is signed in again.
#[test]
fn a_file_waits_for_the_sign_in_and_is_then_read_once() {
    let mut a = Absent::opening();
    assert!(!a.signed_in(0) && !a.signed_in(1), "it never waited");
    a.signed_out(1);
    assert!(!a.signed_in(1), "not back yet");
    assert!(a.signed_in(2));
    assert!(!a.signed_in(2) && !a.signed_in(3), "once");
}

/// The title bar never says "Saved" (nor "Can't save") of a file that isn't open.
#[test]
fn the_title_bar_does_not_call_a_file_that_is_not_open_saved() {
    let ctx = egui::Context::default();
    let mut a = failed(Why::NotHere);
    crate::shell::set_save_status(&ctx, a.status());
    let info = crate::shell::save_info(&ctx, false);
    assert_eq!((info.kind, info.why.as_str()), (starbase_design::saved::Kind::ViewOnly, starbase_design::saved::NOT_OPEN));
    a.again();
    assert_eq!(a.status(), None, "being read: the bar says that it opens");
}
