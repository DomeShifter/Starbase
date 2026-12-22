//! Card 458, through the real engine: only the file's own document is saved into the file.
#![allow(clippy::expect_used, reason = "tests")]
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::json;
use starbase_design::own_doc::{DROPPED, DROPPED_PICTURE, Door, NOT_THIS_FILE, Own, Turn};
use wordcraft_ui_egui::{Services, WordApp};

use crate::opening::{Got, drop_belongs, keep, open, turned_away};

fn docx(text: &str) -> Vec<u8> {
    wordcraft_engine::io::save_bytes_with("a.docx", &wordcraft_doc::Document::from_text(text), None, &Default::default()).expect("saved")
}

fn words(bytes: &[u8]) -> String {
    let doc = wordcraft_engine::io::open_bytes("a.docx", bytes).expect("a document");
    doc.plain_text(wordcraft_doc::StoryRef::Body).trim().to_string()
}

/// The page as the link sets it up: Report is the file's own, and `sent` is what its file got.
struct Page {
    app: WordApp,
    own: Rc<Cell<Own>>,
    sent: Rc<RefCell<Vec<String>>>,
}

fn page() -> Page {
    let (own, sent) = (Rc::new(Cell::new(Own::default())), Rc::new(RefCell::new(Vec::new())));
    let mut services = Services::default();
    let (o, s) = (own.clone(), sent.clone());
    services.download = Some(Box::new(|_: &str, _: &[u8]| Ok(())));
    services.host_save = Some(Box::new(move |_: &str, bytes: &[u8], _: bool| {
        if !o.get().may_save() {
            return Err(NOT_THIS_FILE.into());
        }
        s.borrow_mut().push(words(bytes));
        Ok(())
    }));
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default())), services);
    assert_eq!(open(&mut app, "Report.docx", &docx("Report")), Got::Shown);
    let mut mine = Own::default();
    mine.placed(app.session.document_id());
    own.set(mine);
    Page { app, own, sent }
}

impl Page {
    fn keep(&mut self) -> Turn {
        let mut own = self.own.get();
        let turn = keep(&mut self.app, &mut own);
        self.own.set(own);
        turn
    }

    /// The page saw which document is in front, and did nothing about it yet.
    fn look(&mut self) {
        let mut own = self.own.get();
        own.look(Some(self.app.session.document_id()), |id| self.app.session.is_open(id));
        self.own.set(own);
    }

    fn text(&self) -> String {
        self.app.session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim().to_string()
    }

    fn typed(&mut self, text: &str) {
        self.app.run("text.insert", json!({ "text": text })).expect("typed");
    }
}

#[test]
fn another_document_is_never_saved_and_the_files_own_typing_is() {
    let mut p = page();
    let report = p.app.session.document_id();
    p.typed("Last words ");
    assert!(p.app.session.dirty, "control: typed, not saved");

    let data = wordcraft_engine::cmd::insert::base64_encode(&docx("Other"));
    p.app.run("file.open", json!({"path": "Other.docx", "data": data})).expect("Ctrl+O or a drop");
    assert_eq!(p.text(), "Other", "control: the engine put the other one in front");
    p.typed("more ");
    p.look();
    assert!(p.app.run("file.save", json!({})).is_err(), "Ctrl+S on it is refused");
    assert!(p.app.session.dirty, "and it does not count as saved");
    assert!(p.sent.borrow().is_empty(), "nothing went to Report's file");

    assert_eq!(p.keep(), Turn::Back(report));
    assert_eq!(p.text(), "Last words Report", "Report is back with its last typing");
    assert!(p.app.session.dirty, "which is still to be saved");
    assert_eq!(p.app.session.documents().len(), 1, "the other one is closed");
    p.app.run("file.save", json!({})).expect("saved");
    assert_eq!(*p.sent.borrow(), ["Last words Report"]);
    assert_eq!(p.keep(), Turn::Ours, "and it stays");
}

#[test]
fn a_new_document_goes_away_too() {
    let mut p = page();
    for made in ["file.new", "file.new"] {
        p.app.run(made, json!({})).expect("made");
        assert_eq!(p.text(), "", "control: a new page");
        assert!(matches!(p.keep(), Turn::Back(_)));
        assert_eq!(p.text(), "Report");
    }
    assert_eq!(p.app.session.documents().len(), 1);
}

#[test]
fn it_comes_back_read_only_as_it_was() {
    let mut p = page();
    p.app.run("view.viewing", json!({"value": true})).expect("a viewer's page");
    p.app.run("file.new", json!({})).expect("new");
    assert!(matches!(p.keep(), Turn::Back(_)));
    assert_eq!(p.text(), "Report");
    assert!(p.app.session.view.viewing);
}

#[test]
fn a_closed_file_leaves_a_blank_page_that_is_the_pages_own() {
    let mut p = page();
    p.app.run("file.close", json!({"force": true})).expect("closed");
    p.look();
    assert!(!p.own.get().may_save(), "what is left is not the file");
    assert_eq!(p.keep(), Turn::Gone);
    assert_eq!(p.text(), "");
    assert!(p.app.session.path.is_none() && !p.app.session.dirty);
    assert_eq!(p.keep(), Turn::Ours, "once, not every frame");
}

#[test]
fn a_dropped_document_or_list_does_not_belong_a_picture_does() {
    for name in ["Other.docx", "OTHER.DOCX", "a.odt", "a.rtf", "a.txt", "list.csv", "list.tsv", "list.xlsx", "a.pdf", "noending"] {
        assert!(!drop_belongs(name), "{name}");
    }
    for name in ["photo.png", "PHOTO.JPG", "a.webp", "a.emf", "Inter.ttf"] {
        assert!(drop_belongs(name), "{name}");
    }
}

#[test]
fn a_picture_that_cannot_go_in_is_not_sent_to_drive() {
    for name in ["plan.svg", "IMG_1.HEIC", "a.heif", "a.avif", "scan.tif", "scan.tiff"] {
        assert!(!drop_belongs(name), "{name}");
        assert_eq!(turned_away(name), DROPPED_PICTURE, "{name}");
    }
    for name in ["Other.docx", "list.csv", "a.pdf", "noending", ""] {
        assert_eq!(turned_away(name), DROPPED, "{name}");
    }
}

/// Mail merge and labels make another document: it goes away and the letter is as it was.
#[test]
fn mail_merge_and_labels_leave_the_letter_on_the_page() {
    // With the choices their dialogs ask for; without them the dialog opens first.
    for (made, choices) in [
        ("mailings.labels", json!({"text": "Ada"})),
        ("mailings.finish", json!({"records": "all"})),
        ("mailings.envelopes", json!({"delivery": "Ada"})),
    ] {
        let mut p = page();
        p.app.run("mailings.recipients", json!({"csv": "Name\nAda\nAlan"})).expect("a list");
        p.typed("Dear ");
        let letter = p.app.session.document_id();
        p.app.run(made, choices).expect("made");
        assert_ne!(p.app.session.document_id(), letter, "control: {made} makes another document");
        assert_eq!(p.keep(), Turn::Back(letter), "{made}");
        assert_eq!(p.text(), "Dear Report", "{made}");
        assert!(p.sent.borrow().is_empty());
    }
}

/// Without a link (the plain app) Open and New are the engine's own; Alt+Q is our menu search.
#[test]
fn alt_q_opens_the_menu_search() {
    let mut p = page();
    let mut shell = crate::shell::Shell::default();
    let ctx = egui::Context::default();
    assert!(!shell.searching());
    shell.door(&mut p.app, &ctx, None, Door::Search);
    assert!(shell.searching());
    assert_eq!(p.text(), "Report");
}
