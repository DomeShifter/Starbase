//! Card 540: Docs has the one About window and never WordCraft's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::shell_tests::{Win, body_text, keys, steps, type_text, window};

#[track_caller]
fn ours_only(h: &mut Harness<'static, Win>) {
    for _ in 0..4 {
        steps(h, 1);
        for engine in ["About WordCraft", "Contributors", "Language data"] {
            assert!(h.query_by_label_contains(engine).is_none(), "WordCraft's window was drawn: {engine}");
        }
    }
    assert!(h.query_by_label(&format!("Version {}", starbase_design::about::VERSION)).is_some());
    assert!(h.state().app.dialog.is_none());
}

#[test]
fn help_about_starbase_opens_our_window_and_the_text_gets_no_keys() {
    let mut h = window(1400.0);
    type_text(&mut h, "Kept");
    h.get_by_label("Help").click();
    steps(&mut h, 3);
    h.get_by_label_contains("About Starbase").click();
    ours_only(&mut h);
    type_text(&mut h, "lost");
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    assert_eq!(body_text(&mut h).trim(), "Kept");
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 3);
    assert!(h.query_by_label("About Starbase").is_none(), "Esc closes it");
    assert_eq!(body_text(&mut h).trim(), "Kept");
}

/// Alt+/ and Alt+Q open the menu search, but not on top of the window.
#[test]
fn no_menu_search_over_the_window() {
    let mut h = window(1400.0);
    let ctx = h.ctx.clone();
    for open in [true, false] {
        if open {
            starbase_design::about::open(&ctx);
        } else {
            keys(&mut h, Modifiers::NONE, Key::Escape);
        }
        steps(&mut h, 2);
        keys(&mut h, Modifiers::ALT, Key::Slash);
        assert_eq!(h.state().shell.searching(), !open, "Alt+/ with the window open: {open}");
    }
    let mut shell = crate::shell::Shell::default();
    starbase_design::about::open(&ctx);
    shell.door(&mut h.state_mut().app, &ctx, None, starbase_design::own_doc::Door::Search);
    assert!(!shell.searching(), "Alt+Q");
}

/// Every name WordCraft's window has (its File page, key tips and ribbon use them).
#[test]
fn wordcrafts_about_gives_way_to_ours() {
    for name in ["about", "contributors", "models", "languageData"] {
        let mut h = window(1400.0);
        h.state_mut().app.run("ui.dialog", json!({ "name": name })).unwrap();
        assert!(h.state().app.dialog.is_some(), "control: {name} is WordCraft's");
        ours_only(&mut h);
    }
}

#[test]
fn no_menu_names_an_engine() {
    let all = crate::shell::menu_paths(&window(1400.0).state().app);
    assert!(all.len() > 100, "control: {}", all.len());
    let about: Vec<String> = all.into_iter().filter(|p| p.contains("About") || p.contains("Craft")).collect();
    assert_eq!(about, ["Help › About Starbase"]);
}

/// Open-source licences has WordCraft's notices as they are now. Red after an engine update: run
/// starsheets/scripts/make-licences.py.
#[test]
fn the_licences_page_has_wordcrafts_notices() {
    let page = include_str!("../../../starsheets/app/licences.html");
    for text in [
        include_str!("../../upstream/wordcraft/NOTICE"),
        include_str!("../../upstream/wordcraft/ATTRIBUTION.md"),
        include_str!("../../../NOTICE"),
        include_str!("../fonts/office/LICENSE-OFL-Carlito.txt"),
    ] {
        let shown = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        assert!(page.contains(&shown), "not on the page: {}", text.lines().next().unwrap_or_default());
    }
}
