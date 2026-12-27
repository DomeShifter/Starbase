//! Card 633: every place in Docs that offers or names a language reads the one table (starbase_spell),
//! shown with languages that don't exist. A document in a language Starbase has no dictionary for says so.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use starbase_spell::pretend;

use crate::shell_tests::{Win, click, click_target, run, steps, type_text, window};

fn tag(h: &Harness<'static, Win>) -> Option<String> {
    wordcraft_engine::packs::caret_language(&h.state().app.session)
}

/// The middle of a test target.
fn middle(h: &Harness<'static, Win>, target: &str) -> egui::Pos2 {
    let t = crate::shell::targets(&h.ctx);
    let at = |i: usize| t[target][i].as_f64().unwrap_or_else(|| panic!("{target} isn't drawn: {t}")) as f32;
    egui::pos2(at(0), at(1))
}

/// A window whose fonts lack the letters of the pretend language's name (a browser has them).
fn window_1200() -> Harness<'static, Win> {
    let h = window(1200.0);
    h.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
    h
}

/// Twelve languages: all of them are in the details bar's menu, the menu keeps its size and scrolls, and
/// the last one can be chosen. The choice goes into the document, and Undo takes it out.
#[test]
fn s633_the_details_bar_offers_every_language_of_the_table() {
    pretend::set(12);
    let mut h = window_1200();
    type_text(&mut h, "Haus");
    let before = tag(&h);
    click_target(&mut h, "details bar: language");
    assert!(h.query_by_label("Qixish").is_some(), "the third language");
    let last = "details bar language: Pretend 12";
    let first = middle(&h, "details bar language: English (UK)");
    let bar = middle(&h, "details bar: language");
    assert!(first.y > bar.y - 460.0 && first.y > 0.0, "the menu keeps its size: {first:?}, bar {bar:?}");
    let before_scroll = middle(&h, last);
    h.hover_at(first);
    for _ in 0..12 {
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -100.0),
            phase: egui::TouchPhase::Move,
            modifiers: Default::default(),
            source: egui::MouseWheelSource::Unknown,
        });
        steps(&mut h, 3);
    }
    let after = middle(&h, last);
    assert!(after.y < bar.y - 50.0 && after.y < before_scroll.y, "it scrolls into sight: {before_scroll:?} to {after:?}");
    click_target(&mut h, last);
    assert_eq!(tag(&h).unwrap().to_lowercase(), starbase_spell::Language::at(11).code());
    assert!(h.query_by_label("Spelling: Pretend 12").is_some(), "the bar names it");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(tag(&h), before);
}

/// The same table in Settings, and the choice is kept under its code.
#[test]
fn s633_settings_offers_every_language_of_the_table() {
    pretend::set(12);
    let mut h = window_1200();
    for l in ["File", "Settings", "Spelling"] {
        click(&mut h, l);
    }
    click_target(&mut h, "spell:language");
    for l in starbase_spell::Language::all() {
        assert!(h.query_all_by_label(l.name()).next().is_some(), "{} is offered", l.name());
    }
    click_target(&mut h, &format!("spell:language:{}", starbase_spell::Language::at(2).name()));
    assert!(h.query_by_label("Close settings").is_some(), "still in Settings");
}

/// A document in French keeps its language, and the bar says calmly that it isn't checked. Opening the menu
/// or looking changes nothing.
#[test]
fn s633_a_language_without_a_dictionary_is_named_and_kept() {
    let mut h = window_1200();
    type_text(&mut h, "Bonjour le monde");
    run(&mut h, "review.language", json!({"lang": "fr-FR", "default": true}));
    let (kept, rev) = (tag(&h), h.state().app.session.rev());
    assert_eq!(kept.as_deref(), Some("fr-FR"));
    let line = h.state().app.session.doc.plain_text(wordcraft_doc::StoryRef::Body);
    assert!(h.query_by_label_contains(", not checked").is_some_and(|n| format!("{n:?}").contains("French")));
    click_target(&mut h, "details bar: language");
    assert!(h.query_by_label_contains("It keeps its language").is_some());
    h.key_press(egui::Key::Escape);
    steps(&mut h, 3);
    assert_eq!((tag(&h), h.state().app.session.rev()), (kept, rev), "looking changes nothing");
    assert_eq!(h.state().app.session.doc.plain_text(wordcraft_doc::StoryRef::Body), line);
}

/// Australian English is checked with the British dictionary, and is said to be.
#[test]
fn s633_a_region_without_a_dictionary_names_the_one_that_checks_it() {
    let mut h = window_1200();
    run(&mut h, "review.language", json!({"lang": "en-AU", "default": true}));
    assert!(h.query_by_label("Spelling: English (UK)").is_some());
    assert_eq!(tag(&h).as_deref(), Some("en-AU"), "the document keeps its own");
    // The British row would change the document, so it has no tick until it is chosen.
    let ticked = |h: &Harness<'static, Win>| h.get_by_label_contains("(your usual)").accesskit_node().toggled();
    click_target(&mut h, "details bar: language");
    assert_eq!(ticked(&h), Some(egui::accesskit::Toggled::False));
    click_target(&mut h, "details bar language: English (UK)");
    assert_eq!(tag(&h).as_deref(), Some("en-GB"));
    click_target(&mut h, "details bar: language");
    assert_eq!(ticked(&h), Some(egui::accesskit::Toggled::True));
}

/// Text in a language of the table without a list of synonyms gets no English ones.
#[test]
fn s633_no_english_synonyms_in_another_language() {
    pretend::set(3);
    let opens = |lang: &str| {
        let mut h = window_1200();
        type_text(&mut h, "held");
        run(&mut h, "select.text", json!({"text": "held"}));
        run(&mut h, "review.language", json!({"lang": lang}));
        let mut s = crate::synonyms::Synonyms::default();
        s.try_open(&h.state().app, 0.0);
        s.open.is_some()
    };
    assert!(opens("en-GB") && opens("fr-FR"), "as before this card");
    assert!(!opens("qx-QX"));
}
