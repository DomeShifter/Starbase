#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]
use super::*;

/// Runs `test` in a window whose fonts are loaded.
fn within(test: impl Fn(&mut Ui)) {
    let ctx = egui::Context::default();
    for pass in 0..4 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::header::font(ui.ctx(), text::BODY);
            if pass == 3 {
                test(ui);
            }
        });
        out.textures_delta.clear();
    }
}

fn runs(ui: &Ui, words: &str) -> Vec<(String, egui::FontFamily)> {
    let g = menu_words(ui, words, text::BODY, Color32::RED).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    assert_eq!(g.job.text, words);
    assert!(g.job.sections.iter().all(|s| s.format.font_id.size == text::BODY && s.format.color == Color32::RED));
    assert!((g.size().x - menu_words_width(ui, words, text::BODY)).abs() < 0.01);
    g.job.sections.iter().map(|s| (g.job.text[s.byte_range.start.0..s.byte_range.end.0].to_string(), s.format.font_id.family.clone())).collect()
}

#[test]
fn a_menus_words_are_in_the_house_face_and_signs_it_lacks_in_the_apps() {
    let house = || egui::FontFamily::Name(crate::header::FAMILY.into());
    let app = || egui::FontFamily::Proportional;
    within(|ui| {
        assert_eq!(runs(ui, "Page setup"), [("Page setup".into(), app())], "no menu, no face");
        ui.scope(|ui| {
            menu_face(ui);
            assert_eq!(runs(ui, "Page setup"), [("Page setup".into(), house())]);
            assert_eq!(runs(ui, "Ctrl+↑"), [("Ctrl+".into(), house()), ("↑".into(), app())]);
            assert_eq!(runs(ui, "春 ❖ list"), [("春".into(), app()), (" ".into(), house()), ("❖".into(), app()), (" list".into(), house())]);
        });
        assert_eq!(runs(ui, "Page setup"), [("Page setup".into(), app())], "the rest of the window keeps its own");
    });
}
