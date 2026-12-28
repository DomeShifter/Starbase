//! Card 458, through the real engine: only the file's own presentation is saved.
#![allow(clippy::expect_used, reason = "tests")]
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use deckcraft_engine::Session;
use deckcraft_ui_egui::{Services, SlideApp};
use serde_json::json;
use starbase_design::own_doc::{Door, NOT_THIS_FILE, Own, Turn};

use super::{drop_belongs, keep, open, shown};
use crate::shell::{Drive, Saved, Shell};

/// The page as the link sets it up: a file of its own, and what the server got.
struct Page {
    app: SlideApp,
    own: Rc<Cell<Own>>,
    sent: Rc<RefCell<Vec<usize>>>,
}

fn page() -> Page {
    let (own, sent) = (Rc::new(Cell::new(Own::default())), Rc::new(RefCell::new(Vec::new())));
    let mut services = Services::default();
    let (o, s) = (own.clone(), sent.clone());
    services.host_save = Some(Box::new(move |_: &str, bytes: &[u8], _| {
        if !o.get().may_save() {
            return Err(NOT_THIS_FILE.into());
        }
        s.borrow_mut().push(bytes.len());
        Ok(())
    }));
    let mut app = SlideApp::new(Session::new(), services);
    app.start_for_host().expect("an empty one");
    let bytes = pptx();
    app.open_from_host(Some("Report.pptx"), &bytes);
    let mut mine = Own::default();
    mine.placed(shown(&app).expect("Report is open"));
    own.set(mine);
    Page { app, own, sent }
}

fn pptx() -> Vec<u8> {
    let mut s = Session::new();
    s.execute("file.new", &json!({})).expect("new");
    deckcraft_engine::cmd::file::save_bytes(&s.active().expect("open").doc, "pptx").expect("saved")
}

impl Page {
    fn keep(&mut self) -> Turn {
        let mut own = self.own.get();
        let turn = keep(&mut self.app, &mut own);
        self.own.set(own);
        turn
    }

    fn look(&mut self) {
        let mut own = self.own.get();
        own.look(shown(&self.app), |_| true);
        self.own.set(own);
    }

    fn dirty(&self) -> bool {
        self.app.session.active().is_some_and(|d| d.is_dirty())
    }
}

#[test]
fn another_presentation_is_never_saved_and_the_files_own_comes_back_unsaved() {
    let mut p = page();
    let report = shown(&p.app);
    p.app.run("slide.new", json!({})).expect("a change to Report");
    assert!(p.dirty(), "control: Report has a change that is not saved");
    let slides = p.app.session.active().map(|d| d.doc.slides.len());

    p.app.open_or_insert_bytes("Other.pptx", &pptx());
    assert_ne!(shown(&p.app), report, "control: the engine put the other one in front");
    p.look();
    assert!(p.app.run("file.save", json!({})).is_err(), "Ctrl+S on it is refused");
    assert!(p.sent.borrow().is_empty(), "and nothing went to Report's file");

    assert!(matches!(p.keep(), Turn::Back(_)));
    assert_eq!(shown(&p.app), report);
    assert_eq!(p.app.session.active().map(|d| d.doc.slides.len()), slides, "with its change");
    assert_eq!(p.app.session.documents().len(), 1, "the other one is closed");
    assert!(p.dirty(), "still to be saved");
    p.app.run("file.save", json!({})).expect("saved");
    assert_eq!(p.sent.borrow().len(), 1, "Report's change is saved");
    assert_eq!(p.keep(), Turn::Ours);
}

#[test]
fn a_new_one_goes_away_too_and_a_closed_file_is_gone() {
    let mut p = page();
    let report = shown(&p.app);
    p.app.run("file.new", json!({})).expect("made");
    assert!(matches!(p.keep(), Turn::Back(_)));
    assert_eq!(shown(&p.app), report);

    p.app.session.close_document(0);
    assert_eq!(p.keep(), Turn::Gone);
    p.app.run("file.new", json!({})).expect("new");
    assert_eq!(p.keep(), Turn::Gone, "a new one is not the file");
    assert!(!p.own.get().may_save());
}

/// The page before the first read: an empty presentation that is not the file.
fn before_the_file() -> Page {
    let mut p = page();
    p.app = SlideApp::new(Session::new(), std::mem::take(&mut p.app.services));
    p.app.start_for_host().expect("an empty one");
    let mut own = Own::default();
    own.stand_in(shown(&p.app).expect("the empty one"));
    p.own.set(own);
    p
}

#[test]
fn a_file_that_does_not_open_is_never_overwritten_by_the_empty_page() {
    let good = pptx();
    for damaged in [&b"not a presentation"[..], &b""[..], &good[..good.len() / 2]] {
        let mut p = before_the_file();
        let empty = shown(&p.app);
        let mut own = p.own.get();
        assert!(!open(&mut p.app, &mut own, "Report.pptx", damaged), "control: it does not open");
        p.own.set(own);
        assert_eq!(shown(&p.app), empty);
        assert_eq!(p.keep(), Turn::Ours, "the empty page stays, without a word about another file");

        p.app.run("slide.new", json!({})).expect("someone works on it");
        assert!(p.dirty(), "control: there is something to save");
        p.look();
        assert!(p.app.run("file.save", json!({})).is_err(), "Ctrl+S is refused");
        assert!(p.sent.borrow().is_empty(), "the damaged file keeps its bytes");

        let mut own = p.own.get();
        assert!(open(&mut p.app, &mut own, "Report.pptx", &good), "control: a good one opens");
        p.own.set(own);
        assert_eq!(p.app.session.documents().len(), 1, "the empty page is gone, with what was done on it");
        assert!(!p.dirty() && shown(&p.app) != empty, "the file is on the page, with nothing to save");
        p.app.run("slide.new", json!({})).expect("a change");
        p.app.run("file.save", json!({})).expect("saved");
        assert_eq!(p.sent.borrow().len(), 1, "and is saved");
    }
}

#[test]
fn a_dropped_presentation_does_not_belong_a_picture_does() {
    for name in ["Other.pptx", "OTHER.PPTX", "a.potx", "a.ppsx", "a.deckcraft", "a.ppt", "a.odp", "a.pptm", "a.docx", "a.pdf"] {
        assert!(!drop_belongs(name), "{name}");
    }
    for name in ["photo.png", "clip.mp4", "song.mp3", "outline.md", "outline.txt"] {
        assert!(drop_belongs(name), "{name}");
    }
}

/// Counts what the window asks of Starbase.
#[derive(Default)]
struct Asked {
    home: Cell<u32>,
    new: Cell<u32>,
}

impl Drive for Asked {
    fn name(&self) -> String {
        "Report.pptx".into()
    }
    fn saved(&self) -> Saved {
        Saved::Done
    }
    fn notice(&self) -> Option<String> {
        None
    }
    fn view_only(&self) -> bool {
        false
    }
    fn home(&self) {
        self.home.set(self.home.get() + 1);
    }
    fn new_presentation(&self) {
        self.new.set(self.new.get() + 1);
    }
    fn rename(&self, _stem: &str) {}
    fn pick_image(&self) {}
    fn take_picture(&self) -> Option<(String, Vec<u8>)> {
        None
    }
}

#[test]
fn the_keys_do_what_the_menu_does_and_open_nothing_here() {
    let mut p = page();
    let (mut shell, asked) = (Shell::new(crate::theme::Mode::Light), Asked::default());
    shell.door(&mut p.app, &asked, Door::Open);
    assert_eq!((asked.home.get(), asked.new.get()), (1, 0), "Open goes to Drive");
    shell.door(&mut p.app, &asked, Door::New);
    assert_eq!((asked.home.get(), asked.new.get()), (1, 1), "New is Starbase's own");
    assert!(!shell.search_key);
    shell.door(&mut p.app, &asked, Door::Search);
    assert!(shell.search_key, "the menu search");
    assert_eq!(p.app.session.documents().len(), 1);
    assert_eq!(p.keep(), Turn::Ours);
}

#[test]
fn the_keys_do_nothing_while_a_slideshow_runs() {
    let mut p = page();
    let (mut shell, asked) = (Shell::new(crate::theme::Mode::Light), Asked::default());
    p.app.start_show(0, false);
    assert!(p.app.show.is_some(), "control: the show runs");
    for door in [Door::Open, Door::New, Door::Search] {
        shell.door(&mut p.app, &asked, door);
    }
    assert_eq!((asked.home.get(), asked.new.get(), shell.search_key), (0, 0, false));
    assert!(p.app.show.is_some(), "and it goes on");
    p.app.show = None;
    shell.door(&mut p.app, &asked, Door::Open);
    assert_eq!(asked.home.get(), 1, "after it they work again");
}

/// `docProps/app.xml` of a saved presentation, or the same file with `by` in its place.
fn app_part(file: &[u8], by: Option<&str>) -> (String, Vec<u8>) {
    use std::io::{Cursor, Read, Write};
    const PART: &str = "docProps/app.xml";
    let mut from = zip::ZipArchive::new(Cursor::new(file)).expect("a package");
    let mut said = String::new();
    from.by_name(PART).expect("says who wrote it").read_to_string(&mut said).expect("text");
    let mut to = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..from.len() {
        let part = from.by_index_raw(i).expect("a part");
        if part.name() != PART {
            to.raw_copy_file(part).expect("copied");
        }
    }
    to.start_file(PART, zip::write::SimpleFileOptions::default()).expect("a part");
    to.write_all(by.unwrap_or(&said).as_bytes()).expect("written");
    (said, to.finish().expect("closed").into_inner())
}

/// Card 690: every presentation we save says so, also one opened from a PowerPoint or LibreOffice file.
/// The server reads it there: what doesn't say so is from outside, and is kept as it came.
#[test]
fn every_saved_presentation_says_who_wrote_it() {
    use deckcraft_engine::cmd::file::{open_presentation, save_bytes};
    for ending in ["pptx", "potx", "ppsx"] {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).expect("new");
        let new = save_bytes(&s.active().expect("open").doc, ending).expect("saved");
        assert!(app_part(&new, None).0.contains("<Application>DeckCraft</Application>"), "{ending}");
        for other in ["Microsoft Office PowerPoint", "LibreOffice/24.8.4.2$Linux_X86_64 LibreOffice_project/480"] {
            let theirs = format!(
                r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>{other}</Application><AppVersion>16.0000</AppVersion></Properties>"#
            );
            let from = app_part(&new, Some(&theirs)).1;
            let doc = open_presentation(&format!("Talk.{ending}"), &from).expect("opened");
            let said = app_part(&save_bytes(&doc, ending).expect("saved"), None).0;
            assert!(said.contains("<Application>DeckCraft</Application>") && !said.contains(other), "{ending}, from {other}: {said}");
        }
    }
}
