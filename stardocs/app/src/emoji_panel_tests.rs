//! Card 625: Insert › Emoji in Docs itself: the emoji half of the character panel, what goes into the text,
//! and that the font Docs brings draws every emoji the panel offers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Key, Modifiers, PointerButton};
use serde_json::json;
use starbase_design::ui::character_picker::{Half, emoji};
use wordcraft_doc::StoryRef;
use wordcraft_engine::io::save_bytes;

use crate::characters::{EMOJI_COMMAND, RECENT_EMOJI_KEY, TONE_KEY, recent, tone};
use crate::shell::{greyed, store};
use crate::shell_tests::{Win, body_text, keys, menu, run, steps, type_text, window};

type H = egui_kittest::Harness<'static, Win>;

fn open(h: &mut H) {
    menu(h, &["Insert", "Emoji"]);
    let p = &h.state().shell.characters.picker;
    assert!(p.is_open() && p.half() == Half::Emoji, "the menu opens this half");
}

fn frame(h: &mut H, events: Vec<Event>) {
    h.input_mut().events.extend(events);
    steps(h, 1);
}

/// Presses on the tile showing `t` and gives back the release.
fn press_on(h: &mut H, t: &str) -> Event {
    let at = h.state().shell.characters.picker.tiles().into_iter().find(|(s, _)| *s == t).expect("on the screen").1.center();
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

fn find_and_enter(h: &mut H, name: &str) {
    type_text(h, name);
    keys(h, Modifiers::NONE, Key::Enter);
    steps(h, 2);
}

fn text(h: &mut H) -> String {
    body_text(h).trim_end().to_string()
}

#[test]
fn click_an_emoji_and_type_on_with_one_undo_for_each_pick() {
    let mut h = window(1400.0);
    type_text(&mut h, "Hi ");
    open(&mut h);
    let release = press_on(&mut h, "🎉");
    frame(&mut h, vec![release, Event::Text(" ".into())]);
    type_text(&mut h, "ok");
    pick(&mut h, "👍");
    assert_eq!(text(&mut h), "Hi 🎉 ok👍");
    let p = &h.state().shell.characters.picker;
    assert!(p.is_open() && p.query().is_empty(), "it stays, and the letters were the page's");
    let mut seen = Vec::new();
    for _ in 0..3 {
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        seen.push(text(&mut h));
    }
    assert_eq!(seen, ["Hi 🎉 ok", "Hi 🎉", "Hi"]);
}

#[test]
fn the_first_letters_are_the_search_and_enter_puts_in_the_first_find() {
    let mut h = window(1400.0);
    type_text(&mut h, "one ");
    let Win { app, shell, .. } = h.state_mut();
    shell.characters.open(app, Half::Emoji);
    frame(&mut h, vec![Event::Text("uk".into())]);
    steps(&mut h, 1);
    let query = h.state().shell.characters.picker.query().to_string();
    assert_eq!((query.as_str(), text(&mut h).as_str()), ("uk", "one"));
    keys(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 2);
    type_text(&mut h, "x");
    assert_eq!(text(&mut h), "one 🇬🇧x");
}

#[test]
fn an_emoji_in_a_skin_tone_is_one_sign_for_the_arrows_and_delete() {
    store::set(TONE_KEY, "4");
    let mut h = window(1400.0);
    for (name, want) in [("thumbs up", "👍🏾"), ("people holding hands", "🧑🏾‍🤝‍🧑🏾"), ("scotland", "🏴󠁧󠁢󠁳󠁣󠁴󠁿")]
    {
        type_text(&mut h, "ab");
        keys(&mut h, Modifiers::NONE, Key::ArrowLeft);
        open(&mut h);
        find_and_enter(&mut h, name);
        assert_eq!(text(&mut h), format!("a{want}b"));
        keys(&mut h, Modifiers::NONE, Key::ArrowLeft);
        type_text(&mut h, "x");
        assert_eq!(text(&mut h), format!("ax{want}b"), "one step to the left is before it");
        keys(&mut h, Modifiers::NONE, Key::ArrowRight);
        keys(&mut h, Modifiers::NONE, Key::Backspace);
        assert_eq!(text(&mut h), "axb", "one Backspace takes it whole");
        keys(&mut h, Modifiers::COMMAND, Key::A);
        keys(&mut h, Modifiers::NONE, Key::Delete);
    }
}

#[test]
fn the_tone_and_the_recent_emoji_are_kept_apart_from_the_characters() {
    let mut h = window(1400.0);
    open(&mut h);
    assert_eq!(tone(), 0);
    for label in ["Skin tone", "Medium"] {
        crate::shell_tests::click(&mut h, label);
        steps(&mut h, 2);
    }
    assert_eq!((tone(), text(&mut h).as_str()), (3, ""));
    assert!(h.state().shell.characters.picker.has_keyboard(), "the search keeps the keyboard");
    for t in ["👍", "🎉", "👍"] {
        pick(&mut h, t);
    }
    assert_eq!(text(&mut h), "👍🏽🎉👍🏽");
    assert_eq!((recent(Half::Emoji), recent(Half::Characters).len()), (vec!["👍".to_string(), "🎉".into()], 0));
    // A character found from the emoji half is a recent character.
    keys(&mut h, Modifiers::NONE, Key::Escape);
    open(&mut h);
    find_and_enter(&mut h, "not equal to");
    assert_eq!((recent(Half::Emoji).len(), recent(Half::Characters)), (2, vec!["≠".to_string()]));
    open(&mut h);
    assert_eq!(h.state().shell.characters.picker.listed()[..3], ["👍", "🎉", "😀"]);
    // A tone nobody could have chosen is none.
    store::set(TONE_KEY, "9");
    assert_eq!(tone(), 0);
    // The account takes what is written, also of the longest signs.
    let rule = |name: &str| starbase_design::settings::NAMES.iter().find(|(n, _)| *n == name).unwrap().1;
    assert!(rule("docs.recent_emoji")(&json!(store::get(RECENT_EMOJI_KEY).unwrap())));
    let code = |t: &str| t.chars().map(|c| format!("{:X}", u32::from(c))).collect::<Vec<_>>().join("+");
    let refused: Vec<_> = emoji().entries.iter().filter(|e| !rule("docs.recent_emoji")(&json!(code(e.text)))).map(|e| e.text).collect();
    assert!(refused.is_empty(), "{refused:?}");
    assert!(rule("docs.emoji_tone")(&json!("3")) && !rule("docs.emoji_tone")(&json!("6")));
}

#[test]
fn it_goes_into_a_header_a_table_and_a_suggestion() {
    for (id, params) in [
        ("insert.table", json!({ "rows": 2, "cols": 2 })),
        ("insert.header", json!({})),
        ("references.footnote", json!({})),
        ("insert.textBox", json!({})),
    ] {
        let mut h = window(1400.0);
        type_text(&mut h, "body");
        run(&mut h, id, params);
        let story = h.state().app.session.sel.focus.story;
        type_text(&mut h, "a");
        open(&mut h);
        pick(&mut h, "🎉");
        type_text(&mut h, "b");
        let s = &h.state().app.session;
        assert!(s.doc.plain_text(story).contains("a🎉b"), "{id}: {:?}", s.doc.plain_text(story));
        assert!(story == StoryRef::Body || !body_text(&mut h).contains('🎉'), "{id}: not in the body");
    }
    let mut h = window(1400.0);
    run(&mut h, "review.trackChanges", json!({ "value": true }));
    open(&mut h);
    pick(&mut h, "🎉");
    let list = h.state_mut().app.run("review.trackedSuggestions", json!({})).unwrap().to_string();
    assert!(list.contains('🎉'), "{list}");
}

#[test]
fn the_saved_file_has_the_emoji_and_no_font_for_it() {
    let part = |t: &str| {
        let mut h = window(1400.0);
        type_text(&mut h, "a");
        if t == "x" {
            type_text(&mut h, t);
        } else {
            open(&mut h);
            find_and_enter(&mut h, t);
        }
        let bytes = save_bytes("t.docx", &h.state().app.session.doc).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        std::io::read_to_string(zip.by_name("word/document.xml").unwrap()).unwrap()
    };
    let (picked, typed) = (part("uk"), part("x"));
    assert!(picked.contains("🇬🇧") && !picked.contains("Emoji"), "{picked}");
    assert_eq!(picked.matches("w:rFonts").count(), typed.matches("w:rFonts").count());
}

#[test]
fn it_is_grey_and_closes_for_somebody_who_may_not_write() {
    let mut h = window(1400.0);
    assert!(!greyed(&h.state().app, EMOJI_COMMAND));
    open(&mut h);
    run(&mut h, "view.viewing", json!({ "value": true }));
    steps(&mut h, 2);
    assert!(!h.state().shell.characters.picker.is_open() && greyed(&h.state().app, EMOJI_COMMAND));
    run(&mut h, "view.viewing", json!({ "value": false }));
    h.state_mut().app.session.view.commenting = true;
    assert!(greyed(&h.state().app, EMOJI_COMMAND));
}

/// Each emoji, in each skin tone, is one picture of the font Docs brings: none blank, none in pieces.
#[test]
fn every_offered_emoji_is_drawn_by_the_font_docs_brings() {
    let db = crate::drawn_characters_tests::browser_fonts();
    let dir = format!("{}/fonts/emoji", env!("CARGO_MANIFEST_DIR"));
    let file = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().path()).find(|p| p.extension().is_some_and(|e| e == "ttf")).unwrap();
    assert_eq!(db.add_document_fonts(vec![(std::fs::read(file).unwrap(), wordcraft_fonts::OWN_COLOR_EMOJI.into())]), 1);
    let face = db.color_emoji().expect("the colour font");
    let mut seen = 0;
    let mut wrong = Vec::new();
    for e in &emoji().entries {
        for tone in if e.tones.is_empty() { 0..=0 } else { 0..=5 } {
            let t = e.toned(tone);
            let glyphs = wordcraft_fonts::shape(&face, &t, &[], |c| c);
            seen += 1;
            if glyphs.len() != 1 || glyphs[0].gid == 0 || face.color_glyph(glyphs[0].gid, 26.0).is_none() {
                wrong.push(t);
            }
        }
    }
    assert!(seen > 3_500 && wrong.is_empty(), "{seen}: {wrong:?}");
    // On a clear ground, in colour, and no larger than a tile.
    let side = |t: &str| {
        let i = crate::character_pictures::colours(&face, t, 26.0).unwrap();
        assert_eq!(i.pixels[0].a(), 0, "{t}: clear at the corner");
        assert!(i.pixels.iter().any(|p| p.a() == 255 && p.r().abs_diff(p.b()) > 60), "{t}: in colour");
        i.size[0].max(i.size[1])
    };
    for t in ["😀", "🇬🇧", "👍🏽", "🧑🏾‍🤝‍🧑🏾", "❤️"] {
        assert!((20..=40).contains(&side(t)), "{t}: {}", side(t));
    }
    // What the font has no one picture of is no tile, rather than its first part.
    assert!(crate::character_pictures::colours(&face, "🎉👍", 26.0).is_none());
}

/// Whether a new document with one search in Special characters asks for the colour font. What was laid out before
/// counts for the whole program, so this runs alone: the test below starts it.
#[test]
#[ignore = "started by a_search_in_special_characters_asks_for_the_emoji_font, in a program of its own"]
fn alone_the_emoji_font_is_asked_for() {
    let met = wordcraft_fonts::emoji::emoji_met;
    let mut h = window(1400.0);
    type_text(&mut h, "a");
    menu(&mut h, &["Insert", "Special characters"]);
    steps(&mut h, 2);
    assert!(h.state().shell.characters.picker.half() == Half::Characters && !met(), "characters alone need no emoji font");
    type_text(&mut h, "star");
    steps(&mut h, 2);
    assert!(h.state().shell.characters.picker.listed().contains(&"⭐") && met());
}

#[test]
fn a_search_in_special_characters_asks_for_the_emoji_font() {
    let me = std::env::current_exe().unwrap();
    let out =
        std::process::Command::new(me).args(["--exact", "emoji_panel_tests::alone_the_emoji_font_is_asked_for", "--ignored"]).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

#[test]
fn escape_after_tab_gives_the_page_its_keyboard_back() {
    for half in ["Emoji", "Special characters"] {
        for tabs in 0..6 {
            let mut h = window(1400.0);
            type_text(&mut h, "Hi");
            menu(&mut h, &["Insert", half]);
            steps(&mut h, 2);
            for _ in 0..tabs {
                keys(&mut h, Modifiers::NONE, Key::Tab);
                steps(&mut h, 1);
                assert!(h.state().shell.characters.picker.has_keyboard(), "{half}, {tabs}");
            }
            keys(&mut h, Modifiers::NONE, Key::Escape);
            assert!(!h.state().shell.characters.picker.is_open(), "{half}, {tabs}");
            type_text(&mut h, "x");
            assert_eq!(text(&mut h), "Hix", "{half}, {tabs}");
        }
    }
}
