//! Card 702, with real clicks and keys.
use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::*;

fn window(had: bool) -> Harness<'static> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .with_accessibility_check(false)
        .allow_missing_glyphs()
        .build_ui(move |ui| super::ui(ui, had));
    h.run();
    h
}

fn says(h: &Harness, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

#[test]
fn a_new_owner_sees_one_quiet_line_that_opens() {
    let mut h = window(false);
    assert!(says(&h, "This server has no accounts yet. Make yours"));
    assert!(!says(&h, "don't make an account") && !says(&h, "had accounts before"));
    h.get_by_label(ASK).click();
    h.run();
    for words in [
        "don't make an account here",
        "probably not connected",
        ".starsheets wasn't copied",
        "Stop Starbase",
        "before :/data in your Docker settings",
    ] {
        assert!(says(&h, words), "{words}");
    }
    // And by keyboard: it closes again.
    h.get_by_label(ASK).focus();
    h.key_press(Key::Enter);
    h.run();
    assert!(!says(&h, "don't make an account"));
}

#[test]
fn a_server_that_had_accounts_says_so_at_once() {
    let h = window(true);
    for words in ["This server had accounts before", "/data", "is missing or can't be read", "Don't make an account here yet", "copy .starsheets too"]
    {
        assert!(says(&h, words), "{words}");
    }
    assert!(!says(&h, "no accounts yet") && !says(&h, ASK));
}
