//! Card 623: Format › Columns sets one, two or three columns, says which there are, and one Undo takes a
//! pick back.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui_kittest::Harness;
use serde_json::json;

use crate::columns::is_on;
use crate::shell_tests::{Win, menu, run, steps, type_text, window};

/// Each section's number of columns.
fn columns(h: &Harness<'static, Win>) -> Vec<u32> {
    h.state().app.session.doc.sections().iter().map(|(_, s)| s.columns.count).collect()
}

fn three_paragraphs() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    for (i, text) in ["First words", "Middle words", "Last words"].iter().enumerate() {
        if i > 0 {
            run(&mut h, "text.newParagraph", json!({}));
        }
        type_text(&mut h, text);
    }
    h
}

fn ticked(h: &Harness<'static, Win>) -> Vec<u32> {
    (1..=3).filter(|n| is_on(&h.state().app, *n)).collect()
}

#[test]
fn one_two_and_three_with_one_undo_each() {
    let mut h = three_paragraphs();
    assert_eq!((columns(&h), ticked(&h)), (vec![1], vec![1]));
    menu(&mut h, &["Format", "Columns", "Two"]);
    assert_eq!((columns(&h), ticked(&h)), (vec![2], vec![2]));
    menu(&mut h, &["Format", "Columns", "Three"]);
    assert_eq!((columns(&h), ticked(&h)), (vec![3], vec![3]));
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(columns(&h), [2], "one Undo, one step");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(columns(&h), [1]);
}

/// The fault itself: in a document with two columns the row took them away.
#[test]
fn the_ticked_one_again_changes_nothing() {
    let mut h = three_paragraphs();
    run(&mut h, "layout.columns", json!({"count": 2, "separator": true, "space": 20.0}));
    let rev = h.state().app.session.rev();
    menu(&mut h, &["Format", "Columns", "Two"]);
    assert_eq!((columns(&h), h.state().app.session.rev()), (vec![2], rev));
    menu(&mut h, &["Format", "Columns", "Three"]);
    let c = h.state().app.session.doc.last_section.columns.clone();
    assert_eq!((c.count, c.separator, c.space), (3, true, 20.0), "the gap and the line stay");
}

#[test]
fn selected_text_alone_and_sections_that_differ() {
    let mut h = three_paragraphs();
    // The middle paragraph.
    let (a, b) = (wordcraft_doc::Pos::body(1, 0), wordcraft_doc::Pos::body(1, 12));
    h.state_mut().app.session.sel = wordcraft_engine::Selection { anchor: a, focus: b };
    steps(&mut h, 2);
    let rev = h.state().app.session.rev();
    menu(&mut h, &["Format", "Columns", "One"]);
    assert_eq!((columns(&h), h.state().app.session.rev()), (vec![1], rev), "One in one column adds no breaks");
    menu(&mut h, &["Format", "Columns", "Two"]);
    assert_eq!(columns(&h), [1, 2, 1]);
    run(&mut h, "select.all", json!({}));
    assert_eq!(ticked(&h), [0; 0], "they differ, so none is ticked");
    menu(&mut h, &["Format", "Columns", "One"]);
    assert!(columns(&h).iter().all(|c| *c == 1), "{:?}", columns(&h));
}

#[test]
fn unequal_columns_are_not_two_and_more_options_opens_the_window() {
    let mut h = three_paragraphs();
    run(&mut h, "layout.columns", json!({"preset": "left"}));
    assert_eq!((columns(&h), ticked(&h)), (vec![2], vec![]));
    menu(&mut h, &["Format", "Columns", "Two"]);
    assert_eq!(ticked(&h), [2]);
    assert!(h.state().app.dialog.is_none());
    menu(&mut h, &["Format", "Columns", "More options…"]);
    assert!(h.state().app.dialog.is_some());
}
