//! Card 540: a copy saved from the Print page is a download, and nothing about the open document
//! changes. Through a window whose document is kept in a file (as the server link keeps it).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::path::{Path, PathBuf};

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_design::ui::message_bar::current;

use crate::local_tests::{Clock, Win, body_text, files_in, fixture, steps, type_text, wait_for_save, window};
use crate::localfile::{HAND_OUT_FAILS, HANDED_OUT, Saved, temp_dir};

/// Every "save a copy" button on Print, the ending its file gets, and what such a file holds.
const COPIES: [(&str, &str, &[u8]); 14] = [
    ("Save these pages as PDF…", "pdf", b"%PDF-"),
    ("PDF document (*.pdf)", "pdf", b"%PDF-"),
    ("Word document (*.docx)", "docx", b"word/document.xml"),
    ("Word XML Document (*.xml)", "xml", b"schemas.microsoft.com/office/2006/xmlPackage"),
    ("Word 2003 XML Document (*.xml)", "xml", b"schemas.microsoft.com/office/word/2003/wordml"),
    ("OpenDocument Text (*.odt)", "odt", b"application/vnd.oasis.opendocument.text"),
    ("OpenDocument Text Template (*.ott)", "ott", b"application/vnd.oasis.opendocument.text-template"),
    ("Flat OpenDocument Text (*.fodt)", "fodt", b"application/vnd.oasis.opendocument.text"),
    ("Rich Text Format (*.rtf)", "rtf", b"{\\rtf"),
    ("Web page (*.html)", "html", b"<html"),
    ("Markdown (*.md)", "md", b"First words"),
    ("LaTeX (*.tex)", "tex", b"\\documentclass"),
    ("Plain text (*.txt)", "txt", b"First words"),
    ("Page image (*.png)", "png", b"\x89PNG"),
];

fn holds(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|w| w == part)
}

fn is_word(bytes: &[u8]) -> bool {
    holds(bytes, b"word/document.xml") && !holds(bytes, b"vnd.oasis")
}

/// The text of a file as Docs would open it.
fn words(name: &str, bytes: &[u8]) -> String {
    let doc = wordcraft_engine::io::open_bytes(name, bytes).unwrap();
    doc.plain_text(wordcraft_doc::StoryRef::Body).trim().to_string()
}

/// A saved "Letter.docx" with "First words", open in a window whose dialogs give the suggested name,
/// as the browser's do.
fn letter(tag: &str, clock: &Clock) -> (Harness<'static, Win>, PathBuf, PathBuf) {
    let dir = temp_dir(&format!("copy-{tag}"));
    let path = dir.join("Letter.docx");
    fixture(&path, "First words");
    (opened(&dir, &path, clock), dir, path)
}

fn opened(dir: &Path, path: &Path, clock: &Clock) -> Harness<'static, Win> {
    HANDED_OUT.take();
    HAND_OUT_FAILS.set(None);
    let mut h = window(dir, Some(path.to_path_buf()), clock);
    h.state_mut().app.services.pick_save = Some(Box::new(|name: &str| Some(name.to_string())));
    h
}

fn key(h: &mut Harness<'static, Win>, m: Modifiers, k: Key) {
    h.input_mut().events.push(egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m });
    steps(h, 3);
}

fn open_print(h: &mut Harness<'static, Win>) {
    key(h, Modifiers::COMMAND, Key::P);
    assert!(h.state().app.ui.backstage, "Print is open");
}

fn press(h: &mut Harness<'static, Win>, label: &str) {
    h.get_by_label(label).click_accesskit();
    steps(h, 3);
}

/// What a copy may not change about the open document.
fn state(h: &Harness<'static, Win>) -> impl PartialEq + std::fmt::Debug + use<> {
    let s = &h.state().app.session;
    (s.path.clone(), s.dirty, s.rev(), s.undo_mark(), s.doc.core.revision, s.doc.core.modified.clone(), body_text(h), h.state().link.name())
}

#[test]
fn every_copy_is_one_download_and_the_open_file_goes_on_as_it_was() {
    for (label, ext, inside) in COPIES {
        for unsaved in [true, false] {
            let clock = Clock::default();
            let (mut h, dir, path) = letter(&format!("{ext}-{unsaved}-{}", label.len()), &clock);
            type_text(&mut h, "New ");
            if !unsaved {
                wait_for_save(&mut h, &clock);
            }
            open_print(&mut h);
            let (file, before) = (std::fs::read(&path).unwrap(), state(&h));
            assert_eq!(h.state().app.session.dirty, unsaved, "control");
            press(&mut h, label);

            let got = HANDED_OUT.take();
            assert_eq!(got.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), [format!("Letter.{ext}")], "{label}: one download");
            assert!(holds(&got[0].1, inside), "{label}: is what its name says");
            if ["docx", "odt", "rtf"].contains(&ext) {
                assert_eq!(words(&got[0].0, &got[0].1), "New First words", "{label}: opens");
            }
            assert!(std::fs::read(&path).unwrap() == file, "{label}: the open file was written");
            assert_eq!(state(&h), before, "{label}");

            key(&mut h, Modifiers::NONE, Key::Escape);
            type_text(&mut h, "Later ");
            wait_for_save(&mut h, &clock);
            let saved = std::fs::read(&path).unwrap();
            assert!(is_word(&saved), "{label}: the next save is still a Word file");
            assert_eq!(words("Letter.docx", &saved), "New Later First words", "{label}: and holds what was typed");
            assert_eq!(h.state().link.saved(), Saved::Done, "{label}");
            assert!(HANDED_OUT.take().is_empty(), "{label}: a later save is no download");
            assert_eq!(files_in(&dir), ["Letter.docx", "home"], "{label}");
        }
    }
}

#[test]
fn a_protected_documents_copy_is_protected_too() {
    let (mut h, ..) = letter("password", &Clock::default());
    h.state_mut().app.run("file.encrypt", json!({"password": "sesame"})).unwrap();
    open_print(&mut h);
    for label in ["Word document (*.docx)", "OpenDocument Text (*.odt)"] {
        press(&mut h, label);
        let got = HANDED_OUT.take();
        assert_eq!(got.len(), 1, "{label}");
        let e = wordcraft_engine::io::open_bytes(&got[0].0, &got[0].1).unwrap_err();
        assert!(wordcraft_engine::io::needs_password(&e), "{label}: {e}");
    }
}

/// The second lock: past the buttons, straight at the open file.
#[test]
fn another_format_is_never_saved_into_the_open_file_whoever_asks() {
    for name in ["Letter.odt", "Letter.dotx", "Letter.docm", "Letter.rtf", "Letter.ott", "Letter.xml"] {
        for command in ["file.save", "file.saveAs"] {
            let clock = Clock::default();
            let (mut h, _, path) = letter(&format!("lock-{name}-{command}"), &clock);
            type_text(&mut h, "New ");
            let file = std::fs::read(&path).unwrap();
            assert!(h.state_mut().app.run(command, json!({ "path": name })).is_err(), "{command} {name} is refused");
            steps(&mut h, 2);
            assert!(h.state().link.notice().is_some_and(|n| n.contains("another kind of file")), "{command} {name}: said");
            assert!(std::fs::read(&path).unwrap() == file, "{command} {name}: the file is as it was");
            assert!(h.state().app.session.dirty, "{command} {name}: still to be saved");
            wait_for_save(&mut h, &clock);
            let saved = std::fs::read(&path).unwrap();
            assert!(is_word(&saved), "{command} {name}");
            assert_eq!(words("Letter.docx", &saved), "New First words", "{command} {name}: the next save is the file's own");
        }
    }
}

/// Save As by its key offers Word's format, also for an OpenDocument file.
#[test]
fn save_as_by_key_leaves_an_opendocument_file_one() {
    let clock = Clock::default();
    let dir = temp_dir("copy-f12");
    let path = dir.join("Letter.odt");
    let doc = wordcraft_doc::Document::from_text("First words");
    std::fs::write(&path, wordcraft_engine::io::save_bytes_with("Letter.odt", &doc, None, &Default::default()).unwrap()).unwrap();
    let mut h = opened(&dir, &path, &clock);
    type_text(&mut h, "New ");
    key(&mut h, Modifiers::NONE, Key::F12);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    wait_for_save(&mut h, &clock);
    let saved = std::fs::read(&path).unwrap();
    assert!(holds(&saved, b"application/vnd.oasis.opendocument.text") && !holds(&saved, b"word/document.xml"));
    assert_eq!(words("Letter.odt", &saved), "New First words");
}

#[test]
fn a_copy_that_fails_says_so_over_print() {
    for (label, ..) in COPIES {
        let (mut h, _, path) = letter(&format!("fails-{}", label.len()), &Clock::default());
        let file = std::fs::read(&path).unwrap();
        open_print(&mut h);
        let before = state(&h);
        press(&mut h, label);
        assert!(current(&h.ctx).is_none(), "control: {label} works and says nothing");
        HAND_OUT_FAILS.set(Some("the disk is full"));
        press(&mut h, label);
        HAND_OUT_FAILS.set(None);
        let said = current(&h.ctx).unwrap_or_else(|| panic!("{label}: nothing said")).text;
        assert!(said.contains("the disk is full"), "{label}: {said}");
        assert!(h.state().app.ui.backstage, "{label}: Print stays");
        assert_eq!(state(&h), before, "{label}");
        assert!(std::fs::read(&path).unwrap() == file, "{label}");
    }
}

#[test]
fn a_copy_the_browser_refuses_is_said_in_plain_words() {
    let ctx = egui::Context::default();
    crate::shell::say_copy_failed(&ctx, "Couldn't download A.odt: JsValue(Error: no room\n  at f (x.js:1:2))");
    assert_eq!(current(&ctx).unwrap().text, "Couldn't download A.odt");
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn a_file_dropped_on_print_does_not_reach_the_document() {
    let (mut h, dir, _) = letter("drop", &Clock::default());
    let picture = dir.join("p.png");
    let png = wordcraft_engine::io::save_bytes_with("p.png", &wordcraft_doc::Document::from_text("x"), None, &Default::default()).unwrap();
    std::fs::write(&picture, png).unwrap();
    let drop = |h: &mut Harness<'static, Win>| {
        h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(picture.clone())));
        steps(h, 3);
    };
    // The browser takes the dropped files itself, before the window is drawn (web.rs).
    let taken = |h: &Harness<'static, Win>| {
        h.ctx.input_mut(|i| i.raw.dropped_files.push(std::sync::Arc::new(Dropped(picture.clone()))));
        crate::shell::take_drops(&h.state().app, &h.ctx).len()
    };
    h.state_mut().app.run("select.all", json!({})).unwrap();
    assert_eq!(taken(&h), 1, "control: on the page the browser gets it");
    open_print(&mut h);
    assert_eq!(taken(&h), 0, "over Print it does not");
    let before = state(&h);
    drop(&mut h);
    assert_eq!(state(&h), before);
    assert!(h.state().app.ui.backstage, "Print stays");
    key(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 3);
    assert_eq!(state(&h), before, "nor after leaving Print");
    drop(&mut h);
    assert_ne!(state(&h), before, "control: on the page the same drop goes in");
}
