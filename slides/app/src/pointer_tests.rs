//! Card 578: Slides shows the arrow over every control; comments and what went wrong can be copied.

use egui::{CursorIcon, Rect};

use super::{harness, harness_on_server};
use crate::pointer_check::{over, pointer_check};

#[test]
fn s578_slides_shows_the_arrow_over_every_control() {
    let mut h = harness();
    let seen = pointer_check(&mut h, Rect::EVERYTHING, &[]);
    for name in ["File", "Slideshow", "Undo (Ctrl+Z)"] {
        assert!(seen.iter().any(|s| s == name), "{name} was looked at: {seen:?}");
    }
}

#[test]
fn s578_slides_save_problem_can_be_copied() {
    let mut h = harness_on_server(false);
    h.state_mut().1.lost = Some("Not saved: the disk is full".into());
    h.run_steps(3);
    assert_eq!(over(&mut h, "Not saved: the disk is full"), CursorIcon::Text);
}

#[test]
fn s578_what_slides_says_at_the_bottom_can_be_copied() {
    let mut h = harness();
    h.state_mut().app.notify("Couldn't open missing.pptx");
    h.run_steps(3);
    assert_eq!(over(&mut h, "Couldn't open missing.pptx"), CursorIcon::Text);
}
