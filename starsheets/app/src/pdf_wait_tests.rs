//! Card 671: a PDF or a print waits for the spreadsheet's fonts, never for long, and says what it did.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::RefCell;
use std::rc::Rc;

use gridcraft_engine::Session;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;
use starbase_design::ui::message_bar;

use crate::pdf_wait::{Load, PdfWait, WebFonts};

struct Bench {
    ctx: egui::Context,
    app: SheetApp,
    wait: PdfWait,
    fonts: WebFonts,
    made: Rc<RefCell<Vec<&'static str>>>,
    time: f64,
}

/// A sheet with a word in Georgia, and one with a word in Verdana that isn't printed. Every font of the workbook is `rest`.
fn bench(rest: Load) -> Bench {
    let ctx = egui::Context::default();
    let (wait, fonts, made) = (PdfWait::default(), WebFonts::default(), Rc::new(RefCell::new(Vec::new())));
    let (w, f, c, saved, printed) = (wait.clone(), fonts.clone(), ctx.clone(), made.clone(), made.clone());
    let services = Services {
        download: Some(Box::new(move |_, _| saved.borrow_mut().push("pdf"))),
        print: Some(Box::new(move |_| printed.borrow_mut().push("print"))),
        own_print_fonts: true,
        hold_pdf: Some(Box::new(move |app, id, params| w.hold(app, id, params, &f, &c))),
        ..Default::default()
    };
    let mut app = SheetApp::new(Session::new(), services);
    app.session.execute("file.new", json!({})).unwrap();
    app.session.execute("cell.set", json!({"cell": "A1", "input": "Dvořák"})).unwrap();
    app.session.execute("home.fontName", json!({"range": "A1", "name": "Georgia"})).unwrap();
    app.session.execute("home.insertSheet", json!({})).unwrap();
    app.session.execute("cell.set", json!({"cell": "A1", "input": "Plzeň"})).unwrap();
    app.session.execute("home.fontName", json!({"range": "A1", "name": "Verdana"})).unwrap();
    app.session.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    for name in app.used_fonts() {
        fonts.set(&name, rest);
    }
    let mut b = Bench { ctx, app, wait, fonts, made, time: 0.0 };
    b.frame(0.0);
    b.app.session.print_fonts = gridcraft_ui_egui::print_fonts::of_screen(&b.ctx, None);
    b
}

impl Bench {
    fn frame(&mut self, seconds: f64) {
        self.time += seconds;
        let (wait, fonts, app) = (self.wait.clone(), self.fonts.clone(), &mut self.app);
        let input = egui::RawInput { time: Some(self.time), ..Default::default() };
        let mut out = self.ctx.run_ui(input, |ui| wait.tick(app, &fonts, ui.ctx()));
        out.textures_delta.clear();
    }

    fn says(&self) -> Option<String> {
        message_bar::current(&self.ctx).map(|m| m.text)
    }
}

#[test]
fn it_waits_while_a_font_is_coming_and_says_which_one_never_came() {
    for (id, what, busy, place) in
        [("file.exportPdf", "pdf", "Preparing the PDF…", "the PDF has"), ("file.print", "print", "Preparing to print…", "the print has")]
    {
        let mut b = bench(Load::Coming);
        b.app.run_or_alert(id, json!({}));
        b.frame(0.1);
        assert_eq!(b.says().as_deref(), Some(busy));
        b.frame(9.0);
        assert!(b.made.borrow().is_empty(), "{id} waits");
        b.frame(1.5);
        assert_eq!(*b.made.borrow(), [what], "{id}: ten seconds are enough");
        assert_eq!(b.says().unwrap(), format!("Couldn't load the font Georgia, so {place} another font in its place"));
        b.frame(20.0);
        assert_eq!(b.made.borrow().len(), 1, "once");
    }
}

/// The server has sent the font, but the screen doesn't draw in it yet: the PDF would have another one.
#[test]
fn a_font_that_has_only_just_come_is_waited_for() {
    let mut b = bench(Load::Got);
    b.app.run_or_alert("file.exportPdf", json!({}));
    b.frame(0.1);
    b.frame(0.1);
    assert!(b.made.borrow().is_empty());
}

/// A font that failed before is asked for again, and the PDF doesn't wait once it failed again.
#[test]
fn a_font_that_failed_gets_one_more_try() {
    let mut b = bench(Load::Failed);
    b.app.run_or_alert("file.exportPdf", json!({}));
    assert!(b.fonts.take_again() && !b.fonts.asked("Georgia"), "asked for again");
    b.frame(0.1);
    b.frame(0.1);
    assert!(b.made.borrow().is_empty());
    for name in b.app.used_fonts() {
        b.fonts.set(&name, Load::Failed);
    }
    b.frame(0.1);
    assert_eq!(*b.made.borrow(), ["pdf"]);
    assert!(b.says().unwrap().contains("Georgia"));
}

#[test]
fn another_sheet_on_the_page_is_not_the_one_asked_for() {
    let mut b = bench(Load::Coming);
    b.app.run_or_alert("file.print", json!({}));
    b.frame(0.1);
    b.app.session.execute("sheet.activate", json!({"sheet": 1})).unwrap();
    b.frame(0.1);
    b.frame(20.0);
    assert!(b.made.borrow().is_empty());
}

/// Fonts that are no web fonts never come: nothing waits for them.
#[test]
fn a_font_the_server_does_not_have_is_not_waited_for() {
    assert_eq!(crate::pdf_wait::menu_name("georgia"), Some("Georgia"));
    assert_eq!(crate::pdf_wait::menu_name("My Own Font"), None);
}
