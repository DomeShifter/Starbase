//! Card 648: every PDF and print of Docs, each made by its own button, has the text as it was before the open
//! suggestions, and comments only where they were asked for.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;

use crate::bundled_fonts::EmojiFont;
use crate::pdf_wait::PdfWait;
use crate::shell_tests::{Win, body_text, click_target, keys, menu, run, steps, type_text, window, without_pdf_clock};
use crate::without_names::pdf_tests::all_of;

type H = Harness<'static, Win>;
type Files = Rc<RefCell<Vec<Vec<u8>>>>;

/// A document of `text`; what is printed or downloaded is kept.
fn docs(text: &str) -> (H, Files) {
    let mut h = window(1400.0);
    type_text(&mut h, text);
    let files = Files::default();
    let services = &mut h.state_mut().app.services;
    let got = files.clone();
    services.print = Some(Box::new(move |pdf: &[u8]| {
        got.borrow_mut().push(pdf.to_vec());
        Ok(())
    }));
    services.pick_save = Some(Box::new(|name: &str| Some(name.to_string())));
    let got = files.clone();
    services.download = Some(Box::new(move |_: &str, bytes: &[u8]| {
        got.borrow_mut().push(bytes.to_vec());
        Ok(())
    }));
    (h, files)
}

/// The words at `from..to` replaced by `with`, as a suggestion.
fn suggest(h: &mut H, (from, to): (usize, usize), with: &str) {
    run(h, "review.trackChanges", json!({"value": true}));
    run(h, "select.range", json!({"anchor": {"block": 0, "off": from}, "focus": {"block": 0, "off": to}}));
    type_text(h, with);
    assert!(!h.state().app.session.doc.revisions.is_empty() && body_text(h).contains(with));
}

fn press(h: &mut H, label: &str) {
    h.get(By::new().role(Role::Button).label(label)).click();
    steps(h, 3);
}

/// On the Print page: `label` is pressed there.
fn on_print(h: &mut H, label: &str) {
    keys(h, Modifiers::COMMAND, Key::P);
    steps(h, 3);
    press(h, label);
    keys(h, Modifiers::NONE, Key::Escape);
}

const WAYS: [&str; 5] = [
    "File > Download > PDF",
    "File > Download > PDF, without names",
    "Print",
    "Print > Save these pages as PDF",
    "Print > Save in another format > PDF",
];

fn ask(h: &mut H, way: &str) {
    match way {
        "File > Download > PDF" => menu(h, &["File", "Download", "PDF document (.pdf)"]),
        "File > Download > PDF, without names" => {
            menu(h, &["File", "Download", "PDF, without names"]);
            click_target(h, "nameless:download");
        }
        "Print" => on_print(h, "Print"),
        "Print > Save these pages as PDF" => on_print(h, "Save these pages as PDF…"),
        _ => on_print(h, "PDF document (*.pdf)"),
    }
}

/// The one file that `way` gives.
fn made(h: &mut H, files: &Files, way: &str) -> Vec<u8> {
    files.borrow_mut().clear();
    ask(h, way);
    let files = files.borrow();
    assert_eq!(files.len(), 1, "{way}: one press, one file");
    files[0].clone()
}

fn words(pdf: &[u8]) -> String {
    all_of(pdf)[0].1.clone()
}

#[test]
fn every_pdf_and_print_has_the_text_from_before_the_suggestions() {
    let (mut h, files) = docs("One two three");
    let before: Vec<_> = WAYS.iter().map(|w| without_pdf_clock(&made(&mut h, &files, w))).collect();
    suggest(&mut h, (4, 7), "zwei");
    let doc = h.state().app.session.doc.clone();
    let rev = h.state().app.session.rev();
    let after: Vec<_> = WAYS.iter().map(|w| without_pdf_clock(&made(&mut h, &files, w))).collect();
    let wrong: Vec<_> = WAYS.iter().zip(before.iter().zip(&after)).filter(|(_, (b, a))| b != a).map(|(w, _)| *w).collect();
    assert!(wrong.is_empty(), "these show the suggestions: {wrong:?}");
    let session = &h.state().app.session;
    assert!(session.rev() == rev && session.doc.revisions == doc.revisions && session.doc.body == doc.body, "the document stays as it is");
}

/// The preview shows the pages that are printed.
#[test]
fn the_print_page_counts_the_pages_without_the_suggestions() {
    let (mut h, files) = docs("One two three");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    for _ in 0..70 {
        run(&mut h, "text.newParagraph", json!({}));
    }
    type_text(&mut h, "Far down");
    assert!(h.state_mut().app.session.export_layout().pages.len() > 1);
    keys(&mut h, Modifiers::COMMAND, Key::P);
    steps(&mut h, 3);
    assert!(h.query_all_by_label("Sheet 1 of 1").next().is_some(), "one page without the suggestions");
    press(&mut h, "Print");
    assert_eq!(words(&files.borrow()[0]).trim(), "One two three");
}

/// Only Print has the tick "comments and changes", so only Print and what is beside it follow it.
#[test]
fn comments_are_on_the_paper_when_print_says_so_and_never_in_the_download() {
    let (mut h, files) = docs("One two three");
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 4}, "focus": {"block": 0, "off": 7}}));
    run(&mut h, "review.newComment", json!({"text": "Remarkable"}));
    // Hidden beside the page, they are still printed when that is ticked.
    h.state_mut().app.session.prefs.markup.comments = false;
    for (ticked, want) in [(false, [false; 5]), (true, [false, false, true, true, true])] {
        run(&mut h, "file.printMarkup", json!({"value": ticked}));
        let has = WAYS.map(|w| words(&made(&mut h, &files, w)).contains("Remarkable"));
        assert_eq!(has, want, "ticked: {ticked}");
    }
}

/// A PDF that waits for the colour emoji is the one that was asked for, not of what a colleague writes meanwhile.
#[test]
fn a_pdf_that_waits_has_the_words_it_was_asked_for() {
    for way in WAYS {
        let (mut h, files) = docs("One two \u{1F600}");
        let (wait, font) = (PdfWait::default(), Rc::new(Cell::new(EmojiFont::Coming)));
        let (w, f) = (wait.clone(), font.clone());
        h.state_mut().app.services.hold_pdf = Some(Box::new(move |ask| w.hold(ask, f.get())));
        ask(&mut h, way);
        let ctx = h.ctx.clone();
        wait.tick(&mut h.state_mut().app, &ctx, font.get());
        assert!(files.borrow().is_empty(), "{way}: it waits");
        run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}}));
        type_text(&mut h, "Meanwhile ");
        font.set(EmojiFont::Here);
        for _ in 0..3 {
            steps(&mut h, 1);
            wait.tick(&mut h.state_mut().app, &ctx, font.get());
        }
        let files = files.borrow();
        assert_eq!(files.len(), 1, "{way}");
        let text = words(&files[0]);
        assert!(text.contains("One two") && !text.contains("Meanwhile"), "{way}: {text}");
    }
}

/// An emoji that is only in a suggestion is not printed, so nothing waits for its font.
#[test]
fn a_suggested_emoji_makes_no_pdf_wait() {
    let (mut h, files) = docs("One two three");
    suggest(&mut h, (4, 7), "\u{1F600}");
    let wait = PdfWait::default();
    h.state_mut().app.services.hold_pdf = Some(Box::new(move |ask| wait.hold(ask, EmojiFont::Coming)));
    for way in WAYS {
        made(&mut h, &files, way);
    }
}
