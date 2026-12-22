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
/// document that arrives shows them again, for whoever opens it. WordCraft opens it beside a page
/// with a name (the browser's title row names the blank one) and in place of an untouched one.
#[test]
fn comments_and_suggestions_show_in_the_document_that_arrives() {
    use crate::shell::{Mode, set_mode};
    for named in [true, false] {
        for mode in [Mode::Editing, Mode::Suggesting] {
            for commenting in [false, true] {
                let mut a = held(named);
                assert!(!a.session.view.show_markup, "control: hidden while held");
                assert_eq!(open(&mut a, "a.docx", &docx("Hello", None)), Got::Shown);
                assert!(!a.session.view.viewing, "both ways end the same: named {named}");
                if commenting {
                    a.execute("view.commenting", serde_json::json!({"value": true})).expect("commenting");
                }
                set_mode(&mut a, mode);
                assert!(a.session.view.show_markup, "named {named}, commenting {commenting}");
            }
        }
        let mut a = held(named);
        open(&mut a, "a.docx", &docx("Hello", None));
        set_mode(&mut a, Mode::Viewing);
        assert!(!a.session.view.show_markup, "an older version is still shown without them: named {named}");
    }
}

/// A blank page held while a file is read, named by the title row or not.
fn held(named: bool) -> WordApp {
    let mut a = app();
    if named {
        a.session.file_name = Some("Untitled document".into());
    }
    crate::shell::set_mode(&mut a, crate::shell::Mode::Viewing);
    a
}

/// The document arrives by itself: it must not take the keyboard from the box being typed in (the
/// title), or the rest of the name goes into the document.
#[test]
fn the_document_that_arrives_does_not_take_the_keyboard() {
    for named in [true, false] {
        for had in [false, true] {
            let mut a = held(named);
            a.canvas.want_focus = had;
            assert_eq!(open(&mut a, "a.docx", &docx("Hello", None)), Got::Shown);
            assert_eq!(a.canvas.want_focus, had, "named {named}");
        }
    }
}
