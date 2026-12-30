//! Card 355 S3e: Slides in public mode. Native kittests with a fake network: what the viewer asks the
//! server (only `meta`, `content`, and `download` from the button), that nothing writes, the header
//! exactly as the shared bar draws it, the one-minute recheck, and the "link gone" pages.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use super::*;
use deckcraft_engine::Session;
use deckcraft_ui_egui::Services;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

#[derive(Default)]
struct Log(Rc<RefCell<Vec<Route>>>);

impl Net for Log {
    fn get(&self, route: Route) {
        self.0.borrow_mut().push(route);
    }
}

struct Run {
    page: Page,
    inbox: Inbox,
    asked: Rc<RefCell<Vec<Route>>>,
    now: f64,
    visible: bool,
    ready: bool,
}

fn deck_bytes(n: usize) -> Vec<u8> {
    let mut app = SlideApp::new(Session::new(), Services::default());
    app.run("file.new", json!({})).unwrap();
    for _ in 1..n {
        app.run("slide.new", json!({})).unwrap();
    }
    let mut doc = app.session.active().unwrap().doc.clone();
    let pres = std::sync::Arc::make_mut(&mut doc);
    std::sync::Arc::make_mut(&mut pres.slides[0]).comments =
        serde_json::from_value(json!([{"author": "Bob Example", "text": "Check the figures", "replies": [{"author": "Ada", "text": "Done"}]}]))
            .unwrap();
    deckcraft_engine::cmd::file::save_bytes(&doc, "pptx").unwrap()
}

fn meta(download: bool) -> Vec<u8> {
    json!({"name": "Quarterly review.pptx", "app": "slides", "download": download}).to_string().into_bytes()
}

fn start() -> Harness<'static, Run> {
    let log = Log::default();
    let asked = log.0.clone();
    let inbox: Inbox = Rc::new(RefCell::new(Vec::new()));
    let app = SlideApp::new(Session::new(), Services::default()).with_chrome(crate::shell::chrome());
    let page = Page::new(app, Box::new(log), inbox.clone());
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, s: &mut Run| {
            if !s.ready {
                return;
            }
            let visible = std::mem::take(&mut s.visible);
            s.page.logic(ui.ctx(), s.now, visible);
            s.page.ui(ui);
        },
        Run { page, inbox, asked, now: 0.0, visible: false, ready: false },
    );
    egui_extras::install_image_loaders(&h.ctx);
    starbase_design::fonts::install_shared_faces(&h.ctx);
    h.state_mut().ready = true;
    h.run_steps(2);
    h
}

fn reply(h: &mut Harness<'static, Run>, route: Route, status: u16, body: Vec<u8>) {
    h.state().inbox.borrow_mut().push(Reply { route, status, body });
    h.run_steps(3);
}

/// The link opened: meta then content answered, `download` as given.
fn shown(download: bool) -> Harness<'static, Run> {
    let mut h = start();
    reply(&mut h, Route::Meta, 200, meta(download));
    reply(&mut h, Route::Content, 200, deck_bytes(3));
    h
}

fn asked(h: &Harness<'static, Run>) -> Vec<Route> {
    h.state().asked.borrow().clone()
}

#[test]
fn s355e_public_mode_asks_meta_then_content_and_shows_the_slide() {
    let h = shown(false);
    assert_eq!(asked(&h), vec![Route::Meta, Route::Content]);
    assert_eq!(h.state().page.state(), State::Shown);
    assert_eq!(h.state().page.count(), 3);
    assert!(h.query_by_label("1 / 3").is_some(), "the slide counter");
    assert!(h.query_by_label("Full screen").is_some());
}

#[test]
fn s355e_the_header_is_the_shared_bar_view_only_badge_or_download_never_both() {
    let h = shown(false);
    assert!(h.query_by_label("Quarterly review.pptx").is_some(), "the file name");
    assert!(h.query_by_label("View only").is_some());
    assert!(h.query_by_label("Shared with a public link").is_some());
    assert!(h.query_by_label("Download").is_none(), "View only: no Download");
    let h = shown(true);
    assert!(h.query_by_label("Download").is_some());
    assert!(h.query_by_label("View only").is_none(), "Download allowed: no badge");
}

#[test]
fn s355e_no_menus_toolbar_share_account_or_notes_are_drawn() {
    let h = shown(true);
    for label in ["File", "Edit", "View", "Insert", "Format", "Slide", "Arrange", "Tools", "Share", "Present", "Notes", "Comments", "Undo (Ctrl+Z)"] {
        assert!(h.query_by_label(label).is_none(), "`{label}` must not be drawn in public mode");
    }
    // The only buttons: Download, Full screen and the two arrows.
    let names: Vec<String> = h.query_all_by_role(egui::accesskit::Role::Button).filter_map(|n| n.accesskit_node().label()).collect();
    assert!(names.iter().all(|n| matches!(n.as_str(), "Download" | "Full screen" | "Previous slide" | "Next slide")), "buttons: {names:?}");
}

#[test]
fn s355e_arrows_move_between_slides_and_stop_at_the_ends() {
    let mut h = shown(false);
    h.get_by_label("Next slide").click();
    h.run_steps(2);
    assert!(h.query_by_label("2 / 3").is_some(), "the Next arrow");
    h.get_by_label("Previous slide").click();
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert!(h.query_by_label("2 / 3").is_some(), "the Right key");
    h.key_press(egui::Key::ArrowRight);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert!(h.query_by_label("3 / 3").is_some(), "stops at the last slide");
    for _ in 0..4 {
        h.key_press(egui::Key::ArrowLeft);
    }
    h.run_steps(2);
    assert!(h.query_by_label("1 / 3").is_some(), "stops at the first slide");
}

#[test]
fn s355e_an_edit_attempt_changes_nothing_and_asks_the_server_for_nothing_new() {
    let mut h = shown(false);
    let before = asked(&h);
    let slides = h.state().page.count();
    for (m, k) in [
        (egui::Modifiers::COMMAND, egui::Key::Z),
        (egui::Modifiers::COMMAND, egui::Key::S),
        (egui::Modifiers::COMMAND, egui::Key::M),
        (egui::Modifiers::NONE, egui::Key::Delete),
        (egui::Modifiers::NONE, egui::Key::Enter),
        (egui::Modifiers::NONE, egui::Key::F2),
    ] {
        h.key_press_modifiers(m, k);
    }
    h.input_mut().events.push(egui::Event::Text("hello".into()));
    h.run_steps(4);
    assert_eq!(asked(&h), before, "no save, live, preview or any other request was queued");
    assert_eq!(h.state().page.count(), slides);
    let app = h.state().page.app.as_ref().unwrap();
    assert!(!app.session.documents().iter().any(|d| d.is_dirty()), "the presentation was not changed");
}

#[test]
fn s355e_view_only_refuses_copy_cut_print_and_save_and_a_download_link_allows_them() {
    for key in ["c", "C", "x", "p", "s"] {
        assert!(refuses(false, true, key), "Ctrl+{key} is refused on a View only link");
        assert!(!refuses(true, true, key), "Ctrl+{key} is allowed when the link may be downloaded");
    }
    assert!(!refuses(false, false, "c"), "a plain letter is never refused");
    assert!(!refuses(false, true, "ArrowRight"), "the arrows still work");
    // Card 697: the same keys on a Russian keyboard, which types other letters there.
    let ctrl = starbase_design::browser_keys::Held { command: true, ..Default::default() };
    for (key, code) in [("с", "KeyC"), ("ч", "KeyX"), ("з", "KeyP"), ("ы", "KeyS")] {
        let press = starbase_design::browser_keys::Keyboard::new(false).read(key, code, ctrl).unwrap();
        assert!(refuses(false, true, &press.key), "Ctrl+{key} is refused too");
    }
    let h = start();
    assert!(h.state().page.view_only_flag().get(), "View only until meta has said otherwise");
    let h = shown(true);
    assert!(!h.state().page.view_only_flag().get());
    let h = shown(false);
    assert!(h.state().page.view_only_flag().get());
}

#[test]
fn s355e_meta_is_asked_again_after_a_minute_and_when_the_tab_shows_again() {
    let mut h = shown(false);
    assert_eq!(asked(&h), vec![Route::Meta, Route::Content]);
    h.state_mut().now = 30.0;
    h.run_steps(2);
    assert_eq!(asked(&h).len(), 2, "not yet");
    h.state_mut().now = 61.0;
    h.run_steps(2);
    assert_eq!(asked(&h), vec![Route::Meta, Route::Content, Route::Meta], "after 60 s");
    reply(&mut h, Route::Meta, 200, meta(false));
    h.state_mut().now = 70.0;
    h.state_mut().visible = true;
    h.run_steps(2);
    assert_eq!(asked(&h).len(), 4, "the tab showing again asks at once");
}

#[test]
fn s355e_a_link_turned_off_drops_the_presentation_and_says_so() {
    let mut h = shown(false);
    assert!(h.state().page.holds_presentation());
    h.state_mut().now = 61.0;
    h.run_steps(2);
    reply(&mut h, Route::Meta, 404, br#"{"error":"Not found."}"#.to_vec());
    assert!(!h.state().page.holds_presentation(), "the document is cleared from memory");
    assert!(h.query_by_label(public_view::OFF_HEADING).is_some());
    assert!(h.query_by_label("Download").is_none() && h.query_by_label("View only").is_none(), "no header buttons");
    assert!(h.query_by_label("Full screen").is_none());
    for (status, heading) in [(410, public_view::EXPIRED_HEADING), (401, public_view::PASSWORD_HEADING)] {
        let mut h = shown(false);
        h.state_mut().now = 61.0;
        h.run_steps(2);
        reply(&mut h, Route::Meta, status, Vec::new());
        assert!(h.query_by_label(heading).is_some(), "{status}");
        assert!(!h.state().page.holds_presentation());
    }
}

#[test]
fn s355e_a_file_that_is_not_a_presentation_is_cant_be_opened_not_a_blank_page() {
    let mut h = start();
    reply(&mut h, Route::Meta, 200, meta(false));
    reply(&mut h, Route::Content, 200, b"not a zip".to_vec());
    assert!(h.query_by_label(public_view::BROKEN_HEADING).is_some());
    assert!(!h.state().page.holds_presentation());
}

#[test]
fn s355e_too_big_says_so_and_offers_download_only_when_allowed() {
    for allowed in [false, true] {
        let mut h = start();
        reply(&mut h, Route::Meta, 200, meta(allowed));
        reply(&mut h, Route::Content, 413, Vec::new());
        assert!(h.query_by_label(public_view::TOO_BIG_HEADING).is_some());
        assert_eq!(h.query_by_label("Download").is_some(), allowed);
    }
}

#[test]
fn s355e_download_asks_the_server_only_from_the_button_and_only_when_allowed() {
    let mut h = shown(true);
    h.get_by_label("Download").click();
    h.run_steps(2);
    assert_eq!(asked(&h), vec![Route::Meta, Route::Content, Route::Download]);
    reply(&mut h, Route::Download, 200, b"the original".to_vec());
    assert_eq!(h.state_mut().page.take_saved(), vec![("Quarterly review.pptx".to_string(), b"the original".to_vec())]);
    // View only: there is no button, and a reply that shows up anyway is dropped.
    let mut h = shown(false);
    reply(&mut h, Route::Download, 200, b"the original".to_vec());
    assert!(h.state_mut().page.take_saved().is_empty());
    assert_eq!(asked(&h), vec![Route::Meta, Route::Content]);
}

#[test]
fn s355e_the_address_decides_public_mode_and_only_a_plain_token_counts() {
    assert_eq!(token_from("?view=public", "#pl=abc123").as_deref(), Some("abc123"));
    assert_eq!(token_from("view=public", "#pl=abc123").as_deref(), Some("abc123"));
    assert_eq!(token_from("?view=public&file=7", "#pl=abc123"), None, "the query is exactly view=public");
    assert_eq!(token_from("?file=7", "#pl=abc123"), None);
    assert_eq!(token_from("?view=public", ""), None);
    assert_eq!(token_from("?view=public", "#pl="), None);
    assert_eq!(token_from("?view=public", "#pl=../../api/files"), None, "no path in a token");
}

#[test]
fn s355e_comments_show_read_only_with_their_authors() {
    let mut h = shown(false);
    assert!(h.query_by_label("Bob Example: Check the figures").is_some(), "the comment with its author");
    assert!(h.query_by_label("Ada: Done").is_some(), "the reply");
    h.get_by_label("Next slide").click();
    h.run_steps(2);
    assert!(h.query_by_label("Bob Example: Check the figures").is_none(), "comments follow their slide");
}

/// Card 578: a visitor can copy a comment; the buttons show the arrow.
#[test]
fn s578_public_comments_can_be_copied() {
    use crate::pointer_check::{over, pointer_check};
    let mut h = shown(false);
    let words = "Bob Example: Check the figures";
    assert_eq!(over(&mut h, words), egui::CursorIcon::Text);
    assert_eq!(over(&mut h, "Comments on this slide"), egui::CursorIcon::Default);
    assert!(pointer_check(&mut h, egui::Rect::EVERYTHING, &[words, "Ada: Done"]).iter().any(|s| s == "Full screen"));
}

#[test]
fn s518_a_busy_server_is_asked_again_until_the_slide_shows() {
    let mut h = start();
    let later = |h: &mut Harness<'static, Run>, now: f64| {
        h.state_mut().now = now;
        h.run_steps(2);
    };
    reply(&mut h, Route::Meta, 503, Vec::new());
    later(&mut h, 0.5);
    assert_eq!(asked(&h), [Route::Meta], "a short wait first");
    later(&mut h, 1.1);
    assert_eq!(asked(&h), [Route::Meta; 2]);
    reply(&mut h, Route::Meta, 200, meta(false));
    reply(&mut h, Route::Content, 0, Vec::new());
    assert!(h.query_by_label("This can't be shown right now. Trying again.").is_some());
    assert_eq!(asked(&h).len(), 3);
    later(&mut h, 3.2);
    reply(&mut h, Route::Meta, 200, meta(false));
    assert_eq!(asked(&h)[3..], [Route::Meta, Route::Content]);
    reply(&mut h, Route::Content, 200, deck_bytes(3));
    assert_eq!((h.state().page.state(), h.state().page.count()), (State::Shown, 3));
}
