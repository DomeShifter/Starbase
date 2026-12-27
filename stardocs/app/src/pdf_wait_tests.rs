//! Card 625: a PDF or a print waits for the colour emoji font, never for long, and says what it did.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui_kittest::Harness;
use serde_json::json;
use starbase_design::ui::message_bar;

use crate::bundled_fonts::EmojiFont;
use crate::pdf_wait::PdfWait;
use crate::shell_tests::{Win, run, steps, type_text, window};

struct Bench {
    h: Harness<'static, Win>,
    wait: PdfWait,
    font: Rc<Cell<EmojiFont>>,
    printed: Rc<RefCell<usize>>,
    saved: Rc<RefCell<Vec<String>>>,
}

const LOST: EmojiFont = EmojiFont::Missing { tries: 1, again: 1e9 };

fn bench(text: &str, font: EmojiFont) -> Bench {
    let mut h = window(1400.0);
    type_text(&mut h, text);
    let (wait, font) = (PdfWait::default(), Rc::new(Cell::new(font)));
    let (printed, saved) = (Rc::new(RefCell::new(0)), Rc::new(RefCell::new(Vec::new())));
    let services = &mut h.state_mut().app.services;
    let n = printed.clone();
    services.print = Some(Box::new(move |_| {
        *n.borrow_mut() += 1;
        Ok(())
    }));
    let names = saved.clone();
    services.download = Some(Box::new(move |path: &str, bytes: &[u8]| {
        assert!(bytes.starts_with(b"%PDF"));
        names.borrow_mut().push(path.to_string());
        Ok(())
    }));
    let (w, f) = (wait.clone(), font.clone());
    services.hold_pdf = Some(Box::new(move |ask| w.hold(ask, f.get())));
    Bench { h, wait, font, printed, saved }
}

impl Bench {
    /// `n` frames, with the wait looked at in each as the browser's program does. Gives the seconds they took.
    fn frames(&mut self, n: usize) -> f64 {
        let ctx = self.h.ctx.clone();
        let start = ctx.input(|i| i.time);
        for _ in 0..n {
            steps(&mut self.h, 1);
            self.wait.tick(&mut self.h.state_mut().app, &ctx, self.font.get());
        }
        ctx.input(|i| i.time) - start
    }

    fn bar(&self) -> String {
        message_bar::current(&self.h.ctx).map(|m| m.text).unwrap_or_default()
    }
}

#[test]
fn a_pdf_waits_for_the_font_and_is_made_once() {
    let mut b = bench("Hi \u{1F600}", EmojiFont::Coming);
    run(&mut b.h, "file.exportPdf", json!({}));
    run(&mut b.h, "file.exportPdf", json!({}));
    b.frames(3);
    assert!(b.saved.borrow().is_empty(), "made too early");
    assert!(b.bar().contains("Preparing the PDF…"), "{}", b.bar());
    b.font.set(EmojiFont::Here);
    b.frames(3);
    assert_eq!(b.saved.borrow().len(), 1);
    assert!(!b.bar().contains("Preparing") && !b.bar().contains("black and white"), "{}", b.bar());
}

#[test]
fn a_font_that_cannot_be_had_gives_black_and_white_and_says_so() {
    let mut b = bench("Hi \u{1F600}", LOST);
    run(&mut b.h, "file.saveAs", json!({"path": "Party.pdf", "format": "pdf", "copy": true}));
    b.frames(1);
    assert!(b.saved.borrow().is_empty(), "it is asked for once more first");
    b.frames(2);
    assert_eq!(b.saved.borrow().len(), 1);
    assert!(wordcraft_fonts::emoji::color_font_missing(), "no discs");
    assert!(b.bar().contains("they are in black and white in the PDF"), "{}", b.bar());
}

#[test]
fn a_print_waits_ten_seconds_at_most() {
    let mut b = bench("Hi \u{1F600}", EmojiFont::Coming);
    run(&mut b.h, "ui.print", json!({}));
    let mut waited = b.frames(2);
    assert!(b.bar().contains("Preparing to print…"), "{}", b.bar());
    while *b.printed.borrow() == 0 && waited < 60.0 {
        waited += b.frames(1);
    }
    assert!((10.0..12.0).contains(&waited), "{waited}");
    assert!(b.bar().contains("they print in black and white"), "{}", b.bar());
    b.frames(3);
    assert_eq!(*b.printed.borrow(), 1);
}

#[test]
fn without_an_emoji_or_with_the_font_nothing_waits() {
    for (text, font) in [("Hi", EmojiFont::NotAsked), ("Hi", LOST), ("Hi \u{1F600}", EmojiFont::Here)] {
        let mut b = bench(text, font);
        run(&mut b.h, "ui.print", json!({}));
        assert_eq!(*b.printed.borrow(), 1, "{text} {font:?}");
        run(&mut b.h, "file.exportPdf", json!({}));
        assert_eq!(b.saved.borrow().len(), 1, "{text} {font:?}");
        assert!(!b.bar().contains("Preparing"));
    }
}

#[test]
fn a_second_press_does_not_make_it_wait_longer() {
    let mut b = bench("Hi \u{1F600}", EmojiFont::Coming);
    run(&mut b.h, "ui.print", json!({}));
    let ctx = b.h.ctx.clone();
    let mut waited = b.frames(2);
    let mut pressed = false;
    while *b.printed.borrow() == 0 && waited < 60.0 {
        if waited > 6.0 && !pressed {
            pressed = true;
            let start = ctx.input(|i| i.time);
            run(&mut b.h, "ui.print", json!({}));
            waited += ctx.input(|i| i.time) - start;
        }
        waited += b.frames(1);
    }
    assert!(pressed && (10.0..12.0).contains(&waited), "{waited}");
}

/// The question is about the document on the page, not about what this tab has shown before.
#[test]
fn a_document_without_emoji_does_not_wait_after_one_that_had_some() {
    let mut b = bench("Hi \u{1F600}", EmojiFont::Coming);
    b.frames(1);
    assert!(wordcraft_fonts::emoji::emoji_met());
    let app = &mut b.h.state_mut().app;
    app.session.set_document(wordcraft_doc::Document::from_text("Plain words, \u{2122} and \u{2714}"));
    run(&mut b.h, "ui.print", json!({}));
    assert_eq!(*b.printed.borrow(), 1);
    b.font.set(LOST);
    run(&mut b.h, "file.exportPdf", json!({}));
    b.frames(2);
    assert_eq!(b.saved.borrow().len(), 1);
    assert_eq!(b.bar(), "");
}

#[test]
fn with_another_document_on_the_page_no_pdf_is_made_and_it_says_so() {
    let mut b = bench("Hi \u{1F600}", EmojiFont::Coming);
    run(&mut b.h, "file.exportPdf", json!({}));
    b.frames(2);
    b.h.state_mut().app.session.set_document(wordcraft_doc::Document::from_text("Another"));
    b.font.set(EmojiFont::Here);
    b.frames(3);
    assert!(b.saved.borrow().is_empty());
    assert!(b.bar().contains("no PDF was made"), "{}", b.bar());
}
