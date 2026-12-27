//! Card 671: a PDF or a print waits for the spreadsheet's fonts, never for long, and says what it did.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::RefCell;
use std::rc::Rc;

use gridcraft_engine::Session;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;
use starbase_design::ui::message_bar;

use crate::pdf_wait::{Face, PdfWait, WebFonts};

struct Bench {
    ctx: egui::Context,
    app: SheetApp,
    wait: PdfWait,
    fonts: WebFonts,
    made: Rc<RefCell<Vec<&'static str>>>,
    time: f64,
}

const COMING: Option<u16> = None;
const GOT: Option<u16> = Some(200);
const REFUSED: Option<u16> = Some(503);
const REGULAR: Face = Face { bold: false, italic: false };
const BOLD: Face = Face { bold: true, italic: false };

/// A sheet with a word in Georgia, and one with a word in Verdana that isn't printed. `rest`: the server's answer for every
/// file of every font.
fn bench(rest: Option<u16>) -> Bench {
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
        fonts.ask(&name);
        for face in Face::ALL {
            if let Some(status) = rest {
                fonts.answered(&name, face, status);
            }
        }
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

    /// The server answers for every file of `name`, and the screen draws in what came.
    fn answer(&self, name: &str, status: impl Fn(Face) -> u16) {
        for face in Face::ALL {
            self.fonts.answered(name, face, status(face));
            if status(face) == 200 {
                self.fonts.on_screen.borrow_mut().get_or_insert_default().push((name.to_string(), face));
            }
        }
    }

    /// The same for every font of the workbook.
    fn answer_all(&self, status: impl Fn(Face) -> u16) {
        for name in self.app.used_fonts() {
            self.answer(&name, &status);
        }
    }

    /// A press on the line's ×.
    fn close(&self) {
        message_bar::clear(&self.ctx, "pdf-wait");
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
        let mut b = bench(COMING);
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
    let mut b = bench(GOT);
    b.app.run_or_alert("file.exportPdf", json!({}));
    b.frame(0.1);
    b.frame(0.1);
    assert!(b.made.borrow().is_empty());
}

/// A font that failed before is asked for again, and the PDF doesn't wait once it failed again.
#[test]
fn a_font_that_failed_gets_one_more_try() {
    let mut b = bench(REFUSED);
    b.app.run_or_alert("file.exportPdf", json!({}));
    assert!(b.fonts.take_again(), "asked for again");
    assert_eq!(b.fonts.ask("Georgia"), Face::ALL);
    b.frame(0.1);
    b.frame(0.1);
    assert!(b.made.borrow().is_empty());
    b.answer_all(|_| 503);
    b.frame(0.1);
    assert_eq!(*b.made.borrow(), ["pdf"]);
    assert!(b.says().unwrap().contains("Georgia"));
}

#[test]
fn another_sheet_on_the_page_is_not_the_one_asked_for() {
    let mut b = bench(COMING);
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

/// A bold that couldn't be loaded is asked for again, and only that; the line names it when it is printed. Bold cells had
/// regular letters, and nobody knew.
#[test]
fn a_bold_that_failed_is_asked_for_again_and_named() {
    let mut b = bench(COMING);
    b.app.session.execute("home.bold", json!({"range": "A1"})).unwrap();
    let only_bold_fails = |face: Face| if face == BOLD { 503 } else { 200 };
    b.answer_all(only_bold_fails);
    b.app.run_or_alert("file.exportPdf", json!({}));
    assert_eq!(b.fonts.ask("Georgia"), [BOLD], "only what is missing is asked for");
    b.frame(0.1);
    b.frame(0.1);
    assert!(b.made.borrow().is_empty(), "it waits for the answer");
    b.answer_all(only_bold_fails);
    b.frame(0.1);
    assert_eq!(*b.made.borrow(), ["pdf"]);
    assert_eq!(b.says().unwrap(), "Couldn't load the font Georgia Bold, so the PDF has another font in its place");
    // The next time the server has it.
    b.app.run_or_alert("file.exportPdf", json!({}));
    b.frame(0.1);
    b.answer_all(|_| 200);
    b.frame(0.1);
    assert_eq!((b.made.borrow().len(), b.says()), (2, None));
    b.app.run_or_alert("file.exportPdf", json!({}));
    assert_eq!(b.made.borrow().len(), 3, "nothing to wait for");
}

/// A bold that failed and isn't printed is nobody's concern.
#[test]
fn a_bold_that_failed_and_is_not_printed_is_not_named() {
    let mut b = bench(COMING);
    b.answer_all(|face| if face == BOLD { 503 } else { 200 });
    b.app.run_or_alert("file.exportPdf", json!({}));
    b.frame(0.1);
    b.answer_all(|face| if face == BOLD { 503 } else { 200 });
    b.frame(0.1);
    assert_eq!((b.made.borrow().len(), b.says()), (1, None));
}

/// Only the regular fails, or the server doesn't have it: the PDF waits for the new answer, not ten seconds, each time.
#[test]
fn a_regular_that_failed_alone_does_not_hold_up_every_pdf() {
    let mut b = bench(COMING);
    let answer = |status| move |face: Face| if face == REGULAR { status } else { 200 };
    b.answer_all(answer(0));
    for (n, status) in [(1, 0), (2, 404), (3, 503)] {
        b.app.run_or_alert("file.exportPdf", json!({}));
        b.frame(0.1);
        assert_eq!(b.fonts.ask("Georgia"), [REGULAR]);
        b.answer_all(answer(status));
        b.frame(0.1);
        assert_eq!(b.made.borrow().len(), n);
        assert_eq!(b.says().unwrap(), "Couldn't load the font Georgia, so the PDF has another font in its place");
    }
}

/// Some fonts have no bold or italic of their own: that is no failure.
#[test]
fn a_font_without_a_bold_is_neither_waited_for_nor_named() {
    let mut b = bench(COMING);
    b.app.session.execute("home.bold", json!({"range": "A1"})).unwrap();
    b.answer_all(|face| if face == REGULAR { 200 } else { 404 });
    b.app.run_or_alert("file.exportPdf", json!({}));
    assert_eq!((b.made.borrow().len(), b.says()), (1, None));
}

#[test]
fn the_last_one_asked_for_is_made_and_the_line_says_so() {
    for (first, then, what, words) in [
        ("file.exportPdf", "file.print", "print", "Preparing to print… The PDF asked for just before won't be made"),
        ("file.print", "file.exportPdf", "pdf", "Preparing the PDF… The print asked for just before won't be made"),
    ] {
        let mut b = bench(COMING);
        b.app.run_or_alert(first, json!({}));
        b.frame(0.1);
        b.frame(0.1);
        b.app.run_or_alert(then, json!({}));
        b.frame(0.1);
        assert_eq!(b.says().as_deref(), Some(words));
        b.app.run_or_alert(then, json!({}));
        b.frame(0.1);
        assert_eq!(b.says().as_deref(), Some(words), "the same again changes nothing");
        b.answer_all(|_| 200);
        b.frame(0.1);
        b.frame(20.0);
        assert_eq!((b.made.borrow().clone(), b.says()), (vec![what], None));
    }
}

#[test]
fn its_cross_stops_it() {
    for id in ["file.exportPdf", "file.print"] {
        let mut b = bench(COMING);
        b.app.run_or_alert(id, json!({}));
        b.frame(0.1);
        b.frame(0.1);
        b.close();
        b.frame(0.1);
        b.answer_all(|_| 200);
        b.frame(20.0);
        assert_eq!((b.made.borrow().len(), b.says()), (0, None), "{id}");
        b.app.run_or_alert(id, json!({}));
        assert_eq!(b.made.borrow().len(), 1, "asked for anew");
    }
}

/// Another message takes the line's place: closing that one stops nothing, and the line comes back.
#[test]
fn closing_another_message_does_not_stop_it() {
    let mut b = bench(COMING);
    b.app.run_or_alert("file.exportPdf", json!({}));
    b.frame(0.1);
    message_bar::say(&b.ctx, "other", "Made a copy", None);
    b.frame(0.1);
    b.frame(0.1);
    assert_eq!(b.says().as_deref(), Some("Made a copy"));
    message_bar::clear(&b.ctx, "other");
    b.frame(0.1);
    assert_eq!(b.says().as_deref(), Some("Preparing the PDF…"));
    b.answer_all(|_| 200);
    b.frame(0.1);
    assert_eq!(b.made.borrow().len(), 1);
}

/// The names of the files are those the server has.
#[test]
fn each_face_has_its_file() {
    assert_eq!(Face::ALL.map(Face::file), ["regular", "bold", "italic", "bolditalic"]);
}
