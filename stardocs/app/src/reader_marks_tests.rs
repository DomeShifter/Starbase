//! Card 497: who may only read a document sees its open suggestions as marks, and can settle none of them.
//! Whoever may change it and picks Viewing reads the text with the suggestions accepted.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;
use starbase_design::ui::message_bar::current;
use wordcraft_render::{RenderOptions, render_page};

use crate::shell::{Mode, hold, read_only, set_mode};
use crate::shell_tests::{Win, body_text, click_containing, menu, run, steps, type_text, window, without_pdf_clock};

type H = Harness<'static, Win>;

/// "One two three" with "two" replaced by "zwei" as a suggestion, in Editing.
fn suggested() -> H {
    let mut h = window(1400.0);
    type_text(&mut h, "One two three");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 4}, "focus": {"block": 0, "off": 7}}));
    type_text(&mut h, "zwei");
    set_mode(&mut h.state_mut().app, Mode::Editing);
    steps(&mut h, 2);
    h
}

/// The right edge of the one line as it is laid out: further right with the struck word in it.
fn line_end(h: &mut H) -> u32 {
    let s = &mut h.state_mut().app.session;
    let l = s.layout();
    let img = render_page(&s.doc, &l.pages[0], 1.0, &RenderOptions::default());
    let px = img.pixels.as_chunks::<4>().0;
    let paper = px[0];
    px.iter().enumerate().filter(|(_, p)| **p != paper).map(|(i, _)| i as u32 % img.width).max().unwrap()
}

/// (viewing, marks shown, where the line ends)
fn shown(h: &mut H) -> (bool, bool, u32) {
    let end = line_end(h);
    let v = &h.state().app.session.view;
    (v.viewing, v.show_markup, end)
}

fn frame(h: &mut H, f: fn(&mut wordcraft_ui_egui::WordApp)) {
    f(&mut h.state_mut().app);
    steps(h, 2);
}

#[test]
fn a_reader_sees_the_suggestions_as_marks_and_can_settle_none() {
    let mut h = suggested();
    let marked = line_end(&mut h);
    frame(&mut h, read_only);
    assert_eq!(shown(&mut h), (true, true, marked), "read-only, the struck word is on the page");
    let text = body_text(&mut h);
    type_text(&mut h, "more");
    assert_eq!(body_text(&mut h), text, "typing is refused");
    run(&mut h, "view.commentsPane", json!({"value": true}));
    let rows = h.state().app.canvas.pane_suggestion_rows.clone();
    assert!(rows.len() == 1 && !rows[0].buttons, "listed without buttons: {rows:?}");
    for label in ["Accept", "Reject", "Accept all", "Reject all"] {
        assert!(h.query_by_label(label).is_none(), "{label}");
    }
    for id in ["review.accept", "review.reject", "review.acceptAll", "review.rejectAll"] {
        assert!(h.state_mut().app.run(id, json!({"whole": true})).is_err(), "{id}");
    }
    assert!(!h.state().app.session.doc.revisions.is_empty());
}

#[test]
fn a_reader_has_the_marks_again_after_an_older_version() {
    let mut h = suggested();
    let marked = line_end(&mut h);
    frame(&mut h, read_only);
    // The history shows an older version without marks; the document comes back in the same or a new session.
    for viewing in [true, false] {
        run(&mut h, "review.markup", json!({"value": "noMarkup"}));
        run(&mut h, "view.viewing", json!({"value": viewing}));
        frame(&mut h, read_only);
        assert_eq!(shown(&mut h), (true, true, marked), "came back viewing: {viewing}");
    }
}

#[test]
fn a_folder_move_leaves_the_marks_as_they_are() {
    for mode in [Mode::Editing, Mode::Suggesting] {
        let mut h = suggested();
        set_mode(&mut h.state_mut().app, mode);
        let marked = line_end(&mut h);
        frame(&mut h, hold);
        assert_eq!(shown(&mut h), (true, true, marked), "{mode:?}: read-only, and nothing jumps");
        set_mode(&mut h.state_mut().app, mode);
        assert_eq!(shown(&mut h), (false, true, marked), "{mode:?} again");
    }
    // Their own Viewing stays what it is, too.
    let mut h = suggested();
    set_mode(&mut h.state_mut().app, Mode::Viewing);
    let accepted = line_end(&mut h);
    frame(&mut h, hold);
    assert_eq!(shown(&mut h), (true, false, accepted));
}

/// Who may change the document and picks Viewing: as before, and the box says what it shows.
#[test]
fn your_own_viewing_shows_the_text_with_the_suggestions_accepted() {
    let mut h = suggested();
    let marked = line_end(&mut h);
    h.get(By::new().label_contains("Editing")).click();
    steps(&mut h, 3);
    click_containing(&mut h, "Read the text with all suggestions accepted");
    let (viewing, marks, end) = shown(&mut h);
    assert!(viewing && !marks && end < marked, "the struck word is gone: {end}, with marks {marked}");
    menu(&mut h, &["View", "Mode", "Editing: edit the document directly"]);
    assert_eq!(shown(&mut h), (false, true, marked));
    menu(&mut h, &["View", "Mode", "Viewing: read the text with all suggestions accepted"]);
    assert_eq!(shown(&mut h), (true, false, end));
}

/// The copy by the key and by the menu: the words, and what is said when all of them are only suggested.
#[test]
fn a_readers_copy_by_key_and_by_menu() {
    for commenting in [false, true] {
        let mut h = suggested();
        let got = Rc::new(RefCell::new(Vec::new()));
        let (g, ctx) = (got.clone(), h.ctx.clone());
        crate::pasting::wire_copy(&mut h.state_mut().app.services, ctx, move |text, html| {
            g.borrow_mut().push((text.trim_end().to_string(), html.is_some_and(|h| h.contains("zwei"))));
            true
        });
        let copies = |h: &mut H, from: usize, to: usize| {
            run(h, "select.range", json!({"anchor": {"block": 0, "off": from}, "focus": {"block": 0, "off": to}}));
            h.input_mut().events.push(egui::Event::Copy);
            steps(h, 3);
            // As the menu runs it: a refusal is said, not returned.
            crate::shell::run(&mut h.state_mut().app, "edit.copy", json!({}));
            steps(h, 3);
            (std::mem::take(&mut *got.borrow_mut()), current(&h.ctx).map(|m| m.text))
        };
        // "One zweitwo three": who may edit copies both words.
        assert_eq!(copies(&mut h, 0, 17), (vec![("One zweitwo three".to_string(), true); 2], None));
        if commenting {
            run(&mut h, "view.commenting", json!({"value": true}));
            steps(&mut h, 2);
        } else {
            frame(&mut h, read_only);
        }
        assert_eq!(copies(&mut h, 0, 17), (vec![("One two three".to_string(), false); 2], None), "commenting {commenting}");
        let said = Some("Nothing was copied: these words are only a suggestion so far.".to_string());
        assert_eq!(copies(&mut h, 4, 8), (Vec::new(), said), "commenting {commenting}");
    }
}

#[test]
fn a_readers_pdf_has_the_text_from_before_the_suggestions() {
    let pdf = |h: &mut H| without_pdf_clock(&h.state_mut().app.session.print_pdf(&json!({})).unwrap().0);
    let mut h = window(1400.0);
    type_text(&mut h, "One two three");
    let before = pdf(&mut h);
    run(&mut h, "review.trackChanges", json!({"value": true}));
    type_text(&mut h, " four");
    frame(&mut h, read_only);
    assert!(body_text(&mut h).contains("four"), "control: the suggestion is in the document");
    assert!(pdf(&mut h) == before, "and not on the paper");
}
