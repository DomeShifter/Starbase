//! Card 355 S3d: Docs in public mode. A test plays the server: it hands `PublicDocs` the answers
//! the real routes give, in the real order (meta, then content), and reads every request it asks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_design::public_view::Gone;
use wordcraft_ui_egui::{HostChrome, Services};

use egui::{Event, Key, Modifiers};

fn docx() -> Vec<u8> {
    docx_with(false)
}

/// A Word file; with `comment`, one comment by "Bob Example" on the text.
fn docx_with(comment: bool) -> Vec<u8> {
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default())), Services::default());
    app.run("text.insert", json!({ "text": "Spring season plan" })).unwrap();
    if comment {
        app.session.author = "Bob Example".into();
        app.run("select.all", json!({})).unwrap();
        app.run("review.newComment", json!({ "text": "Check the pitch dates" })).unwrap();
    }
    wordcraft_engine::io::save_bytes_with("fixture.docx", &app.session.doc, None, &Default::default()).unwrap()
}

fn meta(download: bool) -> String {
    json!({ "name": "Spring season plan.docx", "app": "docs", "download": download }).to_string()
}

fn docs() -> PublicDocs {
    let inbox = Inbox::default();
    let services = Services { inbox: Some(inbox.clone()), ..Services::default() };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default())), services)
        .with_chrome(HostChrome { title_bar: false, ribbon: false, status_bar: false });
    app.ui.language = "en".into();
    crate::looks::apply(&mut app);
    PublicDocs::new("abc123", inbox, app)
}

/// A page with the viewer open on a shared file (`download` = View only off).
fn open(download: bool) -> Harness<'static, PublicDocs> {
    open_with(download, docx())
}

fn open_with(download: bool, bytes: Vec<u8>) -> Harness<'static, PublicDocs> {
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, d: &mut PublicDocs| {
            egui_extras::install_image_loaders(ui.ctx());
            // The browser shell's frame: `logic`, then `ui` (public.rs, `browser::Shell`).
            d.logic(ui.ctx());
            d.ui(ui);
        },
        docs(),
    );
    let reqs = h.state_mut().due(0.0, false);
    assert_eq!(reqs, [Req::Meta, Req::Content], "the first frame asks meta and content, nothing else");
    h.state_mut().reply(Reply::Meta(200, meta(download)), 0.1);
    h.state_mut().reply(Reply::Content(200, bytes), 0.2);
    h.run_steps(6);
    h
}

#[test]
fn the_token_comes_from_the_fragment_only_in_public_mode() {
    assert_eq!(token_from("?view=public", "#pl=abc123").as_deref(), Some("abc123"));
    assert_eq!(token_from("", "#pl=abc123"), None, "no view=public: the normal app");
    assert_eq!(token_from("?view=public", ""), None);
    assert_eq!(token_from("?view=public&file=1", "#pl=a/../b"), None, "odd characters are refused");
    assert_eq!(token_from("?file=7", "#pl=abc"), None);
}

#[test]
fn public_mode_shows_the_document_and_only_the_public_header() {
    let h = open(false);
    assert_eq!(h.state().state(), State::Shown);
    assert!(h.query_by_label("Spring season plan.docx").is_some(), "the file name in the header");
    assert!(h.query_by_label("Shared with a public link").is_some());
    for label in ["File", "Edit", "View", "Insert", "Format", "Share", "Comments", "Version history", "Account", "Add a comment"] {
        assert!(h.query_by_label(label).is_none(), "{label} must not be in the public view");
    }
}

#[test]
fn the_document_shows_no_ruler() {
    let h = open(true);
    assert!(!h.state().app.session.view.ruler, "the approved mockup has no ruler");
}

#[test]
fn the_header_is_the_shared_one_view_only_or_download_never_both() {
    let h = open(false);
    assert!(h.query_by_label("View only").is_some());
    assert!(h.query_by_label("Download").is_none());
    let h = open(true);
    assert!(h.query_by_label("Download").is_some());
    assert!(h.query_by_label("View only").is_none());
}

#[test]
fn the_document_is_in_viewing_mode_so_typing_changes_nothing_and_nothing_is_queued() {
    let mut h = open(true);
    let before = h.state_mut().app.run("view.state", json!({})).unwrap();
    assert_eq!(before["viewing"], json!(true), "the document opens in Viewing mode");
    let _ = h.state_mut().app.run("text.insert", json!({ "text": "vandal" }));
    h.run_steps(4);
    assert!(!h.state().app.session.dirty, "no edit is ever kept");
    // An hour later nothing but meta is asked: no save, live, preview, words or grammar address.
    let reqs = h.state_mut().due(3600.0, false);
    assert_eq!(reqs, [Req::Meta]);
    for path in &h.state().asked {
        assert!(path.ends_with("/meta") || path.ends_with("/content"), "unexpected request {path}");
        assert!(path.starts_with("../api/public/abc123/"));
    }
}

/// Presses a key with `modifiers` (down, then up), one frame each.
fn press(h: &mut Harness<'static, PublicDocs>, modifiers: Modifiers, key: Key) -> Vec<String> {
    let mut out = send(h, Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    out.extend(send(h, Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }));
    out
}

/// Sends one input event and runs full frames (`logic` then `ui`); returns every text the frames
/// handed the browser to copy (each frame's final output, after the page drew).
fn send(h: &mut Harness<'static, PublicDocs>, e: Event) -> Vec<String> {
    h.input_mut().events.push(e);
    let mut out = Vec::new();
    for _ in 0..3 {
        h.step();
        out.extend(h.output().platform_output.commands.iter().filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        }));
    }
    out
}

/// A click in the document: the page takes the keyboard.
fn click_page(h: &mut Harness<'static, PublicDocs>) {
    let pos = egui::pos2(640.0, 300.0);
    let ev = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([Event::PointerMoved(pos), ev(true), ev(false)]);
    h.run_steps(3);
}

#[test]
fn view_only_refuses_a_real_copy_and_download_allowed_lets_it_through() {
    for download in [false, true] {
        let mut h = open(download);
        click_page(&mut h);
        press(&mut h, Modifiers::COMMAND, Key::A);
        assert!(h.state().app.session.selected_text().contains("Spring season plan"), "Ctrl+A selected the text (download={download})");
        // The browser sends its Copy event (eframe on the web: the key and the Copy event)...
        let by_event = send(&mut h, Event::Copy);
        // ...and a Ctrl+C key on its own (as the desktop shell sends it).
        let by_key = press(&mut h, Modifiers::COMMAND, Key::C);
        if download {
            for (how, got) in [("Copy event", &by_event), ("Ctrl+C", &by_key)] {
                assert!(got.iter().any(|t| t.contains("Spring season plan")), "{how} copies when download is allowed: {got:?}");
            }
        } else {
            assert!(by_event.is_empty() && by_key.is_empty(), "View only: nothing copied ({by_event:?} {by_key:?})");
            assert!(h.state().app.session.selected_text().contains("Spring season plan"), "the selection itself stays: only the copy is refused");
        }
    }
}

#[test]
fn view_only_ctrl_p_does_not_open_the_print_page() {
    for download in [false, true] {
        let mut h = open(download);
        click_page(&mut h);
        press(&mut h, Modifiers::COMMAND, Key::P);
        h.run_steps(3);
        assert_eq!(h.state().app.ui.backstage, download, "WordCraft's File > Print page opens only when download is allowed");
    }
}

#[test]
fn a_turned_off_link_clears_the_document_and_stops_asking() {
    let mut h = open(true);
    h.state_mut().reply(Reply::Meta(404, String::new()), 61.0);
    h.run_steps(3);
    assert_eq!(h.state().gone(), Some(Gone::Off));
    assert!(h.query_by_label("This link was turned off").is_some());
    assert!(h.query_by_label("Download").is_none(), "no header buttons on a message page");
    assert!(h.state_mut().due(200.0, true).is_empty(), "a gone link is not asked again");
}

#[test]
fn the_tab_coming_back_asks_meta_at_once() {
    let mut h = open(true);
    assert!(h.state_mut().due(5.0, false).is_empty(), "too soon");
    assert_eq!(h.state_mut().due(5.0, true), [Req::Meta], "visible again");
    assert!(h.state_mut().due(66.0, true).is_empty(), "not asked twice while the answer is on its way");
    h.state_mut().reply(Reply::Meta(200, meta(true)), 66.0);
    assert_eq!(h.state_mut().due(127.0, false), [Req::Meta], "a minute later");
}

#[test]
fn a_big_file_says_so() {
    let mut d = docs();
    let _ = d.due(0.0, false);
    d.reply(Reply::Meta(200, meta(true)), 0.0);
    d.reply(Reply::Content(413, Vec::new()), 0.0);
    assert_eq!(d.state(), State::TooBig);
}

#[test]
fn a_document_with_a_comment_shows_it_with_its_author_and_no_reply_box() {
    let mut h = open_with(true, docx_with(true));
    assert!(h.query_by_label("Bob Example").is_some(), "the comment's author");
    assert!(h.query_all_by_value("Check the pitch dates").next().is_some(), "the comment's text");
    assert!(h.query_all_by_label_contains("Reply").next().is_none(), "no reply box or button");
    assert!(h.query_by_label("Add a comment").is_none(), "no way to add one");
    // The comment card is WordCraft's own, as a signed-in View-only person sees it (its Resolve
    // icon is drawn too); in public mode it can change nothing that leaves the page.
    let asked = h.state().asked.len();
    h.get_by_label("Resolve").click();
    h.run_steps(4);
    assert!(!h.state().app.session.dirty, "a click on Resolve is never a change to keep");
    assert_eq!(h.state().asked.len(), asked, "and sends nothing");
}

#[test]
fn a_document_without_comments_has_no_comments_pane() {
    let h = open(true);
    assert!(h.query_by_label("Comments").is_none());
    assert!(h.query_all_by_label_contains("No comments or suggestions yet").next().is_none());
}

/// A Word file with one suggestion by "Bob Example": "old" typed over by "new" in Suggesting mode.
fn docx_with_suggestion() -> Vec<u8> {
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default())), Services::default());
    app.run("text.insert", json!({ "text": "Keep old words" })).unwrap();
    app.session.author = "Bob Example".into();
    app.run("review.trackChanges", json!({"value": true})).unwrap();
    app.run("select.range", json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 8}})).unwrap();
    app.run("text.insert", json!({ "text": "new" })).unwrap();
    wordcraft_engine::io::save_bytes_with("fixture.docx", &app.session.doc, None, &Default::default()).unwrap()
}

/// Card 360 S3: a public link lists a document's suggestions in the Comments panel, with who and
/// what, and no tick or cross: a visitor can change nothing.
#[test]
fn a_public_link_lists_suggestions_without_buttons() {
    let mut h = open_with(false, docx_with_suggestion());
    assert!(h.state().app.session.view.comments_pane, "a document with only suggestions opens the panel");
    let rows = h.state_mut().app.canvas.pane_suggestion_rows.clone();
    assert_eq!(rows.len(), 1, "one row for the replace: {rows:?}");
    assert_eq!((rows[0].author.as_str(), rows[0].line.as_str(), rows[0].buttons), ("Bob Example", "Replace: old with new", false));
    assert!(h.query_by_label("Accept").is_none() && h.query_by_label("Reject").is_none(), "no tick or cross");
    assert!(h.query_all_by_label_contains("No comments or suggestions yet").next().is_none());
}

/// Card 497: a visitor sees the suggestions as marks, no key settles one, and where copying is
/// allowed the copy has the text from before them.
#[test]
fn a_public_links_copy_is_from_before_the_suggestions() {
    for download in [false, true] {
        let mut h = open_with(download, docx_with_suggestion());
        assert!(h.state().app.session.view.show_markup, "the suggestions are marks");
        click_page(&mut h);
        press(&mut h, Modifiers::COMMAND, Key::A);
        for key in [Key::Delete, Key::Backspace, Key::Enter] {
            press(&mut h, Modifiers::NONE, key);
        }
        assert_eq!(h.state_mut().app.canvas.pane_suggestion_rows.len(), 1, "still open");
        press(&mut h, Modifiers::COMMAND, Key::A);
        let copied: Vec<String> = send(&mut h, Event::Copy).iter().map(|t| t.trim_end().to_string()).collect();
        let want: &[&str] = if download { &["Keep old words"] } else { &[] };
        assert_eq!(copied, want, "download={download}");
    }
}

/// Card 497: a document whose only change is formatting has no suggestion of words, but there is
/// something open all the same: the panel says so, and a visitor can settle nothing.
#[test]
fn a_public_link_opens_the_panel_for_formatting_alone() {
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default())), Services::default());
    app.run("text.insert", json!({ "text": "Keep these words" })).unwrap();
    app.run("review.trackChanges", json!({"value": true})).unwrap();
    app.run("select.range", json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 10}})).unwrap();
    app.run("format.bold", json!({})).unwrap();
    let bytes = wordcraft_engine::io::save_bytes_with("fixture.docx", &app.session.doc, None, &Default::default()).unwrap();
    let h = open_with(false, bytes);
    assert!(h.state().app.session.view.comments_pane, "the panel is open");
    assert!(h.query_by_label("1 other change").is_some());
    assert!(h.query_by_label("Accept all").is_none() && h.query_by_label("Reject all").is_none());
}

/// Card 360 S4: a public link shows no Accept all or Reject all in the Comments panel header.
#[test]
fn a_public_link_has_no_accept_all_or_reject_all() {
    let mut h = open_with(false, docx_with_suggestion());
    assert_eq!(h.state_mut().app.canvas.pane_suggestion_rows.len(), 1, "control: the suggestion is listed");
    assert!(h.query_by_label("Accept all").is_none() && h.query_by_label("Reject all").is_none());
}

#[test]
fn a_busy_server_is_asked_again_until_the_document_shows() {
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, d: &mut PublicDocs| {
            d.logic(ui.ctx());
            d.ui(ui);
        },
        docs(),
    );
    let d = h.state_mut();
    assert_eq!(d.due(0.0, false), [Req::Meta, Req::Content]);
    assert!((1..20).all(|t| d.due(f64::from(t), false).is_empty()), "not asked again while the answers are on their way");
    d.reply(Reply::Meta(503, String::new()), 20.0);
    d.reply(Reply::Content(503, Vec::new()), 20.0);
    assert!(d.due(20.1, false).is_empty() && d.wake_in(20.1) <= 1.0, "a short wait, and the page wakes for it");
    assert_eq!(d.due(21.2, false), [Req::Meta]);
    d.reply(Reply::Meta(200, meta(false)), 21.3);
    assert_eq!(d.due(21.4, false), [Req::Content]);
    d.reply(Reply::Content(0, Vec::new()), 21.5);
    assert!(d.due(21.6, false).is_empty());
    h.run_steps(2);
    assert!(h.query_by_label("This can't be shown right now. Trying again.").is_some());
    let d = h.state_mut();
    assert_eq!(d.due(23.7, false), [Req::Meta, Req::Content]);
    d.reply(Reply::Meta(200, meta(false)), 23.8);
    d.reply(Reply::Content(200, docx()), 23.9);
    h.run_steps(6);
    assert_eq!(h.state().state(), State::Shown);
    assert!(h.state_mut().due(50.0, false).is_empty());
}
