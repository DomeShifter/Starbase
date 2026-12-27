//! Card 622: Word count shows the document's figures always, and the selected text's beside them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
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

// Card 645: the page number is a button that takes a page number.

const BOX: &str = "Page number";

/// Five pages, "page 1" to "page 5", with the caret at the very start.
fn five_pages() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    for n in 1..=5 {
        type_text(&mut h, &format!("page {n}"));
        if n < 5 {
            run(&mut h, "layout.break", json!({"kind": "page"}));
        }
    }
    run(&mut h, "caret.docStart", json!({}));
    steps(&mut h, 4);
    assert_eq!(h.state_mut().app.session.layout().pages.len(), 5);
    h
}

fn open_box(h: &mut Harness<'static, Win>, shown_page: usize) {
    click(h, &format!("Page {shown_page} of 5"));
    assert!(shown(h, BOX), "the click opens the box");
}

fn typed(h: &Harness<'static, Win>) -> String {
    h.get_by_label(BOX).value().unwrap_or_default()
}

fn caret_page(h: &mut Harness<'static, Win>) -> usize {
    let s = &mut h.state_mut().app.session;
    let layout = s.layout();
    layout.caret_on(&s.sel.focus, s.page_hint).unwrap().page + 1
}

/// How far the top of page `n` (from 1) stands below the top of the window.
fn page_top(h: &Harness<'static, Win>, n: usize) -> f32 {
    let c = &h.state().app.canvas;
    c.page_rects[n - 1].min.y - c.canvas_rect.unwrap().min.y
}

fn at_the_top(h: &Harness<'static, Win>, n: usize) {
    let top = page_top(h, n);
    assert!((0.0..=18.0).contains(&top), "page {n} stands {top} below the top of the window");
}

/// What must stay as it was: the text and its revision, the caret or selection, the place on screen.
fn all(h: &mut Harness<'static, Win>) -> (String, u64, Selection, egui::Vec2) {
    let text = body_text(h);
    let app = &h.state().app;
    (text, app.session.rev(), app.session.sel.clone(), app.canvas.scroll_offset)
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

fn together(h: &mut Harness<'static, Win>, events: Vec<Event>) {
    let keys: Vec<Key> = events.iter().filter_map(|e| if let Event::Key { key, .. } = e { Some(*key) } else { None }).collect();
    h.input_mut().events.extend(events);
    steps(h, 1);
    for key in keys {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    }
    steps(h, 3);
}

fn mouse(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

#[test]
fn page_box_goes_to_a_page() {
    let mut h = five_pages();
    open_box(&mut h, 1);
    assert_eq!(typed(&h), "1");
    type_text(&mut h, "4");
    assert_eq!(typed(&h), "4", "the number was selected");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(!shown(&h, BOX));
    h.get_by_label("Page 4 of 5");
    assert_eq!(caret_page(&mut h), 4);
    at_the_top(&h, 4);
    // Back up to page 1, and to a page that is partly in view already.
    open_box(&mut h, 4);
    type_text(&mut h, "1");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    h.get_by_label("Page 1 of 5");
    at_the_top(&h, 1);
    h.state_mut().app.session.view.zoom = 0.5;
    steps(&mut h, 4);
    assert!(page_top(&h, 2) < 700.0, "control: page 2 is partly in view: {}", page_top(&h, 2));
    open_box(&mut h, 1);
    type_text(&mut h, "2");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    at_the_top(&h, 2);
}

#[test]
fn page_box_enter_never_reaches_the_page() {
    let mut h = five_pages();
    let text = body_text(&mut h);
    open_box(&mut h, 1);
    type_text(&mut h, "4");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(body_text(&mut h), text, "Enter is not typed");
    type_text(&mut h, "X");
    assert_eq!(body_text(&mut h), text.replace("page 4", "Xpage 4"), "what is typed next is");

    // The number, Enter and a letter in one frame.
    let mut h = five_pages();
    open_box(&mut h, 1);
    together(
        &mut h,
        vec![
            Event::Text("4".into()),
            press(Key::Enter, Modifiers::NONE),
            press(Key::X, Modifiers::NONE),
            Event::Text("X".into()),
            Event::Text("5".into()),
        ],
    );
    assert!(!shown(&h, BOX));
    assert_eq!(caret_page(&mut h), 4, "the number typed before Enter counts");
    assert_eq!(body_text(&mut h), text, "no new paragraph, no X and no 5");

    // Held down, it repeats: not in the page either, until it is let go.
    for (key, page) in [(Key::Enter, 4), (Key::Tab, 1)] {
        let mut h = five_pages();
        let rev = h.state().app.session.rev();
        open_box(&mut h, 1);
        type_text(&mut h, "4");
        for _ in 0..4 {
            h.input_mut().events.push(press(key, Modifiers::NONE));
            // A key repeats after a while, never in the very next frame.
            steps(&mut h, 2);
        }
        assert_eq!((h.state().app.session.rev(), caret_page(&mut h)), (rev, page), "{key:?}");
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
        steps(&mut h, 2);
        keys(&mut h, Modifiers::NONE, key);
        // (Tab at the start of a paragraph indents it.)
        assert_ne!(h.state().app.session.rev(), rev, "control: pressed again, {key:?} is the page's");
    }
}

/// While the box is open, the document gets nothing.
#[test]
fn page_box_keeps_every_key() {
    let mut h = five_pages();
    select(&mut h, Pos::body(0, 0), Pos::body(0, 4));
    open_box(&mut h, 1);
    let before = all(&mut h);
    for (m, k) in [
        (Modifiers::NONE, Key::Backspace),
        (Modifiers::NONE, Key::Delete),
        (Modifiers::NONE, Key::ArrowLeft),
        (Modifiers::NONE, Key::ArrowDown),
        (Modifiers::NONE, Key::PageDown),
        (Modifiers::COMMAND, Key::Z),
        (Modifiers::COMMAND, Key::B),
        (Modifiers::COMMAND, Key::A),
        (Modifiers::COMMAND, Key::Enter),
    ] {
        type_text(&mut h, "3x");
        if k == Key::Enter {
            // Enter with nothing in the box: it stays.
            keys(&mut h, Modifiers::COMMAND, Key::A);
            keys(&mut h, Modifiers::NONE, Key::Delete);
        }
        keys(&mut h, m, k);
        assert_eq!(all(&mut h), before, "{m:?} {k:?}");
        assert!(shown(&h, BOX), "{m:?} {k:?}: it is still open");
    }
    h.input_mut().events.push(Event::Cut);
    steps(&mut h, 2);
    assert_eq!(all(&mut h), before);
}

#[test]
fn page_box_ends_with_nothing_changed() {
    let mut h = five_pages();
    select(&mut h, Pos::body(0, 0), Pos::body(0, 4));
    let before = all(&mut h);
    for key in [Key::Escape, Key::Tab] {
        open_box(&mut h, 1);
        type_text(&mut h, "4");
        // A shortcut in the same frame is not the page's either.
        together(&mut h, vec![press(key, Modifiers::NONE), press(Key::B, Modifiers::COMMAND), press(Key::Delete, Modifiers::NONE)]);
        assert!(!shown(&h, BOX), "{key:?} closes it");
        assert_eq!(all(&mut h), before, "{key:?}");
        assert!(h.state().app.canvas.focused, "{key:?}: the page has the keyboard");
    }
    // Find: the box goes, the search has the keyboard.
    open_box(&mut h, 1);
    together(&mut h, vec![Event::Text("4".into()), press(Key::Delete, Modifiers::NONE), press(Key::F, Modifiers::COMMAND)]);
    assert!(!shown(&h, BOX));
    assert_eq!(all(&mut h).0, before.0);
    assert_eq!(h.state_mut().view("navPane"), true, "Find is open");
    assert!(h.ctx.text_edit_focused(), "and has the keyboard");

    // A click where nothing takes the keyboard: the empty middle of the bar.
    let mut h = five_pages();
    let before = all(&mut h);
    open_box(&mut h, 1);
    let slot = h.get_by_label(BOX).rect().center();
    type_text(&mut h, "4");
    let at = pos2(700.0, slot.y);
    h.input_mut().events.extend([Event::PointerMoved(at), mouse(at, true)]);
    steps(&mut h, 1);
    together(&mut h, vec![mouse(at, false)]);
    assert!(!shown(&h, BOX), "a click on the empty bar closes it");
    assert_eq!(all(&mut h), before);

    // A click on the page: with a shortcut before it in the same frame, which was the box's.
    let mut h = five_pages();
    let before = all(&mut h);
    open_box(&mut h, 1);
    type_text(&mut h, "4");
    let page = h.state().app.canvas.page_rects[0];
    let at = page.min + vec2(page.width() / 2.0, 400.0);
    // Let go in the next frame: held for a second (four frames here) it would be no click.
    h.input_mut().events.extend([Event::PointerMoved(at), press(Key::Z, Modifiers::COMMAND), mouse(at, true)]);
    steps(&mut h, 1);
    together(&mut h, vec![mouse(at, false)]);
    assert!(!shown(&h, BOX), "a click elsewhere closes it");
    let after = all(&mut h);
    assert_eq!((&after.0, after.1, after.3), (&before.0, before.1, before.3), "the text and the place on screen");
    type_text(&mut h, "X");
    assert_ne!(body_text(&mut h), before.0, "the page has the keyboard");
}

#[test]
fn page_box_odd_numbers() {
    let mut h = five_pages();
    open_box(&mut h, 1);
    let before = all(&mut h);
    for typing in ["0", "000", "", "abc", "-", " "] {
        keys(&mut h, Modifiers::COMMAND, Key::A);
        keys(&mut h, Modifiers::NONE, Key::Delete);
        type_text(&mut h, typing);
        keys(&mut h, Modifiers::NONE, Key::Enter);
        assert!(shown(&h, BOX), "{typing:?}: it stays");
        assert_eq!(all(&mut h), before, "{typing:?}: nothing moves");
        type_text(&mut h, "7");
        assert!(typed(&h).ends_with('7'), "{typing:?}: and it has the keyboard: {:?}", typed(&h));
    }
    for (typing, box_says, page) in [("99", "99", 5), ("123456789012345678901234567890", "123456", 5), ("p. 4", "4", 4), ("-2", "2", 2)] {
        let mut h = five_pages();
        open_box(&mut h, 1);
        h.input_mut().events.push(Event::Paste(typing.into()));
        steps(&mut h, 2);
        assert_eq!(typed(&h), box_says);
        keys(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!(caret_page(&mut h), page, "{typing}");
        h.get_by_label(&format!("Page {page} of 5"));
    }
    // A letter in the middle doesn't move the caret in the box.
    let mut h = five_pages();
    open_box(&mut h, 1);
    type_text(&mut h, "12");
    keys(&mut h, Modifiers::NONE, Key::ArrowLeft);
    type_text(&mut h, "a");
    type_text(&mut h, "3");
    assert_eq!(typed(&h), "132");
}

/// A page on which no text of the document starts is shown, and the caret stays where it was.
#[test]
fn page_box_shows_a_page_without_text() {
    let mut h = window(1400.0);
    type_text(&mut h, "one");
    run(&mut h, "layout.break", json!({"kind": "oddPage"}));
    type_text(&mut h, "three");
    run(&mut h, "caret.docStart", json!({}));
    steps(&mut h, 3);
    let layout = h.state_mut().app.session.layout();
    assert_eq!(layout.pages.len(), 3, "control: page 2 is left empty");
    let sel = h.state().app.session.sel.clone();
    click(&mut h, "Page 1 of 3");
    type_text(&mut h, "2");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    at_the_top(&h, 2);
    h.get_by_label("Page 2 of 3");
    assert_eq!(h.state().app.session.sel, sel);
    type_text(&mut h, "X");
    assert!(body_text(&mut h).contains("Xone"), "typing goes on where the caret is");
}

#[test]
fn page_box_for_everybody_and_every_view() {
    for (who, set) in [
        ("a viewer", (|s| s.view.viewing = true) as fn(&mut wordcraft_engine::Session)),
        ("a commenter", |s| s.view.commenting = true),
        ("suggesting", |s| s.doc.settings.track_changes = true),
        ("in a header", |_| ()),
        ("two pages side by side", |s| s.view.zoom = 0.4),
    ] {
        let mut h = five_pages();
        if who == "in a header" {
            run(&mut h, "insert.header", json!({"text": "Top"}));
            assert_ne!(h.state().app.session.sel.focus.story, StoryRef::Body, "control");
            steps(&mut h, 3);
        }
        set(&mut h.state_mut().app.session);
        steps(&mut h, 4);
        let (text, rev) = (body_text(&mut h), h.state().app.session.rev());
        open_box(&mut h, 1);
        type_text(&mut h, "4");
        keys(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!((body_text(&mut h), h.state().app.session.rev()), (text, rev), "{who}: nothing changed");
        assert_eq!(h.state().app.session.sel.focus.story, StoryRef::Body, "{who}");
        assert_eq!(caret_page(&mut h), 4, "{who}");
        if who == "two pages side by side" {
            let r = &h.state().app.canvas.page_rects;
            assert!((r[0].min.y - r[1].min.y).abs() < 1.0, "control: side by side");
        } else {
            at_the_top(&h, 4);
        }
    }
    // The web view has no pages.
    let mut h = five_pages();
    open_box(&mut h, 1);
    run(&mut h, "view.webLayout", json!({}));
    assert!(!shown(&h, BOX) && h.query_by_label_contains(" of 5").is_none());
    run(&mut h, "view.printLayout", json!({}));
    assert!(!shown(&h, BOX), "and it isn't open again afterwards");
}

/// What happens under the open box: pages come and go, or another document opens.
#[test]
fn page_box_while_the_document_changes() {
    let mut h = five_pages();
    open_box(&mut h, 1);
    type_text(&mut h, "9");
    let end = h.state().app.session.doc.end_of(StoryRef::Body);
    h.state_mut().app.session.doc.insert_text(&end, " and more", &Default::default()).unwrap();
    h.state_mut().app.session.sel = Selection::caret(end);
    h.state_mut().app.session.run("layout.break", &json!({"kind": "page"})).unwrap();
    steps(&mut h, 3);
    assert_eq!(typed(&h), "9", "what is typed stays");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(caret_page(&mut h), 6, "the newest number of pages counts");

    let mut h = five_pages();
    open_box(&mut h, 1);
    type_text(&mut h, "4");
    let id = h.state().app.session.document_id();
    h.state_mut().app.session.set_document(wordcraft_engine::blank_document(&Default::default()));
    steps(&mut h, 1);
    assert_ne!(h.state().app.session.document_id(), id, "control: another document");
    assert!(!shown(&h, BOX));
}

/// The bar's other items stand still, and a click beside the box but in the same item keeps it.
#[test]
fn page_box_moves_nothing() {
    let mut h = five_pages();
    steps(&mut h, 60);
    let left = |h: &Harness<'static, Win>| h.get_by_label("10 words").rect().min.x;
    let before = left(&h);
    let item = h.get_by_label("Page 1 of 5").rect();
    open_box(&mut h, 1);
    assert_eq!(left(&h), before);
    let boxed = h.get_by_label(BOX).rect();
    assert!(item.contains_rect(boxed.shrink2(vec2(0.0, 4.0))), "{item:?} {boxed:?}");
    assert!(item.right() - boxed.right() > 32.0, "there is room for \"of 5\": {item:?} {boxed:?}");
    type_text(&mut h, "123456");
    assert_eq!(left(&h), before);
    let at = item.left_center() + vec2(12.0, 0.0);
    together(&mut h, vec![Event::PointerMoved(at), mouse(at, true)]);
    together(&mut h, vec![mouse(at, false)]);
    assert!(shown(&h, BOX), "a double click on the page number is no click elsewhere");
    type_text(&mut h, "7");
    assert!(h.ctx.text_edit_focused());
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(left(&h), before);
}

/// The click and what is typed right after it, in one frame: not in the page.
#[test]
fn page_box_click_and_a_key_in_one_frame() {
    let mut h = five_pages();
    let text = body_text(&mut h);
    let at = h.get_by_label("Page 1 of 5").rect().center();
    together(&mut h, vec![Event::PointerMoved(at)]);
    together(&mut h, vec![mouse(at, true), mouse(at, false), press(Key::Num4, Modifiers::NONE), Event::Text("4".into())]);
    assert!(shown(&h, BOX));
    assert_eq!(body_text(&mut h), text);
}
