//! Card 418: a file that did not open is told apart from one that did, through the real engine.
#![allow(clippy::expect_used, clippy::panic, reason = "tests")]
use super::{DAMAGED, Got, LOCKED, open, settled};
use wordcraft_ui_egui::{Services, WordApp};

fn app() -> WordApp {
    WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default())), Services::default())
}

fn docx(text: &str, password: Option<&str>) -> Vec<u8> {
    let doc = wordcraft_doc::Document::from_text(text);
    wordcraft_engine::io::save_bytes_with("a.docx", &doc, password, &Default::default()).expect("saved")
}

fn text(app: &WordApp) -> String {
    app.session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim().to_string()
}

#[test]
fn a_document_and_an_empty_file_open() {
    let mut a = app();
    assert_eq!(open(&mut a, "a.docx", &docx("Hello", None)), Got::Shown);
    assert_eq!(text(&a), "Hello");
    assert!(!a.session.dirty);
    assert_eq!(open(&mut a, "new.docx", b""), Got::Shown, "an empty file is a new document");
    assert_eq!(text(&a), "");
}

#[test]
fn a_damaged_file_and_a_text_file_named_docx_do_not_open() {
    let whole = docx("Hello", None);
    let cut = &whole[..whole.len() / 2];
    for (what, bytes) in [("cut", cut), ("text", b"Just some notes, not a Word file.\n".as_slice()), ("binary", &[0u8, 159, 146, 150])] {
        let mut a = app();
        assert_eq!(open(&mut a, "a.docx", bytes), Got::Failed(DAMAGED), "{what}");
        assert_eq!(text(&a), "", "{what}");
    }
}

#[test]
fn a_locked_file_is_open_only_once_its_password_was_right() {
    let mut a = app();
    let locked = docx("Secret", Some("pw"));
    let Got::Asking(before) = open(&mut a, "a.docx", &locked) else { panic!("no question asked") };
    assert_eq!(settled(&mut a, before), None, "the question is open");
    a.dialog = None; // Cancel
    assert_eq!(settled(&mut a, before), Some(Got::Failed(LOCKED)));

    let Got::Asking(before) = open(&mut a, "a.docx", &locked) else { panic!("no question asked") };
    let data = wordcraft_engine::cmd::insert::base64_encode(&locked);
    a.execute("file.open", serde_json::json!({"path": "a.docx", "data": data, "password": "pw"})).expect("opened");
    a.dialog = None;
    assert_eq!(settled(&mut a, before), Some(Got::Shown));
    assert_eq!(text(&a), "Secret");
}

/// The page is held read-only without comments and suggestions while a file is read (Viewing): the
/// document that arrives shows them again, for whoever opens it.
#[test]
fn comments_and_suggestions_show_in_the_document_that_arrives() {
    use crate::shell::{Mode, set_mode};
    for mode in [Mode::Editing, Mode::Suggesting] {
        for commenting in [false, true] {
            let mut a = app();
            set_mode(&mut a, Mode::Viewing);
            assert!(!a.session.view.show_markup, "control: hidden while held");
            assert_eq!(open(&mut a, "a.docx", &docx("Hello", None)), Got::Shown);
            if commenting {
                a.execute("view.commenting", serde_json::json!({"value": true})).expect("commenting");
            }
            set_mode(&mut a, mode);
            assert!(a.session.view.show_markup, "commenting {commenting}");
        }
    }
    let mut a = app();
    set_mode(&mut a, Mode::Viewing);
    open(&mut a, "a.docx", &docx("Hello", None));
    set_mode(&mut a, Mode::Viewing);
    assert!(!a.session.view.show_markup, "an older version is still shown without them");
}
