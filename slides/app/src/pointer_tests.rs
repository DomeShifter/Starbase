//! Card 578: Slides shows the arrow over every control; comments and what went wrong can be copied.

use egui::{CursorIcon, Rect};
use serde_json::json;

use super::{harness, harness_on_server};
use crate::pointer_check::{last_copied, mark, over, pointer_check, press_cut};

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

/// A shape chosen and a comment's words marked: Ctrl+X copies the words and the shape stays. With nothing
/// marked, and once the comments are closed, it cuts the shape.
#[test]
fn s578_slides_ctrl_x_with_a_comments_words_marked_cuts_no_shape() {
    const WORDS: &str = "Is this the newest picture?";
    for (marked, closed) in [(true, false), (false, false), (true, true)] {
        let mut h = harness();
        let app = &mut h.state_mut().app;
        app.run("comment.add", json!({ "text": WORDS })).unwrap();
        app.run("view.pane", json!({"pane": "comments"})).unwrap();
        app.run("insert.textBox", json!({"rect": [60, 380, 400, 60], "text": "Precious"})).unwrap();
        h.run_steps(4);
        if marked {
            mark(&mut h, WORDS);
            assert!(starbase_design::ui::words_selected(&h.ctx));
        }
        if closed {
            h.state_mut().app.run("view.pane", json!({"pane": "comments", "toggle": true})).unwrap();
        }
        h.run_steps(3);
        assert_eq!(h.state().app.session.active().unwrap().selection.shapes.len(), 1, "the new shape is still chosen");
        let shapes = |h: &egui_kittest::Harness<'_, super::State>| h.state().app.session.active().unwrap().doc.slides[0].shapes.len();
        let before = shapes(&h);
        press_cut(&mut h, starbase_design::copy_out::begin);
        let theirs = marked && !closed;
        assert_eq!(before - shapes(&h), usize::from(!theirs), "shapes cut; marked {marked}, comments closed {closed}");
        if theirs {
            assert_eq!(last_copied(&h).as_deref(), Some(WORDS));
        }
    }
}
