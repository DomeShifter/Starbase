//! Card 355 S3d: Docs in public mode. A test plays the server: it hands `PublicDocs` the answers
//! the real routes give, in the real order (meta, then content), and reads every request it asks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_design::public_view::Gone;
use std::sync::atomic::{AtomicUsize, Ordering};
use wordcraft_ui_egui::{HostChrome, Services};

/// Copy commands still in the frame's output after the viewer's `logic` (the last frame run).
static COPIES: AtomicUsize = AtomicUsize::new(0);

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
            // The app asks the browser to copy something; the viewer's own frame decides if it leaves.
            ui.ctx().copy_text("secret".into());
            d.logic(ui.ctx());
            COPIES.store(ui.ctx().output(|o| o.commands.iter().filter(|c| matches!(c, egui::OutputCommand::CopyText(_))).count()), Ordering::SeqCst);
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

#[test]
fn view_only_refuses_copy_and_download_allowed_lets_it_through() {
    // Tests in one process share COPIES: run both cases in this one test, one after the other.
    for (download, kept) in [(false, 0), (true, 1)] {
        let mut h = open(download);
        h.run_steps(2);
        assert_eq!(COPIES.load(Ordering::SeqCst), kept, "download={download}");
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
    assert_eq!(h.state_mut().due(61.0, false), [Req::Meta], "a minute later");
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
    assert!(h.query_all_by_label_contains("No comments yet").next().is_none());
}
