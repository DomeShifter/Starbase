//! Card 578 (James, 24 Dec 2026): Drive shows an arrow over buttons and plain words, and lets the
//! details, the file's own text and what went wrong be copied.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{CursorIcon, Rect, vec2};
use egui_kittest::Harness;
use serde_json::json;

use super::driver::{Driver, FakeServer, real_fonts};
use super::panel::TAB_DETAILS;
use super::{Item, textpreview};
use crate::pointer_check::{over, pointer_check};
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
    assert!(seen.len() > 10, "the side menu, the bar and the list: {seen:?}");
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
            egui_kittest::kittest::Queryable::get_by_label(&h, "Tree").click();
            h.run_steps(4);
        }
        for w in words {
            assert_eq!(over(&mut h, w), CursorIcon::Text, "{name}: {w}");
        }
    }
}

/// Sheets: the arrow over its bars, tabs and buttons; its message window's words can be copied.
#[test]
fn s578_sheets_shows_the_arrow_and_its_message_can_be_copied() {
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
    h.state_mut().message = Some(("Couldn't open".into(), "The file is damaged".into()));
    h.run_steps(3);
    assert_eq!(over(&mut h, "The file is damaged"), CursorIcon::Text);
    assert_eq!(over(&mut h, "Couldn't open"), CursorIcon::Default);
}
