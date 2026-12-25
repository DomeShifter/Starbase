//! Card 622: Word count shows the document's figures always, and the selected text's beside them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_engine::Selection;

use crate::shell_tests::{Win, body_text, click, keys, menu, run, steps, type_text, window};
use crate::wordcount::{Counts, Selected, figures, rows};

const NAMES: [&str; 3] = ["Selected words", "Selected characters (no spaces)", "Selected characters (with spaces)"];

fn select(h: &mut Harness<'static, Win>, a: Pos, b: Pos) {
    h.state_mut().app.session.sel = Selection { anchor: a, focus: b };
    steps(h, 2);
}

fn two_paragraphs() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    type_text(&mut h, "one two three");
    run(&mut h, "text.newParagraph", json!({}));
    type_text(&mut h, "four five");
    h
}

fn shown(h: &Harness<'static, Win>, name: &str) -> bool {
    h.query_by_label(name).is_some()
}

#[test]
fn the_window_shows_the_document_and_the_selection() {
    let mut h = two_paragraphs();
    menu(&mut h, &["Tools", "Word count"]);
    assert!(shown(&h, "Lines") && shown(&h, "Pages") && h.state().app.dialog.is_none(), "our own window");
    for n in NAMES {
        assert!(!shown(&h, n), "{n} without a selection");
    }
    click(&mut h, "Close");
    assert!(!shown(&h, "Pages"));

    select(&mut h, Pos::body(0, 4), Pos::body(1, 4));
    let sel = h.state().app.session.sel.clone();
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::C);
    for n in NAMES {
        assert!(shown(&h, n), "{n}");
    }
    let f = figures(&mut h.state_mut().app);
    assert_eq!(h.state().app.session.sel, sel, "counting leaves the selection");
    assert_eq!(f.all, Counts { words: 5, no_spaces: 19, chars: 22 });
    assert_eq!(f.selected, Selected::Text(Counts { words: 3, no_spaces: 12, chars: 13 }), "two three / four");
    assert_eq!(f.paragraphs, 2, "the document's, not the selection's");
    let names: Vec<&str> = rows(&f).iter().map(|r| r.0).collect();
    let at = |n: &str| names.iter().position(|x| *x == n).unwrap();
    assert_eq!(at("Selected words"), at("Words") + 1);
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!shown(&h, "Pages"), "Escape closes it");
    type_text(&mut h, "X");
    assert!(body_text(&mut h).contains("one X five"), "and the page has the keyboard: {}", body_text(&mut h));
}

/// The bar and the window never say different numbers.
#[test]
fn the_bar_says_the_same() {
    let mut h = two_paragraphs();
    select(&mut h, Pos::body(0, 4), Pos::body(1, 4));
    h.state_mut().shell.reset_word_count();
    steps(&mut h, 3);
    h.get_by_label_contains("3 of 5 words");
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::C);
    click(&mut h, "Characters");
    h.get_by_label_contains("13 of 22 characters");
}

#[test]
fn cells_a_picture_and_everything_selected() {
    let mut h = window(1400.0);
    type_text(&mut h, "before it");
    run(&mut h, "text.newParagraph", json!({}));
    run(&mut h, "insert.table", json!({"rows": 2, "cols": 2}));
    for (i, text) in ["a b", "c", "d", "e f g"].iter().enumerate() {
        if i > 0 {
            run(&mut h, "text.tab", json!({}));
        }
        type_text(&mut h, text);
    }
    let doc = &h.state().app.session.doc;
    let (a, b) = (doc.start_of(StoryRef::Body), doc.end_of(StoryRef::Body));
    select(&mut h, a, b);
    let f = figures(&mut h.state_mut().app);
    let Selected::Text(c) = f.selected else { panic!("{f:?}") };
    assert_eq!(c.words, f.all.words, "everything is selected: {f:?}");
    assert!(c.chars <= f.all.chars && c.no_spaces <= f.all.no_spaces, "{f:?}");
    let cell = |r: u32, c: u32, off: usize| Pos { story: StoryRef::Body, path: wordcraft_doc::Path(vec![1, r, c, 0]), off };
    select(&mut h, cell(0, 0, 0), cell(0, 1, 1));
    let f = figures(&mut h.state_mut().app);
    let Selected::Text(c) = f.selected else { panic!("{f:?}") };
    assert_eq!(c.words, 3, "a b and c: {f:?}");
}

#[test]
fn a_footnote_counts_with_the_tick_box_only() {
    let mut h = two_paragraphs();
    run(&mut h, "references.footnote", json!({}));
    type_text(&mut h, "a note of its own with more words");
    let story = h.state().app.session.sel.focus.story;
    assert_ne!(story, StoryRef::Body, "control: the caret is in the note");
    let (a, b) = (h.state().app.session.doc.start_of(story), h.state().app.session.doc.end_of(story));
    select(&mut h, a, b);
    let f = figures(&mut h.state_mut().app);
    assert_eq!((f.all.words, f.selected), (5, Selected::NotCounted));
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::C);
    assert!(shown(&h, "The selected text is in a place that is not counted.") && !shown(&h, NAMES[0]));
    click(&mut h, "Count footnotes and text boxes");
    assert!(shown(&h, NAMES[0]));
    let f = figures(&mut h.state_mut().app);
    assert_eq!(f.all.words, 13);
    assert!(matches!(f.selected, Selected::Text(c) if c.words == 8), "{f:?}");
    click(&mut h, "Close");
    steps(&mut h, 3);
    h.get_by_label_contains("8 of 13 words");
}

/// A shortcut must not reach the document behind the window.
#[test]
fn no_shortcut_reaches_the_page_behind() {
    let mut h = two_paragraphs();
    select(&mut h, Pos::body(0, 4), Pos::body(1, 4));
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::C);
    let (rev, text) = (h.state().app.session.rev(), body_text(&mut h));
    for (m, k) in [(Modifiers::COMMAND, Key::B), (Modifiers::COMMAND, Key::Z), (Modifiers::NONE, Key::Delete), (Modifiers::SHIFT, Key::F3)] {
        keys(&mut h, m, k);
    }
    h.input_mut().events.push(egui::Event::Cut);
    type_text(&mut h, "x");
    assert_eq!((h.state().app.session.rev(), body_text(&mut h)), (rev, text));
    assert!(shown(&h, "Pages"), "it is still open");
}
