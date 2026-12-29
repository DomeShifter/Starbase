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
    assert!(h.state_mut().state()["dialogs"]["columns"].is_object() && h.state().app.dialog.is_none(), "Docs' own window");
}

/// A selection that ends at the very start of the next section has nothing of that section in it: the
/// tick leaves it out, and so does a pick, whichever way the text was selected.
#[test]
fn a_selection_up_to_the_next_section_is_not_in_it() {
    for backwards in [false, true] {
        let mut h = three_paragraphs();
        // The middle paragraph gets two columns of its own, with a gap and a line.
        let middle = (wordcraft_doc::Pos::body(1, 0), wordcraft_doc::Pos::body(1, 12));
        h.state_mut().app.session.sel = wordcraft_engine::Selection { anchor: middle.0, focus: middle.1 };
        run(&mut h, "layout.columns", json!({"count": 2, "separator": true, "space": 20.0}));
        assert_eq!(columns(&h), [1, 2, 1]);
        let ends: Vec<usize> = h.state().app.session.doc.sections().iter().map(|(e, _)| *e).collect();
        let (from, to) = (wordcraft_doc::Pos::body(ends[0] + 1, 0), wordcraft_doc::Pos::body(ends[1] + 1, 0));
        let sel = |to: wordcraft_doc::Pos| {
            let from = from.clone();
            if backwards { wordcraft_engine::Selection { anchor: to, focus: from } } else { wordcraft_engine::Selection { anchor: from, focus: to } }
        };
        h.state_mut().app.session.sel = sel(to.clone());
        steps(&mut h, 2);
        assert_eq!(ticked(&h), [2], "backwards {backwards}");
        let rev = h.state().app.session.rev();
        menu(&mut h, &["Format", "Columns", "Two"]);
        assert_eq!((columns(&h), h.state().app.session.rev()), (vec![1, 2, 1], rev), "it stands so already");
        menu(&mut h, &["Format", "Columns", "Three"]);
        assert_eq!((columns(&h), ticked(&h)), (vec![1, 3, 1], vec![3]), "the next section keeps its own");
        let c = h.state().app.session.doc.sections()[1].1.columns.clone();
        assert_eq!((c.separator, c.space), (true, 20.0), "this section's gap and line, not the next one's");
        // Control: one letter further and the next section counts.
        h.state_mut().app.session.sel = sel(wordcraft_doc::Pos { off: 1, ..to });
        assert_eq!(ticked(&h), [0; 0], "backwards {backwards}: they differ");
    }
}
