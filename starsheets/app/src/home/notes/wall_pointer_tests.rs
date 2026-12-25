//! Card 578: a note on the wall opens on a click and shows the arrow; a save problem can be copied.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;
use crate::pointer_check::{over, pointer_check};
use egui_kittest::Harness;

#[test]
fn s578_the_wall_shows_the_arrow_and_its_error_can_be_copied() {
    let mut notes = Notes { writable: true, book: Some(book::Notebook::default()), error: Some("The server said 500".into()), ..Notes::default() };
    assert!(notes.book.as_mut().unwrap().add("a", "Shopping", "milk", "t1"));
    let mut h = Harness::builder().with_size(vec2(900.0, 600.0)).build_ui_state(|ui, n: &mut Notes| drop(n.body(ui, &[], true, false)), notes);
    crate::home::driver::real_fonts(&h.ctx);
    h.run_steps(4);
    assert_eq!(over(&mut h, "The server said 500"), egui::CursorIcon::Text);
    assert_eq!(over(&mut h, "Shopping"), egui::CursorIcon::Default);
    let seen = pointer_check(&mut h, egui::Rect::EVERYTHING, &["The server said 500"]);
    for name in ["Share", "Show as a list", "New checklist"] {
        assert!(seen.iter().any(|s| s.contains(name)), "{name} was looked at: {seen:?}");
    }
}
