//! Card 113 slice 4: a comment and each reply show when they were written under the name
//! ("Today, 09:12", as the mockup); an entry from a file without a date shows no time.

use egui_kittest::kittest::Queryable;
use gridcraft_engine::core::CellRef;
use serde_json::json;

use super::*;

const OLD: &str = "2025-01-02T08:05:00Z";

fn app() -> SheetApp {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default());
    app.session.execute("file.new", json!({})).unwrap();
    // As the card's own buttons send them: signed, so dated now.
    app.session.execute("review.newComment", signed(json!({ "cell": "B2", "text": "Is 148 right?" }))).unwrap();
    app.session.execute("review.replyComment", json!({ "cell": "B2", "text": "From an old file", "author": "Sam (sam)" })).unwrap();
    app.session.execute("review.replyComment", json!({ "cell": "B2", "text": "Yes", "author": "Sam (sam)", "date": OLD })).unwrap();
    app.session.execute("selection.set", json!({ "range": "B2" })).unwrap();
    app.grid.cells_rect = Some(egui::Rect::from_min_size(egui::pos2(40.0, 30.0), vec2(900.0, 600.0)));
    app.fonts_ready = true;
    app
}

fn times(app: &SheetApp) -> Vec<String> {
    let c = app.session.active().unwrap().wb.active().unwrap().comments[&CellRef::new(1, 1)].clone();
    (0..=c.replies.len()).map(|k| entry_when(&c, k)).collect()
}

#[test]
fn the_card_shows_when_each_entry_was_written() {
    let mut a = app();
    let t = times(&a);
    let old = version_client::comment_when(version_client::iso_secs(OLD).unwrap());
    // The new comment is "Today, hh:mm"; the undated reply has none; the dated one its own day.
    assert!(t[0].starts_with("Today, "), "{t:?}");
    assert_eq!(t[1], "");
    assert_eq!(t[2], old);
    let mut comments = Comments::default();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .allow_missing_glyphs()
        .with_accessibility_check(false)
        .build_ui(|ui| comments.ui(&mut a, ui));
    h.run_steps(4);
    // Both times are drawn on the card (found by their words), next to the words they belong to.
    h.get_by_label(&t[0]);
    h.get_by_label(&old);
    h.get_by_label("From an old file");
    let shown = h.query_all_by_label(&t[0]).count() + h.query_all_by_label(&old).count();
    assert_eq!(shown, 2, "two dated entries, two times; the undated reply shows none");
}

/// Light and dark pictures of the card for the lead (written only where a home folder exists).
#[test]
fn the_card_with_times_pictured_light_and_dark() {
    for dark in [false, true] {
        let mut a = app();
        let mut comments = Comments::default();
        let ctx = egui::Context::default();
        crate::fonts::install();
        let mut defs = gridcraft_ui_egui::theme::font_definitions();
        starbase_design::fonts::add_shared_faces(&mut defs);
        ctx.set_fonts(defs);
        crate::theme::install(&ctx);
        crate::theme::sync_dark(&ctx, dark);
        let shot = starbase_design::shot::render(&ctx, vec2(700.0, 420.0), 4, |ui| comments.ui(&mut a, ui));
        crate::theme::sync_dark(&ctx, false);
        let first = &shot.rgba[..4];
        assert!(shot.rgba.chunks(4).filter(|p| *p != first).count() > 2000, "dark={dark}: blank picture");
        let Some(home) = std::env::var_os("HOME") else { continue };
        let dir = std::path::Path::new(&home).join(".cache/starbase-shots/s113b");
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        let file = std::fs::File::create(dir.join(if dark { "card-times-dark.png" } else { "card-times-light.png" })).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), shot.width, shot.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&shot.rgba).unwrap();
    }
}
