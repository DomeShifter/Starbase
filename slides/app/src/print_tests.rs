//! Card 648: the print screen in Slides: what is chosen, seen and handed over.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]
use std::cell::RefCell;
use std::rc::Rc;

use egui::Event;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::*;
use crate::help_menu_tests::{Deck, press, ready, slides, steps};
use crate::shell_tests::harness_on_server;

type Got = Rc<RefCell<Vec<(String, Vec<u8>)>>>;

/// Nine slides, the third hidden, notes on the first, and a place where the PDFs arrive.
fn deck() -> (Deck, Got) {
    let mut h = ready();
    let got = Got::default();
    let keep = got.clone();
    let app = &mut h.state_mut().0.app;
    app.services.download = Some(Box::new(move |name: &str, b: &[u8]| keep.borrow_mut().push((name.into(), b.to_vec()))));
    for _ in 2..9 {
        app.run("slide.new", json!({})).unwrap();
    }
    app.run("slide.go", json!({"index": 0})).unwrap();
    app.run("slide.notes", json!({"text": "Say hello"})).unwrap();
    app.run("slide.go", json!({"index": 2})).unwrap();
    app.run("slide.hide", json!({})).unwrap();
    let doc = &app.session.active().unwrap().doc;
    assert!(doc.slides.len() == 9 && doc.slides[2].hidden && doc.slides[0].notes_text() == "Say hello", "control");
    steps(&mut h, 3);
    (h, got)
}

fn says(h: &Deck, words: &str) -> bool {
    h.query_by_label(words).is_some()
}

fn open(h: &Deck) -> bool {
    h.state().0.shell.print.is_open()
}

/// The button of the screen, not the toolbar's under it.
fn push(h: &mut Deck, name: &str) {
    let at = crate::shell::targets(&h.ctx);
    let at = &at[format!("print:{name}")];
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        steps(h, 1);
    }
    steps(h, 6);
}

fn pick(h: &mut Deck, field: &str, choice: &str) {
    h.query_all_by_label_contains(&format!("{field}: ")).next().unwrap().click();
    steps(h, 3);
    h.query_all_by_label(choice).last().unwrap().click();
    steps(h, 3);
}

fn type_text(h: &mut Deck, t: &str) {
    h.input_mut().events.push(Event::Text(t.into()));
    steps(h, 3);
}

fn choices(h: &Deck) -> Choices {
    h.state().0.shell.print.choices.clone().unwrap()
}

fn pages_in(pdf: &[u8]) -> usize {
    let text: Vec<u8> = pdf.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
    text.windows(11).filter(|w| w.starts_with(b"/Type/Page") && w[10] != b's').count()
}

/// The three ways in; the engine's own print page is not one of them any more.
#[test]
fn menu_toolbar_and_ctrl_p_open_the_same_screen() {
    let ways: [(&str, fn(&mut Deck)); 4] = [
        ("Ctrl+P", |h| press(h, "Ctrl+P")),
        ("the command", |h| {
            let (s, d) = h.state_mut();
            s.shell.run(&mut s.app, Some(&*d), "slides.print", json!({}));
            steps(h, 3);
        }),
        ("the engine's page", |h| {
            h.state_mut().0.app.run("app.backstage", json!({"page": "print"})).unwrap();
            steps(h, 4);
        }),
        ("Ctrl+P while a text box has the keys", |h| {
            h.get_by_label_contains("Slide 1").focus();
            press(h, "Ctrl+P");
        }),
    ];
    for (name, way) in ways {
        let (mut h, _) = deck();
        way(&mut h);
        assert!(open(&h) && !h.state().0.app.backstage_open(), "{name}");
        assert!(says(&h, "8 pages will print"), "{name}: the hidden slide stays out");
        press(&mut h, "Ctrl+P");
        assert!(open(&h) && !h.state().0.app.backstage_open(), "{name}: once more does nothing");
        press(&mut h, "Escape");
        assert!(!open(&h), "{name}");
    }
}

#[test]
fn ctrl_p_opens_nothing_over_a_window_or_a_show() {
    let (mut h, _) = deck();
    starbase_design::about::open(&h.ctx);
    steps(&mut h, 3);
    press(&mut h, "Ctrl+P");
    assert!(!open(&h));
    press(&mut h, "Escape");
    steps(&mut h, 4);
    assert!(!open(&h), "nor when it has gone");
    h.state_mut().0.app.run("show.fromStart", json!({})).unwrap();
    steps(&mut h, 2);
    press(&mut h, "Ctrl+P");
    h.state_mut().0.app.show = None;
    steps(&mut h, 4);
    assert!(!open(&h));
    press(&mut h, "Ctrl+P");
    assert!(open(&h), "control");
}

/// Every layout: the number on the screen, the pages of the PDF and its name.
#[test]
fn the_pdf_has_the_pages_the_screen_says() {
    let (mut h, got) = deck();
    press(&mut h, "Ctrl+P");
    let look = |h: &mut Deck, want: usize| {
        let words = if want == 1 { "1 page will print".to_string() } else { format!("{want} pages will print") };
        assert!(says(h, &words), "{words}");
        for button in ["print", "save"] {
            got.borrow_mut().clear();
            push(h, button);
            let got = got.borrow();
            assert_eq!(got.len(), 1, "{button}, once");
            assert_eq!(got[0].0, "Quarterly plan.pdf");
            assert_eq!(pages_in(&got[0].1), want, "{button}");
        }
        assert!(open(h), "the screen stays for another");
    };
    look(&mut h, 8);
    pick(&mut h, "What to print", "Handouts");
    look(&mut h, 2);
    pick(&mut h, "Slides on one page", "3, with lines for notes");
    look(&mut h, 3);
    pick(&mut h, "What to print", "Notes pages");
    look(&mut h, 8);
    pick(&mut h, "Slides", "This slide");
    look(&mut h, 1);
}

#[test]
fn hidden_slides_print_only_when_asked_for() {
    let (mut h, _) = deck();
    press(&mut h, "Ctrl+P");
    h.get_by_label("Hidden slides (1)").click();
    steps(&mut h, 3);
    assert!(says(&h, "9 pages will print"));
    h.get_by_label("Hidden slides (1)").click();
    steps(&mut h, 3);
    pick(&mut h, "Slides", "Some");
    type_text(&mut h, "2-4, 7");
    assert!(says(&h, "3 pages will print") && says(&h, "Slide 3 is hidden and left out"));
    pick(&mut h, "Slides", "This slide");
    assert!(says(&h, "1 page will print"), "the slide in view, also when it is hidden");
    let print = &h.state().0.shell.print;
    let laid = print.open.as_ref().unwrap().laid.as_ref().unwrap();
    assert_eq!(laid.options.slides, Some(vec![2]));
}

#[test]
fn which_slides_a_range_means() {
    let (h, _) = deck();
    let mut doc = Presentation::clone(&h.state().0.app.session.active().unwrap().doc);
    let some = |typed: &str, hidden: bool| Choices { which: Which::Some, typed: typed.into(), hidden, ..Choices::new(false) };
    assert_eq!(some("2-4, 7", true).slides(&doc, 0), Ok((vec![1, 2, 3, 6], vec![])));
    assert_eq!(some("2-4, 7", false).slides(&doc, 0), Ok((vec![1, 3, 6], vec![2])));
    assert_eq!(some("3", false).slides(&doc, 0), Err("Slide 3 is hidden and left out".into()));
    assert_eq!(some("12", false).slides(&doc, 0), Err("There are only 9 slides".into()));
    assert!(some("", false).slides(&doc, 0).is_err());
    let all = Choices::new(false);
    for i in 0..9 {
        std::sync::Arc::make_mut(&mut doc.slides[i]).hidden = true;
    }
    assert_eq!(all.slides(&doc, 0), Err(ALL_HIDDEN.into()));
    doc.slides.clear();
    for which in [Which::All, Which::This, Which::Some] {
        assert_eq!(Choices { which, ..all.clone() }.slides(&doc, 0), Err(EMPTY.into()));
    }
    assert_eq!(left_out(&[2, 4, 6]), "Slides 3, 5 and 7 are hidden and left out");
}

/// The screen for a presentation without slides: it says so, and there is nothing to press.
#[test]
fn an_empty_presentation_says_so() {
    let (mut h, got) = deck();
    let app = &mut h.state_mut().0.app;
    let ids: Vec<_> = app.session.active().unwrap().doc.slides.iter().map(|s| s.id.0).collect();
    app.run("slide.delete", json!({"ids": ids})).unwrap();
    assert!(h.state().0.app.session.active().unwrap().doc.slides.is_empty(), "control");
    press(&mut h, "Ctrl+P");
    assert!(open(&h) && says(&h, EMPTY));
    press(&mut h, "Enter");
    push(&mut h, "print");
    assert!(got.borrow().is_empty());
    press(&mut h, "Escape");
    assert!(!open(&h));
}

/// Looking, choosing and printing leave the presentation as it is: nothing to save, nothing to undo.
#[test]
fn printing_and_going_back_change_nothing() {
    for print in [false, true] {
        let (mut h, _) = deck();
        let mark = |h: &Deck| {
            let d = h.state().0.app.session.active().unwrap();
            (slides(h), d.revision, d.uid)
        };
        let bytes = |h: &Deck| deckcraft_engine::cmd::file::save_bytes(&h.state().0.app.session.active().unwrap().doc, "pptx").unwrap();
        let (before, file) = (mark(&h), bytes(&h));
        press(&mut h, "Ctrl+P");
        pick(&mut h, "What to print", "Handouts");
        pick(&mut h, "Paper", "Letter");
        h.get_by_label("Line around each slide").click();
        steps(&mut h, 2);
        for keys in ["Delete", "Ctrl+M", "Ctrl+D", "Ctrl+X", "Ctrl+V", "Page Down"] {
            press(&mut h, keys);
        }
        type_text(&mut h, "z");
        if print {
            press(&mut h, "Enter");
            steps(&mut h, 4);
        }
        press(&mut h, "Escape");
        steps(&mut h, 3);
        assert!(!open(&h));
        assert!(mark(&h) == before && bytes(&h) == file);
        press(&mut h, "Ctrl+M");
        assert!(mark(&h) != before, "control: the slides have the keys again");
    }
}

#[test]
fn choices_stay_until_another_presentation_is_open() {
    let (mut h, _) = deck();
    press(&mut h, "Ctrl+P");
    assert_eq!(choices(&h), Choices::new(starbase_design::paper_region::letter_here()));
    pick(&mut h, "What to print", "Notes pages");
    pick(&mut h, "Direction", "Landscape");
    pick(&mut h, "Paper", "A3");
    let mine = choices(&h);
    assert_eq!((mine.what, mine.landscape, mine.paper), (What::Notes, true, "a3"));
    press(&mut h, "Escape");
    press(&mut h, "Ctrl+P");
    assert_eq!(choices(&h), mine);
    press(&mut h, "Escape");
    *h.state().1.file.borrow_mut() = "f2".into();
    press(&mut h, "Ctrl+P");
    assert_eq!(choices(&h).what, What::Slides, "another file starts afresh");
}

/// Somebody else changes a slide: what is seen is what prints, until Refresh.
#[test]
fn a_change_underneath_waits_for_refresh() {
    let (mut h, got) = deck();
    press(&mut h, "Ctrl+P");
    assert!(h.query_by_label("Refresh").is_none());
    h.state_mut().0.app.run("slide.new", json!({})).unwrap();
    steps(&mut h, 3);
    assert!(says(&h, "The presentation has changed.") && says(&h, "8 pages will print"));
    push(&mut h, "save");
    assert_eq!(pages_in(&got.borrow()[0].1), 8);
    h.get_by_label("Refresh").click();
    steps(&mut h, 4);
    assert!(says(&h, "9 pages will print") && h.query_by_label("Refresh").is_none());
    push(&mut h, "save");
    assert_eq!(pages_in(&got.borrow()[1].1), 9);
}

/// One picture for a page and a size, a new one for each choice that changes the page, and when fonts come.
#[test]
fn the_preview_is_drawn_when_it_changes_and_not_every_frame() {
    let (mut h, _) = deck();
    press(&mut h, "Ctrl+P");
    let drawn = |h: &Deck| h.state().0.shell.print.open.as_ref().unwrap().drawn;
    steps(&mut h, 5);
    let first = drawn(&h);
    steps(&mut h, 20);
    assert_eq!(drawn(&h), first);
    h.get_by_label("Next page").click();
    steps(&mut h, 4);
    assert_eq!(drawn(&h), first + 1);
    h.state_mut().0.shell.print.fonts_came();
    steps(&mut h, 4);
    assert_eq!(drawn(&h), first + 2);
}

/// A failure is said in words, and the screen is still there to try again.
#[test]
fn a_pdf_that_cannot_be_handed_over_is_said() {
    let (mut h, _) = deck();
    h.state_mut().0.app.services.download = None;
    press(&mut h, "Ctrl+P");
    push(&mut h, "save");
    assert_eq!(message_bar::current(&h.ctx).map(|m| m.text), Some(NOT_SAVED.to_string()));
    assert!(open(&h));
}

/// Reading rights are enough to print, and the header and footer sit under More.
#[test]
fn a_viewer_prints_too() {
    let mut h = harness_on_server(true);
    steps(&mut h, 3);
    // The toolbar under it may have one of that name.
    let more = |h: &Deck| h.query_all_by_label("More").count();
    let under = more(&h);
    press(&mut h, "Ctrl+P");
    assert!(open(&h) && says(&h, "1 page will print"));
    assert_eq!(more(&h), under, "a slide fills the page: no header");
    pick(&mut h, "What to print", "Handouts");
    assert!(h.query_by_label("Header and footer").is_none());
    assert_eq!(more(&h), under + 1);
    h.query_all_by_label("More").last().unwrap().click();
    steps(&mut h, 3);
    h.get_by_label("Header and footer").click();
    steps(&mut h, 3);
    assert!(!choices(&h).header_footer);
}

/// How long the parts take, for the record: `cargo test hundred_slides -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn hundred_slides_measured() {
    let (h, _) = deck();
    let mut doc = Presentation::clone(&h.state().0.app.session.active().unwrap().doc);
    while doc.slides.len() < 100 {
        let s = doc.slides[doc.slides.len() % 9].clone();
        doc.slides.push(s);
    }
    for what in [What::Slides, What::Notes, What::Handouts] {
        let c = Choices { what, ..Choices::new(false) };
        let o = c.options(c.slides(&doc, 0).unwrap().0);
        let t = std::time::Instant::now();
        let list = pdf::pages(&doc, &o).unwrap();
        let laid = t.elapsed();
        let t = std::time::Instant::now();
        let _ = pdf::page_image(&doc, &list[0], 1.5, &RenderOpts::default());
        let seen = t.elapsed();
        let t = std::time::Instant::now();
        let bytes = pdf::export(&doc, &o).unwrap().len();
        println!("{what:?}: {} pages, list {laid:?}, one preview {seen:?}, PDF {:?}, {bytes} bytes", list.len(), t.elapsed());
    }
}
