//! Card 578 (James, 24 Dec 2026): Drive shows an arrow over buttons and plain words, and lets the
//! details, the file's own text and what went wrong be copied.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{CursorIcon, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;

use super::driver::{Driver, FakeServer, real_fonts};
use super::panel::TAB_DETAILS;
use super::{Item, textpreview};
pub(super) use crate::pointer_check::mark;
use crate::pointer_check::{last_copied, over, pointer_check, press_cut};
use crate::store::Method;

fn world() -> Driver {
    let s = FakeServer::new();
    let file = json!({"changed_by": "bob", "folder": "bob", "id": "a1", "modified": 1796921719, "name": "One.txt", "owner": "bob", "shared": false, "size": 4, "starred": false, "version": "18eff2c8a4eef00b-4"});
    s.on(
        Method::Get,
        "api/files",
        json!({"admin": false, "extra_folders": [], "files": [file], "folder_info": {}, "folders": ["bob", "bob/Trips"], "moving": {},
            "people": [{"colour": "#188038", "name": "bob", "username": "bob"}], "shared": {"files": [], "folders": [], "roles": {}}, "space": "bob"}),
    );
    Driver::at_folder(&s, "bob")
}

#[test]
fn s578_drive_shows_the_arrow_over_every_control() {
    let mut d = world();
    let seen = pointer_check(&mut d.h, Rect::EVERYTHING, &[]);
    for name in ["My files", "Bin", "New"] {
        assert!(seen.iter().any(|s| s == name), "{name} was looked at: {seen:?}");
    }
}

#[test]
fn s578_drive_details_can_be_copied_and_their_names_show_the_arrow() {
    let mut d = world();
    let ctx = d.h.ctx.clone();
    d.home_mut().open_panel(&ctx, Item::File("a1".into()), TAB_DETAILS);
    d.frames(3);
    assert_eq!(over(&mut d.h, "Size"), CursorIcon::Default);
    assert_eq!(over(&mut d.h, "4 B"), CursorIcon::Text);
}

#[test]
fn s578_drive_an_error_can_be_copied() {
    let mut d = world();
    d.home_mut().error = Some("The server said 500".into());
    d.frames(3);
    assert_eq!(over(&mut d.h, "The server said 500"), CursorIcon::Text);
    assert_eq!(over(&mut d.h, "Dismiss"), CursorIcon::Default);
}

/// A previewed file is all its own words: Markdown, a table and a tree can be copied as plain text can.
#[test]
fn s578_a_previewed_files_words_can_be_copied() {
    let files: [(&str, &str, &[&str]); 4] = [
        ("README.md", "# Heading\n\nSome **bold** words\n\n- item\n", &["Heading", "bold", "item"]),
        ("d.csv", "name,town\nAda,Leeds\n", &["name", "Leeds"]),
        ("a.json", "{\"k\": 12345}", &["12345"]),
        ("a.txt", "hello", &["hello"]),
    ];
    for (name, text, words) in files {
        let mut h = Harness::builder().with_size(vec2(900.0, 600.0)).build_ui(move |ui| textpreview::show(ui, name, text.as_bytes()));
        real_fonts(&h.ctx);
        h.run_steps(4);
        // A JSON file opens as text; its tree is the other view.
        if name == "a.json" {
            h.get_by_label("Tree").click();
            h.run_steps(4);
        }
        for w in words {
            assert_eq!(over(&mut h, w), CursorIcon::Text, "{name}: {w}");
        }
    }
}

/// Sheets: the arrow over its bars, tabs and buttons.
#[test]
fn s578_sheets_shows_the_arrow_over_its_controls() {
    let mut session = gridcraft_engine::Session::new();
    session.new_workbook();
    let app = gridcraft_ui_egui::SheetApp::new(session, Default::default());
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut gridcraft_ui_egui::SheetApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    real_fonts(&h.ctx);
    h.run_steps(4);
    let seen = pointer_check(&mut h, Rect::EVERYTHING, &[]);
    assert!(seen.len() > 10, "{seen:?}");
}

/// The text this frame copied, if any.
fn copied<S>(h: &Harness<'_, S>) -> Option<String> {
    h.output().platform_output.commands.iter().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None })
}

/// Ctrl+C (or X), as the browser sends it: the key and its clipboard event in one frame. What it copied.
pub(super) fn press_copy<S>(h: &mut Harness<'_, S>, key: egui::Key) -> Option<String> {
    let event = if key == egui::Key::X { egui::Event::Cut } else { egui::Event::Copy };
    let press = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::COMMAND };
    h.event(press(true));
    h.event(event);
    h.step();
    let got = copied(h);
    h.event(press(false));
    h.step();
    got
}

fn press_at<S>(h: &mut Harness<'_, S>, pos: egui::Pos2, pressed: bool) {
    h.event(egui::Event::PointerMoved(pos));
    h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
    h.step();
}

pub(super) fn click<S>(h: &mut Harness<'_, S>, at: egui::Pos2) {
    h.event(egui::Event::PointerMoved(at));
    h.step();
    press_at(h, at, true);
    press_at(h, at, false);
}

fn middle<S>(h: &Harness<'_, S>, words: &str) -> egui::Pos2 {
    h.get_by_label(words).rect().center()
}

/// Drive and Photos: with a file selected and an error's words marked, Ctrl+C and Ctrl+X take the words
/// and leave the files; after a mere click on the words, and without them, the files, as always.
#[test]
fn s578_ctrl_c_copies_marked_words_and_otherwise_the_files() {
    const WORDS: &str = "The server said 500";
    let file = Item::File("a1".into());
    let open = || {
        let mut d = world();
        d.home_mut().error = Some(WORDS.into());
        d.home_mut().selected = vec![file.clone()];
        d.frames(3);
        d
    };
    for key in [egui::Key::C, egui::Key::X] {
        let mut d = open();
        mark(&mut d.h, WORDS);
        d.home_mut().selected = vec![file.clone()];
        assert_eq!(press_copy(&mut d.h, key).as_deref(), Some(WORDS), "{key:?}: the marked words are copied");
        assert!(d.home().clipboard.is_none(), "{key:?}: the file behind them is not");
    }
    // One after the other in the same window, as somebody copies one code and then the next.
    let mut d = open();
    for key in [egui::Key::C, egui::Key::X, egui::Key::C] {
        mark(&mut d.h, WORDS);
        assert_eq!(press_copy(&mut d.h, key).as_deref(), Some(WORDS), "{key:?} again");
        d.frames(3);
    }
    d.key(egui::Key::Escape);
    d.frames(3);
    mark(&mut d.h, WORDS);
    assert_eq!(press_copy(&mut d.h, egui::Key::C).as_deref(), Some(WORDS), "after Escape too");
    let mut d = open();
    let at = middle(&d.h, WORDS);
    d.home_mut().selected = vec![file.clone()];
    d.frames(2);
    assert_eq!(press_copy(&mut d.h, egui::Key::C), None);
    assert_eq!(d.home().clipboard, Some((vec![file.clone()], false)), "nothing marked: the file is copied");
    d.home_mut().clipboard = None;
    click(&mut d.h, at);
    d.home_mut().selected = vec![file.clone()];
    press_copy(&mut d.h, egui::Key::C);
    assert_eq!(d.home().clipboard, Some((vec![file], false)), "a click on words marks nothing: the file is copied");
}

/// With the cursor in a text box Ctrl+C is the box's, whatever files are selected.
#[test]
fn s578_ctrl_c_in_a_text_box_copies_its_text_and_no_file() {
    let mut d = world();
    d.home_mut().selected = vec![Item::File("a1".into())];
    d.h.event(egui::Event::Key { key: egui::Key::Slash, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
    d.frames(2);
    let search = d.h.query_all(By::new().role(egui::accesskit::Role::TextInput)).next().expect("Drive's search box").rect().center();
    click(&mut d.h, search);
    d.type_text("zebra");
    d.frames(2);
    d.home_mut().selected = vec![Item::File("a1".into())];
    d.h.event(egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    d.frames(1);
    assert_eq!(press_copy(&mut d.h, egui::Key::C).as_deref(), Some("zebra"));
    assert!(d.home().clipboard.is_none(), "no file is copied");
}

/// The same choice for Photos, which reads the keys through the same function.
#[test]
fn s578_the_copy_keys_leave_marked_words_alone() {
    for words in [false, true] {
        let ctx = egui::Context::default();
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        let events =
            vec![key(egui::Key::C), egui::Event::Copy, key(egui::Key::X), egui::Event::Cut, key(egui::Key::V), egui::Event::Paste("x".into())];
        let mut got = None;
        ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            got = Some(ui.ctx().input_mut(|i| {
                let keys = super::input::clip_keys(i, words);
                (
                    keys,
                    i.events.iter().filter(|e| matches!(e, egui::Event::Copy | egui::Event::Cut)).count(),
                    i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
                )
            }));
        })
        .textures_delta
        .clear();
        assert_eq!(got, Some(if words { ((false, false, true), 2, false) } else { ((true, true, true), 0, false) }), "words marked: {words}");
    }
}

/// Sheets' own message window, as people see it (`Messages`, not the engine's box): its words can be
/// marked and copied, its title and button show the arrow.
#[test]
fn s578_a_sheets_message_can_be_copied() {
    const WORDS: &str = "The file is damaged";
    let mut session = gridcraft_engine::Session::new();
    session.new_workbook();
    let app = gridcraft_ui_egui::SheetApp::new(session, Default::default());
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, (app, messages, router): &mut (gridcraft_ui_egui::SheetApp, crate::messages::Messages, crate::input::Router)| {
            // The order of web.rs: the message window, then the grid without the window's keys.
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            messages.ui(app, &ctx);
            router.before_grid(&ctx, None);
            app.ui(ui);
            router.after_grid(&ctx);
            router.end_frame(&ctx);
        },
        (app, crate::messages::Messages::default(), crate::input::Router::default()),
    );
    real_fonts(&h.ctx);
    h.run_steps(4);
    h.state_mut().0.message = Some(("Couldn't open".into(), WORDS.into()));
    h.run_steps(3);
    assert!(h.state().0.message.is_none(), "Starbase's own window took the message");
    assert_eq!(over(&mut h, WORDS), CursorIcon::Text);
    assert_eq!(over(&mut h, "Couldn't open"), CursorIcon::Default);
    assert_eq!(over(&mut h, "Close"), CursorIcon::Default);
    mark(&mut h, WORDS);
    assert_eq!(press_copy(&mut h, egui::Key::C).as_deref(), Some(WORDS));
}

/// Words that name something in a window show the arrow, a sentence can be copied.
#[test]
fn s578_house_sentences_can_be_copied_and_labels_not() {
    let mut h = Harness::builder().with_size(vec2(600.0, 300.0)).build_ui(|ui| {
        crate::house::text(ui, "Your files were not saved.");
        crate::house::plain_words(ui, "Backups on");
        crate::house::note(ui, "The last 7 days.");
        crate::house::label(ui, "Size", "");
    });
    real_fonts(&h.ctx);
    h.run_steps(3);
    assert_eq!(over(&mut h, "Your files were not saved."), CursorIcon::Text);
    for words in ["Backups on", "The last 7 days.", "Size"] {
        assert_eq!(over(&mut h, words), CursorIcon::Default, "{words}");
    }
}

/// Sheets: cells chosen, and words of a message marked over them.
#[test]
fn s578_sheets_ctrl_x_with_words_marked_cuts_no_cells() {
    const WORDS: &str = "Not saved: the disk is full";
    let mut session = gridcraft_engine::Session::new();
    session.new_workbook();
    session.execute("cell.set", json!({"cell": "B2", "input": "hello"})).unwrap();
    session.execute("selection.set", json!({"cell": "B2"})).unwrap();
    let app = gridcraft_ui_egui::SheetApp::new(session, Default::default());
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut gridcraft_ui_egui::SheetApp| {
            starbase_design::ui::arrow_over_words(ui.ctx());
            app.logic(ui.ctx());
            app.ui(ui);
            starbase_design::ui::message_bar::show_editor(ui.ctx());
        },
        app,
    );
    real_fonts(&h.ctx);
    h.run_steps(4);
    let cut = |h: &Harness<'_, gridcraft_ui_egui::SheetApp>| h.state().session.clipboard.as_ref().map(|c| c.cut);
    for marked in [true, false] {
        starbase_design::ui::message_bar::say_until_closed(&h.ctx, "t", WORDS);
        h.run_steps(3);
        if marked {
            mark(&mut h, WORDS);
        } else {
            // The message goes with its words still marked: the cells are cut again.
            starbase_design::ui::message_bar::clear(&h.ctx, "t");
            h.run_steps(3);
        }
        press_cut(&mut h, starbase_design::copy_out::begin);
        assert_eq!(cut(&h), Some(!marked), "words marked: {marked}");
        assert_eq!(last_copied(&h).as_deref().map(str::trim_end), Some(if marked { WORDS } else { "hello" }));
    }
}
