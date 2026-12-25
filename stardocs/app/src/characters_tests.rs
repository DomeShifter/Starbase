//! Card 626: Insert › Special characters in Docs itself: the panel beside the text, whose the
//! keyboard is, and that a character goes in where one types, as plain text and as one Undo step.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use serde_json::json;
use starbase_design::ui::character_picker::{covers, special_characters};
use wordcraft_doc::StoryRef;
use wordcraft_engine::io::save_bytes;

use crate::shell_tests::{Win, body_text, keys, menu, run, steps, type_text, window};

type H = egui_kittest::Harness<'static, Win>;

fn open(h: &mut H) {
    menu(h, &["Insert", "Special characters"]);
    assert!(h.state().shell.characters.picker.is_open(), "the menu opens it");
}

fn frame(h: &mut H, events: Vec<Event>) {
    h.input_mut().events.extend(events);
    steps(h, 1);
}

fn text(t: &str) -> Event {
    Event::Text(t.into())
}

fn key(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
}

/// Presses on the tile showing `t` and gives back the release.
fn press_on(h: &mut H, t: &str) -> Event {
    let at = h.state().shell.characters.picker.tiles(special_characters()).into_iter().find(|(s, _)| *s == t).expect("on the screen").1.center();
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    frame(h, vec![Event::PointerMoved(at)]);
    frame(h, vec![button(true)]);
    button(false)
}

fn pick(h: &mut H, t: &str) {
    let release = press_on(h, t);
    frame(h, vec![release]);
    steps(h, 2);
}

fn query(h: &H) -> String {
    h.state().shell.characters.picker.query().to_string()
}

/// The text of the story the caret is in.
fn story_text(h: &H) -> String {
    let s = &h.state().app.session;
    s.doc.plain_text(s.sel.focus.story)
}

#[test]
fn letters_typed_right_after_opening_are_the_search() {
    let mut h = window(1400.0);
    type_text(&mut h, "one ");
    h.state_mut().shell.characters = Default::default();
    // The panel opens and letters arrive in the same frame.
    let Win { app, shell, .. } = h.state_mut();
    shell.characters.open(app);
    frame(&mut h, vec![text("tick")]);
    steps(&mut h, 1);
    assert_eq!((query(&h).as_str(), body_text(&mut h).trim_end()), ("tick", "one"));
    // Through the menu too.
    let mut h = window(1400.0);
    open(&mut h);
    type_text(&mut h, "tick");
    assert_eq!((query(&h).as_str(), body_text(&mut h).trim_end()), ("tick", ""));
}

#[test]
fn opened_from_the_search_of_the_menus_the_box_has_the_keyboard() {
    let mut h = window(1400.0);
    type_text(&mut h, "one");
    keys(&mut h, Modifiers::ALT, Key::Slash);
    steps(&mut h, 2);
    type_text(&mut h, "special char");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 3);
    assert!(h.state().shell.characters.picker.is_open());
    type_text(&mut h, "tick");
    assert_eq!((query(&h).as_str(), body_text(&mut h).trim_end()), ("tick", "one"));
}

#[test]
fn click_a_character_and_type_on_in_the_document() {
    let mut h = window(1400.0);
    type_text(&mut h, "5 ");
    open(&mut h);
    let release = press_on(&mut h, "±");
    frame(&mut h, vec![release, text(" ")]);
    type_text(&mut h, "2");
    assert_eq!(body_text(&mut h).trim_end(), "5 ± 2");
    assert_eq!(query(&h), "");
    assert!(h.state().shell.characters.picker.is_open(), "it stays for the next one");
    pick(&mut h, "°");
    type_text(&mut h, "C");
    assert_eq!(body_text(&mut h).trim_end(), "5 ± 2°C");
}

#[test]
fn a_held_enter_inserts_once_and_adds_no_paragraph() {
    let mut h = window(1400.0);
    open(&mut h);
    type_text(&mut h, "tick");
    for _ in 0..5 {
        frame(&mut h, vec![key(Key::Enter, Modifiers::NONE, true)]);
    }
    frame(&mut h, vec![key(Key::Enter, Modifiers::NONE, false)]);
    assert_eq!(body_text(&mut h).trim_end_matches('\n'), "✓");
    assert_eq!(body_text(&mut h).matches('\n').count(), body_text(&mut window(1400.0)).matches('\n').count(), "no paragraph added");
    assert!(!h.state().shell.characters.picker.is_open());
    type_text(&mut h, "a");
    assert_eq!(body_text(&mut h).trim_end(), "✓a", "the page has the keyboard");
}

#[test]
fn one_undo_takes_back_one_pick_and_no_typing() {
    let mut h = window(1400.0);
    type_text(&mut h, "abc");
    open(&mut h);
    pick(&mut h, "±");
    pick(&mut h, "×");
    type_text(&mut h, "def");
    let mut seen = vec![body_text(&mut h).trim_end().to_string()];
    for _ in 0..4 {
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        seen.push(body_text(&mut h).trim_end().to_string());
    }
    assert_eq!(seen, ["abc±×def", "abc±×", "abc±", "abc", ""]);
}

#[test]
fn undo_step_by_step_through_letters_quick_picks_and_a_replaced_selection() {
    let mut h = window(1400.0);
    type_text(&mut h, "ab");
    open(&mut h);
    // Letters in the very frames of the clicks, on both sides, and two picks with nothing between.
    let release = press_on(&mut h, "±");
    frame(&mut h, vec![release, text("c")]);
    let release = press_on(&mut h, "×");
    frame(&mut h, vec![text("d"), release, text("e")]);
    let release = press_on(&mut h, "°");
    frame(&mut h, vec![release]);
    let release = press_on(&mut h, "°");
    frame(&mut h, vec![release]);
    steps(&mut h, 2);
    keys(&mut h, Modifiers::COMMAND, Key::A);
    pick(&mut h, "±");
    type_text(&mut h, "f");
    let mut seen = vec![body_text(&mut h).trim_end().to_string()];
    for _ in 0..8 {
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        seen.push(body_text(&mut h).trim_end().to_string());
    }
    assert_eq!(seen, ["±f", "±", "ab±cd×e°°", "ab±cd×e°", "ab±cd×e", "ab±cd×", "ab±cd", "ab±", "ab"]);
}

#[test]
fn undo_from_the_box_takes_the_pick_back() {
    let mut h = window(1400.0);
    type_text(&mut h, "abc");
    open(&mut h);
    type_text(&mut h, "tick");
    keys(&mut h, Modifiers::SHIFT, Key::Enter);
    assert_eq!(body_text(&mut h).trim_end(), "abc✓");
    keys(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!((body_text(&mut h).trim_end(), query(&h).as_str()), ("abc", "tick"));
    type_text(&mut h, "degree");
    assert_eq!((body_text(&mut h).trim_end(), query(&h).as_str()), ("abc", "degree"), "the next word replaces the search");
}

#[test]
fn a_character_replaces_the_selection_and_is_plain_text_in_its_format() {
    let mut h = window(1400.0);
    type_text(&mut h, "one two");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    run(&mut h, "format.bold", json!({}));
    open(&mut h);
    pick(&mut h, "≠");
    assert_eq!(body_text(&mut h).trim_end(), "≠");
    let session = &h.state().app.session;
    let p = session.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap();
    assert_eq!(p.props_of_char(0).sym_font, None);
    // The saved file has the character, and no font that wasn't there before.
    let mut typed = window(1400.0);
    type_text(&mut typed, "one two");
    keys(&mut typed, Modifiers::COMMAND, Key::A);
    run(&mut typed, "format.bold", json!({}));
    type_text(&mut typed, "x");
    let part = |h: &H| {
        let bytes = save_bytes("t.docx", &h.state().app.session.doc).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        std::io::read_to_string(zip.by_name("word/document.xml").unwrap()).unwrap()
    };
    let (picked, typed) = (part(&h), part(&typed));
    assert!(picked.contains('≠') && !picked.contains("Starbase Symbols"), "{picked}");
    assert_eq!(picked.replace('≠', "x").matches("w:rFonts").count(), typed.matches("w:rFonts").count(), "{picked}\n{typed}");
}

#[test]
fn it_goes_into_a_table_a_header_a_footnote_and_a_text_box() {
    for (what, id, params) in [
        ("a table cell", "insert.table", json!({ "rows": 2, "cols": 2 })),
        ("a header", "insert.header", json!({})),
        ("a footnote", "references.footnote", json!({})),
        ("a text box", "insert.textBox", json!({})),
    ] {
        let mut h = window(1400.0);
        type_text(&mut h, "body");
        run(&mut h, id, params);
        let place = h.state().app.session.sel.focus.clone();
        if what == "a table cell" {
            assert!(place.path.cell().is_some(), "{what}: the caret is in it");
        } else {
            assert_ne!(place.story, StoryRef::Body, "{what}: the caret is in it");
        }
        type_text(&mut h, "a");
        open(&mut h);
        pick(&mut h, "±");
        type_text(&mut h, "b");
        assert!(story_text(&h).contains("a±b"), "{what}: {:?}", story_text(&h));
        assert_eq!(h.state().app.session.sel.focus.story, place.story, "{what}");
        if what != "a table cell" {
            assert!(!body_text(&mut h).contains('±'), "{what}: not in the body");
        }
    }
}

#[test]
fn in_suggesting_it_is_a_suggestion() {
    let mut h = window(1400.0);
    type_text(&mut h, "a");
    run(&mut h, "review.trackChanges", json!({ "value": true }));
    open(&mut h);
    pick(&mut h, "±");
    let list = h.state_mut().app.run("review.trackedSuggestions", json!({})).unwrap().to_string();
    assert!(list.contains('±'), "{list}");
}

#[test]
fn a_click_back_in_the_text_moves_the_next_one_there() {
    let mut h = window(1400.0);
    let (start, height) = wordcraft_ui_egui::canvas::caret_screen(&mut h.state_mut().app).unwrap();
    type_text(&mut h, "ab");
    open(&mut h);
    type_text(&mut h, "zz");
    // Clicked at the start of the line, away from the panel.
    let at = start + vec2(1.0, height / 2.0);
    for pressed in [true, false] {
        frame(
            &mut h,
            vec![Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }],
        );
    }
    steps(&mut h, 2);
    type_text(&mut h, "x");
    assert_eq!((body_text(&mut h).trim_end(), query(&h).as_str()), ("xab", "zz"), "the letters are the page's again");
    // Cleared to see the list again.
    let r = h.state().shell.characters.picker.rect().unwrap();
    let field = r.min + vec2(200.0, 66.0);
    for pressed in [true, false] {
        frame(
            &mut h,
            vec![
                Event::PointerMoved(field),
                Event::PointerButton { pos: field, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE },
            ],
        );
    }
    keys(&mut h, Modifiers::COMMAND, Key::A);
    type_text(&mut h, "tick");
    assert_eq!((body_text(&mut h).trim_end(), query(&h).as_str()), ("xab", "tick"), "and the box's after a click in it");
    pick(&mut h, "✓");
    assert_eq!(body_text(&mut h).trim_end(), "x✓ab");
}

#[test]
fn viewers_cannot_open_it_and_losing_the_right_closes_it() {
    let mut h = window(1400.0);
    assert!(!crate::shell::greyed(&h.state().app, crate::characters::COMMAND));
    open(&mut h);
    run(&mut h, "view.viewing", json!({ "value": true }));
    steps(&mut h, 2);
    assert!(!h.state().shell.characters.picker.is_open());
    assert!(crate::shell::greyed(&h.state().app, crate::characters::COMMAND), "the menu row is grey");
    let Win { app, shell, .. } = h.state_mut();
    shell.characters.open(app);
    steps(&mut h, 2);
    assert!(!h.state().shell.characters.picker.is_open());
    run(&mut h, "view.viewing", json!({ "value": false }));
    h.state_mut().app.session.view.commenting = true;
    assert!(crate::shell::greyed(&h.state().app, crate::characters::COMMAND), "nor someone who may only comment");
}

#[test]
fn it_closes_for_another_document_or_a_dialog() {
    let mut h = window(1400.0);
    open(&mut h);
    run(&mut h, "file.new", json!({ "template": "blank" }));
    steps(&mut h, 2);
    assert!(!h.state().shell.characters.picker.is_open(), "another document");
    let mut h = window(1400.0);
    open(&mut h);
    keys(&mut h, Modifiers::COMMAND, Key::Slash);
    steps(&mut h, 2);
    assert!(!h.state().shell.characters.picker.is_open(), "the shortcuts list");
    let mut h = window(1400.0);
    open(&mut h);
    menu(&mut h, &["Help", "About Starbase"]);
    assert!(!h.state().shell.characters.picker.is_open(), "the About window");
    type_text(&mut h, "x");
    assert_eq!(body_text(&mut h).trim_end(), "", "what is typed behind it goes nowhere");
}

#[test]
fn it_never_covers_the_caret() {
    for (w, height) in [(1200.0, 700.0), (1200.0, 900.0), (1920.0, 1080.0)] {
        for comments in [false, true] {
            let mut h = window(w);
            h.set_size(vec2(w, height));
            steps(&mut h, 3);
            if comments {
                run(&mut h, "view.commentsPane", json!({ "value": true }));
            }
            open(&mut h);
            pick(&mut h, "±");
            for line in 0..45 {
                // Down the page, sometimes at the end of a long line.
                type_text(&mut h, if line % 3 == 0 { "The quick brown fox jumps over the lazy dog and runs away from it all day" } else { "a" });
                keys(&mut h, Modifiers::NONE, Key::Enter);
                steps(&mut h, 2);
                let panel = h.state().shell.characters.picker.rect().unwrap();
                let (at, tall) = wordcraft_ui_egui::canvas::caret_screen(&mut h.state_mut().app).unwrap();
                let caret = Rect::from_min_size(at, vec2(2.0, tall));
                assert!(!covers(panel, caret), "{w}x{height}, comments {comments}, line {line}: {panel:?} over {caret:?}");
                assert!(Rect::from_min_size(Pos2::ZERO, vec2(w, height)).contains_rect(panel), "{w}x{height}: {panel:?}");
            }
        }
    }
}

#[test]
fn the_recent_ones_are_kept_newest_first() {
    let mut h = window(1400.0);
    open(&mut h);
    for t in ["±", "°", "±", "×"] {
        pick(&mut h, t);
    }
    assert_eq!(crate::characters::recent(), ["×", "±", "°"]);
    keys(&mut h, Modifiers::NONE, Key::Escape);
    open(&mut h);
    let listed = h.state().shell.characters.picker.listed(special_characters());
    assert_eq!(&listed[..4], ["×", "±", "°", "–"], "Recent, then Punctuation");
}

#[test]
fn a_ready_made_mean_is_offered_only_where_the_text_font_has_its_bar() {
    let mut h = window(1400.0);
    let family = |h: &H| h.state().app.session.typing_props().font.unwrap_or_else(|| starbase_design::DEFAULT_FONT.to_string());
    open(&mut h);
    let has = |h: &H| h.state().shell.characters.picker.listed(special_characters()).contains(&"x̄");
    let covers_both = |f: &str| "x̄".chars().all(|c| wordcraft_fonts::word::resolve(f, false, false).face.get().covers(c));
    assert_eq!(has(&h), covers_both(&family(&h)), "{}", family(&h));
}

/// What Docs brings itself (not this computer's fonts) must draw everything the panel offers.
#[test]
fn every_offered_character_is_in_the_fonts_docs_brings() {
    let db = crate::drawn_characters_tests::browser_fonts();
    let carried = |f: &str, name: &str| {
        let path = format!("{}/fonts/{f}", env!("CARGO_MANIFEST_DIR"));
        (std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")), name.to_string())
    };
    let fetched = vec![carried("office/Carlito-Regular.ttf", "Carlito"), carried("office/Caladea-Regular.ttf", "Caladea")];
    assert_eq!(db.add_document_fonts(fetched), 2);
    let missing = || -> Vec<char> {
        let single = special_characters().entries.iter().filter(|e| e.about.is_none()).filter_map(|e| {
            let mut c = e.text.chars();
            c.next().filter(|_| c.next().is_none())
        });
        single.filter(|c| db.fallback_for(*c, u32::MAX).is_none()).collect()
    };
    let without = missing();
    assert!(without.len() > 200 && without.contains(&'⇌'), "the small font is needed: {}", without.len());
    assert_eq!(db.add_document_fonts(vec![(crate::bundled_fonts::SYMBOLS_BYTES.to_vec(), crate::bundled_fonts::SYMBOLS.1.into())]), 1);
    assert_eq!(missing(), Vec::<char>::new());
    assert!(!crate::bundled_fonts::font_menu(&[crate::bundled_fonts::SYMBOLS.1.to_string()], false).iter().any(|f| f == "Starbase Symbols"));
}
