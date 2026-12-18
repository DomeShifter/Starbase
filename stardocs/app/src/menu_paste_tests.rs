//! Card 366 slice 2: Paste from the Edit menu or the right-click menu reads the clipboard's
//! formatted copy too, and then pastes exactly as Ctrl+V does. The browser's `clipboard.read()`
//! cannot run here, so each test hands the page's answer to `pasting::read_done` (what the
//! read's async task calls) and lets the frame paste it, as the real flow does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::Event;
use egui_kittest::Harness;
use starbase_clipboard as clip;
use wordcraft_doc::StoryRef;

use crate::shell_tests::{Win, body_text, steps, window};

const HTML: &str = "<meta charset='utf-8'><google-sheets-html-origin><table xmlns=\"http://www.w3.org/1999/xhtml\" cellspacing=\"0\" cellpadding=\"0\" dir=\"ltr\" border=\"1\"><tbody><tr><td style=\"font-weight:bold;\">Name</td><td><a href=\"https://example.com/x\">Site</a></td></tr><tr><td>alpha</td><td>beta</td></tr></tbody></table>";
const PLAIN: &str = "Name\tSite\nalpha\tbeta";

/// The body as the test hook reports its tables, plus its text: what a person would compare.
fn shape(h: &mut Harness<'static, Win>) -> (serde_json::Value, String) {
    (crate::pasting::tables_state(&h.state().app.session.doc), body_text(h))
}

fn tables(h: &Harness<'static, Win>) -> usize {
    h.state().app.session.doc.story(StoryRef::Body).unwrap().iter().filter(|b| b.as_table().is_some()).count()
}

fn ctrl_v(h: &mut Harness<'static, Win>, plain: &str, html: &str) {
    clip::offer_paste_html(plain, html);
    h.input_mut().events.push(Event::Paste(plain.to_string()));
    steps(h, 3);
}

fn menu(h: &mut Harness<'static, Win>, plain: &str, html: Option<&str>) {
    crate::pasting::read_done(crate::pasting::begin_read(), Some((plain.to_string(), html.map(str::to_string))));
    steps(h, 3);
}

#[test]
fn s2_menu_paste_and_ctrl_v_give_the_same_document() {
    let mut a = window(1400.0);
    ctrl_v(&mut a, PLAIN, HTML);
    let mut b = window(1400.0);
    menu(&mut b, PLAIN, Some(HTML));
    assert_eq!(tables(&a), 1, "positive control: Ctrl+V made the table");
    assert_eq!(tables(&b), 1, "the menu paste made the table too");
    assert_eq!(shape(&mut a), shape(&mut b));
    let bold_and_link = crate::pasting::tables_state(&b.state().app.session.doc);
    assert_eq!(bold_and_link[0]["bold"], true);
    assert_eq!(bold_and_link[0]["links"], serde_json::json!(["https://example.com/x"]));
}

#[test]
fn s2_menu_paste_without_html_is_plain_text_like_ctrl_v() {
    let mut a = window(1400.0);
    a.input_mut().events.push(Event::Paste("one\ntwo".into()));
    steps(&mut a, 3);
    let mut b = window(1400.0);
    menu(&mut b, "one\ntwo", None);
    assert_eq!(tables(&b), 0);
    assert!(body_text(&mut b).contains("one") && body_text(&mut b).contains("two"));
    assert_eq!(shape(&mut a), shape(&mut b));
}

#[test]
fn s2_refused_read_shows_the_ctrl_v_note_and_pastes_nothing() {
    let mut h = window(1400.0);
    assert!(!clip::prompt_shown(), "positive control: no note before");
    crate::pasting::read_done(crate::pasting::begin_read(), None);
    steps(&mut h, 2);
    assert!(clip::prompt_shown(), "the refusal shows 'Press Ctrl+V now', never nothing");
    assert_eq!(tables(&h), 0);
    // It recovers: closing the note and trying again with an answer pastes.
    clip::close_prompt();
    menu(&mut h, PLAIN, Some(HTML));
    assert_eq!(tables(&h), 1);
}

#[test]
fn s2_a_read_that_never_answers_leaves_nothing_stuck() {
    let mut h = window(1400.0);
    // The read is pending and no answer comes: frames pass, nothing is pasted, no note, no flag.
    steps(&mut h, 5);
    assert_eq!(tables(&h), 0);
    assert!(!clip::prompt_shown());
    // The next try works.
    menu(&mut h, PLAIN, Some(HTML));
    assert_eq!(tables(&h), 1);
}

#[test]
fn s2_an_old_formatted_copy_is_not_used_for_a_plain_menu_paste() {
    let mut h = window(1400.0);
    // A formatted copy left by an earlier Ctrl+V that nobody took; the clipboard now holds plain text only.
    clip::offer_paste_html(PLAIN, HTML);
    menu(&mut h, "plain words", None);
    assert_eq!(tables(&h), 0, "the old html is not used for other text");
    assert!(body_text(&mut h).contains("plain words"));
}

#[test]
fn s2_an_empty_read_shows_the_note_like_a_refusal() {
    let mut h = window(1400.0);
    crate::pasting::read_done(crate::pasting::begin_read(), Some((String::new(), None)));
    steps(&mut h, 2);
    assert!(clip::prompt_shown());
    assert_eq!(tables(&h), 0);
}
