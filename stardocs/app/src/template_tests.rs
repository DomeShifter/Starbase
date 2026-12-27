//! Card 629: templates in Docs, the rules without the browser. The whole way is in
//! testing/save-as-template-docs-input.py.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;
use crate::shell_tests::{menu, steps, window};
use egui_kittest::kittest::Queryable;
use starbase_design::ui::new_dialog::NewKind;

fn ask(as_template: bool) -> NewAsk {
    NewAsk {
        kind: NewKind::Document,
        name: "Club".into(),
        place: String::new(),
        folder: "ann".into(),
        template: "file:f1".into(),
        as_template,
        token: "tok".into(),
    }
}

const SAVED: Now = Now { busy: false, failing: false, on_server: true, clean: true };

/// Typed, then File > Save as template: nothing is sent before the save is there.
#[test]
fn a_template_waits_for_the_save_and_is_sent_once() {
    let mut a = AfterSave::<u8>::default();
    assert_eq!(a.next(SAVED), None, "nothing asked");
    a.make(ask(true), None);
    for (what, now) in [("typed, not sent yet", Now { clean: false, ..SAVED }), ("on its way", Now { busy: true, ..SAVED })] {
        assert_eq!(a.next(now), None, "{what}");
        assert!(a.waits());
    }
    assert_eq!(a.next(SAVED), Some((Want::Make(ask(true), None), true)));
    assert_eq!(a.next(SAVED), None, "once");
}

/// Typed while a save is on its way, then Create: the newer words are handed over at the click too (they wait for
/// the save before them), for a page behind the new tab gets no frame to do it in.
#[test]
fn what_was_typed_during_a_save_is_handed_over_at_the_click() {
    for (typed, on_server, busy, want) in [
        (true, true, false, true),
        (true, true, true, true),
        (true, false, true, true),
        (false, false, false, true),
        (false, false, true, false),
        (false, true, true, false),
        (false, true, false, false),
    ] {
        assert_eq!(save_at_click(typed, on_server, busy), want, "typed {typed}, on the server {on_server}, a save on its way {busy}");
    }
}

/// The save before it became a "(conflicted copy)", which is the open file now: both are made of that one.
#[test]
fn after_a_conflicted_copy_both_are_made_of_the_pages_own_file() {
    for as_template in [true, false] {
        let sent = of_open_file(ask(as_template), "copy");
        assert_eq!(sent.template, "file:copy", "Save as template: {as_template}");
        assert_eq!((sent.name.as_str(), sent.token.as_str(), sent.as_template), ("Club", "tok", as_template));
    }
}

/// The save becomes a "(conflicted copy)" while the window is open: Create still means the document on the page. A
/// template picked from the list of New document is that template.
#[test]
fn the_strips_button_means_the_document_on_the_page() {
    for (from_page, open, want) in [
        (true, Some("f1"), true),
        (true, Some("copy"), true),
        (true, None, true),
        (false, Some("f1"), true),
        (false, Some("other"), false),
        (false, None, false),
    ] {
        assert_eq!(is_of_open_file(&ask(false), from_page, open), want, "opened for the page: {from_page}, open: {open:?}");
        assert!(is_of_open_file(&ask(true), from_page, open), "a template is always of the page");
    }
}

/// The save fails, or the document can't get on the server: made of nothing, and its tab is given back.
#[test]
fn a_failed_save_makes_nothing() {
    for (what, now) in [
        ("failed", Now { failing: true, clean: false, ..SAVED }),
        ("failed, nothing new typed", Now { failing: true, ..SAVED }),
        ("never on the server", Now { on_server: false, ..SAVED }),
    ] {
        let mut a = AfterSave::default();
        a.make(ask(false), Some(7u8));
        assert_eq!(a.next(now), Some((Want::Make(ask(false), Some(7)), false)), "{what}");
        assert!(!a.waits(), "{what}: not tried again by itself");
    }
    assert!(not_saved(true).contains("no template") && not_saved(false).contains("no document"));
}

/// A slow save, Cancel (or the popup gives up), the save lands: nothing is made.
#[test]
fn cancel_during_a_slow_save_makes_nothing() {
    let mut a = AfterSave::default();
    a.make(ask(false), Some(7u8));
    a.copy();
    assert_eq!(a.next(Now { busy: true, ..SAVED }), None);
    assert_eq!(a.forget_make(), Some((ask(false), Some(7))), "its tab, to close");
    assert_eq!(a.next(SAVED), Some((Want::Copy, true)), "Make a copy still waits for itself");
    assert_eq!(a.next(SAVED), None);
    assert_eq!(a.forget_make(), None);
}

#[test]
fn only_a_template_has_the_strip_and_it_says_what_one_may_do() {
    assert_eq!(strip_words("Club.dotx", false, false), Some("This is a template."));
    assert_eq!(strip_words("Club.DOTX", true, false), Some("This is a template. You can only view it."));
    assert_eq!(strip_words("Club.dotx", false, true), Some("This is a template. You can comment on it, not change it."));
    for name in ["Club.docx", "Club", "dotx", ""] {
        assert_eq!(strip_words(name, false, false), None, "{name}");
    }
}

/// The row stands under Make a copy, and says why it does nothing where there is no server.
#[test]
fn the_file_menu_has_save_as_template() {
    let mut h = window(1400.0);
    menu(&mut h, &["File"]);
    let y = |name: &str| h.get_by_label(name).rect().top();
    assert!(y("Make a copy") < y("Save as template") && y("Save as template") < y("Download"));
    crate::shell_tests::close_menus(&mut h);
    menu(&mut h, &["File", "Save as template"]);
    assert!(!h.state().shell.over(), "no window that can't work");
    assert_eq!(h.state().app.status_msg.as_ref().map(|m| m.0.as_str()), Some(NO_SERVER));
}

/// While the window is open it has the keys: a letter goes in the name, not in the document behind it.
#[test]
fn the_window_keeps_the_keys_from_the_document() {
    for from_it in [false, true] {
        let mut h = window(1400.0);
        h.state_mut().shell.open_template("ann", "ann", ("f1", "Club.dotx"), from_it);
        steps(&mut h, 4);
        let before = h.state().app.session.doc.plain_text(wordcraft_doc::StoryRef::Body);
        h.event(egui::Event::Text("Z".into()));
        steps(&mut h, 3);
        assert_eq!(h.state().app.session.doc.plain_text(wordcraft_doc::StoryRef::Body), before);
        assert!(h.state().shell.over());
        h.key_press(egui::Key::Escape);
        steps(&mut h, 3);
        assert!(!h.state().shell.over(), "Escape closes it");
    }
}

#[test]
fn a_made_template_is_said_with_how_to_use_it() {
    let ctx = egui::Context::default();
    made(&ctx, "Club letter (2).dotx");
    let m = starbase_design::ui::message_bar::current(&ctx).expect("a message");
    assert!(m.text.contains("“Club letter (2)”") && m.text.contains("New document from it"), "{}", m.text);
}

/// Opened by the strip's button: the page takes the keyboard back after a click on the bars, but not from the name.
#[test]
fn the_name_has_the_keyboard_after_the_strip_button() {
    let mut h = window(1400.0);
    let w = h.state_mut();
    w.shell.open_template("ann", "ann", ("f1", "Club.dotx"), true);
    w.app.canvas.want_focus = true;
    w.app.canvas.focused = true;
    steps(&mut h, 4);
    assert!(!h.state().app.canvas.focused, "the page has it");
    h.event(egui::Event::Text("Z".into()));
    steps(&mut h, 3);
    assert!(h.query_all_by_value("Z").next().is_some(), "the letter replaces the name");
}
