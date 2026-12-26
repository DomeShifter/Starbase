//! Card 355 S3c: the public viewer's header. Wording and looks are James's how-to; here: which of
//! the badge and the Download button shows, and that nothing else is on the bar.
use super::*;
use egui_kittest::kittest::Queryable;

type Run = (bool, bool, bool); // (download allowed, download clicked, ready)

fn bar(download: bool) -> egui_kittest::Harness<'static, Run> {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 200.0)).build_ui_state(
        |ui, st: &mut Run| {
            if !st.2 {
                return;
            }
            let out = show(ui, &Bar { app: "docs", name: "Budget 2027.docx", download: st.0 });
            st.1 |= out.download;
        },
        (download, false, false),
    );
    egui_extras::install_image_loaders(&h.ctx);
    crate::fonts::install_shared_faces(&h.ctx);
    // The harness already drew frames while it was built, before the loaders and fonts existed. The
    // apps install both before their first frame, so the bar draws nothing until `ready` (egui would
    // paint its "⚠" failed-image mark, a glyph the default fonts lack).
    h.state_mut().2 = true;
    h.run();
    h
}

#[test]
fn view_only_shows_the_badge_and_no_download() {
    let h = bar(false);
    assert!(h.query_by_label("View only").is_some(), "badge");
    assert!(h.query_by_label("Download").is_none(), "no Download");
}

#[test]
fn download_allowed_shows_the_button_and_no_badge() {
    let h = bar(true);
    assert!(h.query_by_label("Download").is_some(), "Download");
    assert!(h.query_by_label("View only").is_none(), "no badge");
}

#[test]
fn the_bar_has_the_name_and_the_note_and_exactly_the_one_button() {
    for allowed in [false, true] {
        let h = bar(allowed);
        assert!(h.query_by_label("Budget 2027.docx").is_some(), "the name");
        assert!(h.query_by_label("Shared with a public link").is_some(), "the note");
        let buttons: Vec<_> = h.query_all_by_role(egui::accesskit::Role::Button).collect();
        assert_eq!(buttons.len(), usize::from(allowed), "allowed={allowed}: only Download is a button, and only when allowed");
    }
}

#[test]
fn clicking_download_reports_it() {
    let mut h = bar(true);
    h.get_by_label("Download").click();
    h.run_steps(2);
    assert!(h.state().1, "the click comes back to the app");
}

#[test]
fn the_bar_is_the_header_height_and_text_is_at_least_12() {
    assert_eq!(HEIGHT, header::HEIGHT);
    const { assert!(BADGE_TEXT >= 12.0 && NOTE_TEXT >= 12.0) };
}

#[test]
fn the_bar_is_64_px_high_on_the_page_colour_with_a_one_px_line() {
    for allowed in [false, true] {
        let h = bar(allowed);
        let mut rects = Vec::new();
        fn flat(s: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
            match s {
                egui::Shape::Rect(r) => out.push(r.clone()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
                _ => {}
            }
        }
        h.output().shapes.iter().for_each(|c| flat(&c.shape, &mut rects));
        let back = rects.iter().find(|r| r.fill == rgb(0xF9FBFD) && (r.rect.height() - 64.0).abs() < 0.01).expect("a 64 px #F9FBFD background");
        assert_eq!(back.rect.width(), 1280.0 - 16.0, "the whole width the host gives (the harness frame keeps 8 px each side)");
        let line = h
            .output()
            .shapes
            .iter()
            .any(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == rgb(0xDADDEA) && stroke.width == 1.0));
        assert!(line, "a 1 px #DADDEA line under the bar");
    }
}

#[test]
fn the_download_button_carries_the_download_icon() {
    let accent = rgb(crate::deep_space::LIGHT.accent);
    let strokes = |h: &egui_kittest::Harness<'static, Run>| {
        let mut n = 0;
        fn walk(s: &egui::Shape, accent: Color32, n: &mut usize) {
            match s {
                egui::Shape::LineSegment { stroke, .. } if stroke.color == accent => *n += 1,
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, accent, n)),
                _ => {}
            }
        }
        h.output().shapes.iter().for_each(|c| walk(&c.shape, accent, &mut n));
        n
    };
    assert_eq!(strokes(&bar(true)), 4, "the arrow (3 strokes) and tray (1) in the accent colour");
    assert_eq!(strokes(&bar(false)), 0, "no icon without the button");
}
