//! Card 458, through the real engine: only the file's own presentation is saved.
#![allow(clippy::expect_used, reason = "tests")]
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use deckcraft_engine::Session;
use deckcraft_ui_egui::{Services, SlideApp};
use serde_json::json;
use starbase_design::own_doc::{Door, NOT_THIS_FILE, Own, Turn};

use super::{drop_belongs, keep, shown};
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

#[test]
fn a_dropped_presentation_does_not_belong_a_picture_does() {
    for name in ["Other.pptx", "OTHER.PPTX", "a.potx", "a.ppsx", "a.deckcraft"] {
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
