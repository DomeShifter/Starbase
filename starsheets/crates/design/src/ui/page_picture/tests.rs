use super::*;

const A4: PageShape = PageShape { size: vec2(595.0, 842.0), top: 57.0, bottom: 57.0, left: 57.0, right: 57.0 };

fn drawn(pages: &[PageShape]) -> (Rect, Vec<Rect>) {
    let ctx = egui::Context::default();
    let mut out = None;
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let (r, pages) = page_picture(ui, &Look::DARK, vec2(148.0, 150.0), pages);
        out = Some((r.rect, pages));
    })
    .textures_delta
    .clear();
    out.expect("drawn")
}

#[test]
fn a_page_keeps_its_shape_inside_the_box() {
    let wide = PageShape { size: vec2(842.0, 595.0), ..A4 };
    let envelope = PageShape { size: vec2(312.0, 1500.0), ..A4 };
    for page in [A4, wide, envelope] {
        let (area, at) = drawn(&[page]);
        assert_eq!(at.len(), 1);
        assert!(area.contains_rect(at[0]), "{at:?} in {area:?}");
        assert!((at[0].aspect_ratio() - page.size.x / page.size.y).abs() < 0.01);
    }
}

#[test]
fn two_pages_stand_apart_on_one_scale() {
    let wide = PageShape { size: vec2(842.0, 595.0), ..A4 };
    let (area, at) = drawn(&[A4, wide]);
    assert!(area.contains_rect(at[0]) && area.contains_rect(at[1]));
    assert!(at[0].right() < at[1].left());
    assert!((at[0].height() - at[1].width()).abs() < 0.01);
}

#[test]
fn margins_that_cross_and_no_page_at_all_do_no_harm() {
    let (_, at) = drawn(&[PageShape { left: 500.0, right: 500.0, ..A4 }]);
    assert_eq!(at.len(), 1);
    assert!(drawn(&[]).1.is_empty() && drawn(&[PageShape::default()]).1.is_empty());
}

/// The window's switch beside the picture, with an upright and a wide page: no part is chosen.
#[test]
fn a_switch_with_nothing_chosen_takes_the_arrow_keys() {
    for (key, want) in [(egui::Key::ArrowLeft, 0), (egui::Key::ArrowRight, 1)] {
        let ctx = egui::Context::default();
        let mut picked = None;
        for frame in 0..3 {
            let mut raw = egui::RawInput::default();
            if frame == 2 {
                raw.events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
            }
            ctx.run_ui(raw, |ui| {
                let (now, parts) = crate::ui::segmented(ui, &Look::LIGHT, &["Portrait", "Landscape"], usize::MAX, &[]);
                if frame == 1 {
                    parts[0].request_focus();
                }
                picked = now;
            })
            .textures_delta
            .clear();
        }
        assert_eq!(picked, Some(want), "{key:?}");
    }
}
