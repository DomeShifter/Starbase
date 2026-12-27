//! Card 634: the person's dictionary from the right-click menu on the page and from the message after it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Key, Modifiers, PointerButton, accesskit::Role, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::json;
use starbase_spell::own_words::{Entry, Words, key};

use crate::shell_tests::{Win, body_text, keys, serve_with, steps, type_text, window};

type H = Harness<'static, Win>;

const REMOVE: &str = "Remove \u{201c}Qzmenu\u{201d} from dictionary";
const OPEN: &str = "My dictionary\u{2026}";
const TEXT: &str = "House Qzmenus Qzadd two";

fn serve(server: &mut Words) {
    serve_with(server, TEXT);
}

/// Right-click in the middle of the letters `a..b` of the only line, with the mouse.
fn right_click(h: &mut H, a: usize, b: usize) {
    let mut caret = |at: usize| {
        keys(h, Modifiers::NONE, Key::Home);
        for _ in 0..at {
            keys(h, Modifiers::NONE, Key::ArrowRight);
        }
        wordcraft_ui_egui::canvas::caret_screen(&mut h.state_mut().app).expect("a caret on the screen")
    };
    let ((from, height), (to, _)) = (caret(a), caret(b));
    keys(h, Modifiers::NONE, Key::End);
    let pos = pos2((from.x + to.x) / 2.0, from.y + height / 2.0);
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        steps(h, 1);
    }
    steps(h, 3);
}

/// The rows of the open menu from the top, without the toolbar's buttons.
fn rows(h: &H) -> Vec<String> {
    let all = h.query_all(By::new().role(Role::Button)).map(|n| n.accesskit_node().label().unwrap_or_default().trim().to_string());
    let all: Vec<String> = all.collect();
    let known = ["Ignore", "Ignore all", "Add to dictionary", "Paste special", REMOVE, OPEN];
    all.into_iter().filter(|l| known.contains(&l.as_str())).collect()
}

fn has(h: &H, label: &str) -> bool {
    h.query_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).is_some()
}

fn click(h: &mut H, label: &str) {
    // A row is named by its words and its (empty) shortcut, hence the space at the end.
    h.get_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).click();
    steps(h, 3);
}

/// The message on the screen.
fn says(h: &H, text: &str) -> bool {
    starbase_design::ui::message_bar::current(&h.ctx).is_some_and(|m| m.text == text)
}

/// What is typed after a click on a row or a message is in the text, which was `before`.
fn goes_on(h: &mut H, before: &str) {
    type_text(h, "!");
    let text = body_text(h);
    assert!(text != before && text.replace('!', "") == before, "typing goes on in the document: {text:?}");
    keys(h, Modifiers::NONE, Key::Backspace);
    assert_eq!(body_text(h), before);
}

/// One test: WordCraft's word list is one per process.
#[test]
fn s634_the_dictionary_from_the_page() {
    let _alone = crate::words::alone_with_the_list();
    crate::dict::install_embedded();
    crate::words::start_again();
    let mut server: Words = [(key("Qzmenu"), Entry::new("Qzmenu"))].into();
    let mut h = window(1400.0);
    crate::words::ask_read();
    serve(&mut server);
    type_text(&mut h, TEXT);
    let before = body_text(&mut h);

    // A word of the language: only the window.
    right_click(&mut h, 0, 5);
    assert_eq!(rows(&h), ["Paste special", OPEN]);
    keys(&mut h, Modifiers::NONE, Key::Escape);

    // One of the person's own, named as it is kept, though the caret was at the end of the line.
    right_click(&mut h, 6, 13);
    assert_eq!(rows(&h), ["Paste special", REMOVE, OPEN]);
    click(&mut h, REMOVE);
    assert!(rows(&h).is_empty(), "the menu closes");
    assert!(says(&h, "Removed \u{201c}Qzmenu\u{201d}"));
    goes_on(&mut h, &before);
    serve(&mut server);
    assert!(server.is_empty() && !crate::dict::is_correct("qzmenus", Some("en-GB")), "gone, and marked again");
    // Ctrl+Z is the document's: it takes the typing back, never the dictionary.
    keys(&mut h, Modifiers::COMMAND, Key::Z);
    serve(&mut server);
    assert!(body_text(&mut h) != before && server.is_empty(), "{:?}", body_text(&mut h));
    keys(&mut h, Modifiers::COMMAND, Key::Y);
    assert_eq!(body_text(&mut h), before);
    // The message's Undo is the dictionary's: it leaves the document alone.
    click(&mut h, "Undo");
    serve(&mut server);
    assert_eq!((body_text(&mut h), server["qzmenu"].text.as_str()), (before.clone(), "Qzmenu"));
    goes_on(&mut h, &before);

    // Add to dictionary on a marked word, then the window from its message.
    right_click(&mut h, 14, 19);
    assert_eq!(rows(&h), ["Ignore", "Ignore all", "Add to dictionary", OPEN, "Paste special"]);
    click(&mut h, "Add to dictionary");
    serve(&mut server);
    steps(&mut h, 2);
    assert!(says(&h, "\u{201c}Qzadd\u{201d} added") && server["qzadd"].text == "Qzadd");
    click(&mut h, "My dictionary");
    steps(&mut h, 2);
    assert!(crate::words::dictionary_open() && h.state().shell.over());
    type_text(&mut h, "qzm");
    assert_eq!(crate::words::dictionary_state()["find"], "qzm", "the window has the keyboard");
    for _ in 0..2 {
        keys(&mut h, Modifiers::NONE, Key::Escape);
    }
    assert!(!crate::words::dictionary_open());
    steps(&mut h, 6);
    type_text(&mut h, "!");
    assert_eq!(body_text(&mut h).len(), before.len() + 1, "typing goes on in the document");
    keys(&mut h, Modifiers::COMMAND, Key::Z);

    // The window from the menu.
    right_click(&mut h, 0, 5);
    click(&mut h, OPEN);
    steps(&mut h, 2);
    assert!(crate::words::dictionary_open());
    for _ in 0..2 {
        keys(&mut h, Modifiers::NONE, Key::Escape);
    }
    assert!(!crate::words::dictionary_open());
    steps(&mut h, 6);

    // The Spelling panel's Add says the same, with an Undo that is the dictionary's.
    crate::words::change(|b| drop(b.remove("Qzadd", &crate::words::Browser)));
    serve(&mut server);
    keys(&mut h, Modifiers::NONE, Key::F7);
    steps(&mut h, 4);
    click(&mut h, "Add to dictionary");
    serve(&mut server);
    steps(&mut h, 2);
    assert!(server.contains_key("qzadd") && says(&h, "\u{201c}Qzadd\u{201d} added"));
    click(&mut h, "Undo");
    serve(&mut server);
    assert!(!server.contains_key("qzadd") && body_text(&mut h) == before);
    keys(&mut h, Modifiers::NONE, Key::Escape);

    // Several words selected are no word; one word selected is.
    for (id, there) in [("select.all", false), ("select.word", true)] {
        click_page(&mut h);
        h.state_mut().app.run(id, json!({})).unwrap();
        h.state_mut().app.canvas.context_menu_from_keys = true;
        steps(&mut h, 4);
        assert!(has(&h, "Paste special"), "{id}: the menu is open");
        assert_eq!(has(&h, OPEN), there, "{id}");
        keys(&mut h, Modifiers::NONE, Key::Escape);
    }

    // A selection over more than one paragraph is no word, whatever is in it: its text isn't even looked at.
    click_page(&mut h);
    h.state_mut().app.run("select.all", json!({})).unwrap();
    type_text(&mut h, "Qzmenu");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    for (id, there) in [("select.all", false), ("select.word", true)] {
        click_page(&mut h);
        keys(&mut h, Modifiers::COMMAND, Key::Home);
        h.state_mut().app.run(id, json!({})).unwrap();
        h.state_mut().app.canvas.context_menu_from_keys = true;
        steps(&mut h, 4);
        assert!(has(&h, "Paste special"), "{id}: the menu is open");
        assert_eq!(has(&h, OPEN), there, "{id}, two paragraphs");
        keys(&mut h, Modifiers::NONE, Key::Escape);
    }

    // Text in a language without a dictionary: only the word itself is known.
    for (word, there) in [("Qzmenu", true), ("Qzmenus", false)] {
        click_page(&mut h);
        h.state_mut().app.run("select.all", json!({})).unwrap();
        type_text(&mut h, word);
        h.state_mut().app.run("select.all", json!({})).unwrap();
        h.state_mut().app.run("review.language", json!({"lang": "fr-FR"})).unwrap();
        right_click(&mut h, 0, word.len());
        assert_eq!((has(&h, REMOVE), has(&h, OPEN)), (there, true), "{word}");
        keys(&mut h, Modifiers::NONE, Key::Escape);
    }
}

fn click_page(h: &mut H) {
    h.state_mut().app.canvas.want_focus = true;
    steps(h, 3);
    keys(h, Modifiers::NONE, Key::Home);
}
