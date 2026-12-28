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
    for words in [
        "This server had accounts before",
        "Their list, users.json in the folder .starsheets of the data folder (/data), is missing or damaged",
        "Don't make an account yet: that would start a new list",
        "Stop Starbase and keep a copy of .starsheets",
        "copy .starsheets again from the old place",
        "put users.json back from a backup",
    ] {
        assert!(says(&h, words), "{words}");
    }
    assert!(!says(&h, "no accounts yet") && !says(&h, ASK));
}

/// The whole window at `height`: the form is as tall as the real one, with a line about what went wrong.
fn low_window(height: f32, had: bool, wrong: &'static str) -> Harness<'static> {
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, height)).with_accessibility_check(false).allow_missing_glyphs().build_ui(move |ui| {
        let ctx = ui.ctx().clone();
        house::dialog(&ctx, "starsheets_setup", 400.0, "Welcome to Starbase", None, |ui| {
            form(ui, &[wrong], |ui| {
                super::ui(ui, had);
                ui.add_space(500.0);
                ui.label("Password again");
            });
            ui.label(RichText::new(wrong).size(house::NOTE));
            house::actions(ui, &["Create account"]);
        });
    });
    h.run();
    h
}

#[test]
fn the_title_and_the_button_stay_in_view_on_a_low_screen() {
    const WRONG: &str = "That setup code isn't right. Look in the server's log for the newest one, and type it here once more, please.";
    for height in [500.0, 600.0, 700.0, 900.0] {
        for (had, open) in [(false, false), (false, true), (true, false)] {
            let mut h = low_window(height, had, WRONG);
            if open {
                h.get_by_label(ASK).click();
                h.run();
                assert!(says(&h, "don't make an account here"));
            }
            for words in ["Welcome to Starbase", WRONG, "Create account"] {
                let r = h.get_by_label(words).rect();
                assert!(r.top() >= 0.0 && r.bottom() <= height, "{words} at {r:?} in {height} (had {had}, open {open})");
            }
        }
    }
}

#[test]
fn tab_brings_a_field_out_of_view_into_it() {
    use starbase_design::half_written::WindowField;
    use std::{cell::Cell, rc::Rc};
    // The last field: its place and whether it has the focus; and where the form ends.
    let last = Rc::new(Cell::new((egui::Rect::NOTHING, false, 0.0)));
    let seen = last.clone();
    let mut texts: [String; 5] = Default::default();
    let mut first = true;
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 600.0)).with_accessibility_check(false).allow_missing_glyphs().build_ui(move |ui| {
        let ctx = ui.ctx().clone();
        house::dialog(&ctx, "starsheets_setup", 400.0, "Welcome to Starbase", None, |ui| {
            let (rect, focus) = form(ui, &[], |ui| {
                super::ui(ui, true);
                let mut end = (egui::Rect::NOTHING, false);
                for (i, text) in texts.iter_mut().enumerate() {
                    ui.add_space(50.0);
                    let r = in_view(house::text_box(ui, &format!("field{i}"), &mut WindowField(text), "Type here"));
                    if std::mem::take(&mut first) {
                        r.request_focus();
                    }
                    end = (r.rect, r.has_focus());
                }
                end
            });
            seen.set((rect, focus, ui.cursor().top()));
            house::actions(ui, &["Create account"]);
        });
    });
    h.run();
    let (rect, _, end) = last.get();
    assert!(rect.top() > end, "the last field starts out of view: {rect:?}, the form ends at {end}");
    for _ in 0..8 {
        if last.get().1 {
            break;
        }
        h.key_press(Key::Tab);
        h.run();
    }
    let (rect, focus, end) = last.get();
    assert!(focus && rect.bottom() <= end, "{rect:?}, the form ends at {end}, focus {focus}");
}
