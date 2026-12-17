//! Card 366 slice 1a: Ctrl+V in Docs brings the browser's formatted copy (tables, bold, links).
//! The page's paste listener cannot run here, so each test offers what it would have stored
//! (`offer_paste_html`, the real server-side shape of a copy) and then sends the Paste event the
//! way eframe does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Modifiers};
use egui_kittest::Harness;
use serde_json::json;
use starbase_clipboard as clip;
use wordcraft_doc::StoryRef;

use crate::shell_tests::{Win, body_text, run, steps, type_text, window};

/// A Google Sheets copy of a 2 x 2 range: a bold header and a link, with its tab-separated text.
const SHEETS_HTML: &str = "<meta charset='utf-8'><google-sheets-html-origin><table xmlns=\"http://www.w3.org/1999/xhtml\" cellspacing=\"0\" cellpadding=\"0\" dir=\"ltr\" border=\"1\"><tbody><tr><td style=\"font-weight:bold;\">Name</td><td><a href=\"https://example.com/x\">Site</a></td></tr><tr><td>alpha</td><td>beta</td></tr></tbody></table>";
const SHEETS_PLAIN: &str = "Name\tSite\nalpha\tbeta";

fn paste(h: &mut Harness<'static, Win>, plain: &str) {
    h.input_mut().events.push(Event::Paste(plain.to_string()));
    steps(h, 3);
}

fn tables(h: &Harness<'static, Win>) -> usize {
    h.state().app.session.doc.story(StoryRef::Body).unwrap().iter().filter(|b| b.as_table().is_some()).count()
}

/// The first table: (rows, columns, a bold run, a link target).
fn first_table(h: &Harness<'static, Win>) -> Option<(usize, usize, bool, Option<String>)> {
    let doc = &h.state().app.session.doc;
    let t = doc.story(StoryRef::Body).unwrap().iter().find_map(|b| b.as_table())?;
    let paras: Vec<_> = t.rows.iter().flat_map(|r| r.cells.iter()).flat_map(|c| c.blocks.iter()).filter_map(|b| b.as_para()).collect();
    let bold = paras.iter().flat_map(|p| p.runs.iter()).any(|r| r.props.bold == Some(true));
    let link = paras.iter().flat_map(|p| p.runs.iter()).find_map(|r| r.props.link.clone());
    Some((t.rows.len(), t.grid.len(), bold, link))
}

#[test]
fn s1a_html_copy_pastes_as_a_table_with_bold_and_a_link() {
    let mut h = window(1400.0);
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    paste(&mut h, SHEETS_PLAIN);
    let (rows, cols, bold, link) = first_table(&h).expect("a table arrived");
    assert_eq!((rows, cols), (2, 2));
    assert!(bold, "the bold header stays bold");
    assert_eq!(link.as_deref(), Some("https://example.com/x"));
    // The test hook's `tables` (read by the browser kit) says the same.
    let hook = crate::pasting::tables_state(&h.state().app.session.doc);
    assert_eq!(hook, json!([{ "rows": 2, "cols": 2, "bold": true, "links": ["https://example.com/x"] }]));
}

#[test]
fn s1a_windows_line_ends_still_match() {
    let mut h = window(1400.0);
    // Excel on Windows: CRLF and a trailing newline; eframe hands the page LF.
    clip::offer_paste_html("Name\tSite\r\nalpha\tbeta\r\n", SHEETS_HTML);
    paste(&mut h, "Name\tSite\nalpha\tbeta\n");
    assert_eq!(first_table(&h).map(|t| (t.0, t.1)), Some((2, 2)));
}

#[test]
fn s1a_plain_text_only_is_unchanged() {
    let mut h = window(1400.0);
    paste(&mut h, "one\ntwo");
    assert_eq!(tables(&h), 0);
    assert!(body_text(&mut h).contains("one") && body_text(&mut h).contains("two"));
}

#[test]
fn s1a_html_for_other_text_is_ignored() {
    let mut h = window(1400.0);
    clip::offer_paste_html("something else copied before", SHEETS_HTML);
    paste(&mut h, "plain words");
    assert_eq!(tables(&h), 0, "an old formatted copy is not used for other text");
    assert!(body_text(&mut h).contains("plain words"));
}

#[test]
fn s1a_menu_paste_never_reuses_old_html_and_html_is_used_once() {
    let mut h = window(1400.0);
    // A frame with no Paste event (a menu Paste): the offered html is dropped.
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    steps(&mut h, 2);
    paste(&mut h, SHEETS_PLAIN);
    assert_eq!(tables(&h), 0, "the html offered before was not kept for a later paste");
    // Used once: a second paste of the same text gets no second table.
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    paste(&mut h, SHEETS_PLAIN);
    paste(&mut h, SHEETS_PLAIN);
    assert_eq!(tables(&h), 1);
}

#[test]
fn s1a_one_undo_removes_the_whole_paste() {
    let mut h = window(1400.0);
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    paste(&mut h, SHEETS_PLAIN);
    assert_eq!(tables(&h), 1);
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(tables(&h), 0);
}

#[test]
fn s1a_paste_replaces_a_selection() {
    let mut h = window(1400.0);
    type_text(&mut h, "old words");
    run(&mut h, "select.all", json!({}));
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    paste(&mut h, SHEETS_PLAIN);
    assert_eq!(tables(&h), 1);
    assert!(!body_text(&mut h).contains("old words"));
}

#[test]
fn s1a_paste_into_a_heading_and_into_a_cell_keeps_the_data() {
    let mut h = window(1400.0);
    run(&mut h, "para.style", json!({"style": "heading 1"}));
    type_text(&mut h, "Title");
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    paste(&mut h, SHEETS_PLAIN);
    assert_eq!(first_table(&h).map(|t| (t.0, t.1)), Some((2, 2)), "a table in a heading line");
    assert!(body_text(&mut h).contains("Title"));
    // Again, with the caret now somewhere in or after the table: no data is lost.
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    paste(&mut h, SHEETS_PLAIN);
    let text = body_text(&mut h);
    assert_eq!(text.matches("alpha").count(), 2, "both pastes kept their cells: {text}");
}

#[test]
fn s1a_prompt_path_gives_a_table() {
    let mut h = window(1400.0);
    // "Press Ctrl+V now": the page caught the paste, so it arrives without a Paste event.
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    let ctx = h.ctx.clone();
    crate::pasting::paste_late(&mut h.state_mut().app, &ctx, Some(SHEETS_PLAIN.to_string()));
    crate::pasting::end_frame();
    steps(&mut h, 2);
    assert_eq!(first_table(&h).map(|t| (t.0, t.1)), Some((2, 2)));
}

#[test]
fn s1a_ctrl_shift_v_stays_plain() {
    let mut h = window(1400.0);
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    let modifiers = Modifiers { command: true, shift: true, ..Default::default() };
    h.input_mut().events.push(Event::Key { key: egui::Key::V, physical_key: None, pressed: true, repeat: false, modifiers });
    paste(&mut h, SHEETS_PLAIN);
    assert_eq!(tables(&h), 0, "no formatted copy for Ctrl+Shift+V");
    assert!(body_text(&mut h).contains("alpha"));
}

/// What the engine's `clipboard_html` service would hand back now.
fn engine_html(h: &Harness<'static, Win>) -> Option<String> {
    (h.state().app.services.clipboard_html.as_ref().expect("wired"))()
}

#[test]
fn s1a_slot_is_emptied_at_the_frame_end() {
    let mut h = window(1400.0);
    let ctx = h.ctx.clone();
    // Positive control: before the frame ends the engine can take what was offered.
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    crate::pasting::offer_html_slot(&ctx, Some(SHEETS_PLAIN));
    assert_eq!(engine_html(&h).as_deref(), Some(SHEETS_HTML));
    assert_eq!(engine_html(&h), None, "taken once");
    // A copy nobody took does not wait for the next paste.
    clip::offer_paste_html(SHEETS_PLAIN, SHEETS_HTML);
    crate::pasting::offer_html_slot(&ctx, Some(SHEETS_PLAIN));
    crate::pasting::end_frame();
    assert_eq!(engine_html(&h), None);
    // And the later plain paste is plain.
    paste(&mut h, "plain later");
    assert_eq!(tables(&h), 0);
}
