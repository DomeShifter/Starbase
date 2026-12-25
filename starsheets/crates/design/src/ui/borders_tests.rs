//! Card 624: the paper joins paragraphs into boxes as it is told, never changes its height, and
//! the buttons have names a screen reader can say.

use super::*;

fn line() -> Option<BorderLine> {
    Some(BorderLine { kind: LineKind::Solid, width: 1.0, colour: Color32::BLACK })
}

fn para(text: &str, joined: bool) -> PreviewPara {
    PreviewPara { spans: vec![PreviewSpan { text: text.into(), ..PreviewSpan::default() }], sides: [line(); 4], fill: None, joined }
}

/// Runs `draw` in a window 400 wide and returns what it gave back the second time.
fn drawn<T>(mut draw: impl FnMut(&mut Ui) -> T) -> T {
    let ctx = egui::Context::default();
    let raw = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 600.0))), ..Default::default() };
    let mut out = None;
    for _ in 0..2 {
        ctx.run_ui(raw(), |ui| out = Some(draw(ui))).textures_delta.clear();
    }
    out.expect("drawn")
}

fn boxes(shown: &BorderPreview) -> (f32, Vec<Rect>) {
    drawn(|ui| {
        let out = border_preview(ui, &Look::LIGHT, 172.0, shown);
        (out.response.rect.height(), out.boxes)
    })
}

#[test]
fn joined_paragraphs_are_one_box_and_the_others_stand_apart() {
    let paras = vec![para("One", true), para("Two", false), para("Three", false)];
    let (_, b) = boxes(&BorderPreview { paras, more: 0, page: None });
    assert_eq!(b.len(), 2);
    assert!(b[0].height() > 1.5 * b[1].height() && b[1].top() > b[0].bottom());
}

#[test]
fn the_paper_keeps_its_height_and_holds_its_boxes() {
    let long = "many words ".repeat(80);
    let full = BorderPreview { paras: vec![para(&long, false), para(&long, false), para(&long, false)], more: 9, page: None };
    let page = BorderPreview { page: Some([line(); 4]), ..BorderPreview::default() };
    for shown in [BorderPreview::default(), full, page] {
        let (height, b) = boxes(&shown);
        assert_eq!(height, 172.0);
        assert!(b.iter().all(|r| r.top() >= 0.0 && r.bottom() <= 172.0 + 8.0), "{b:?}");
    }
}

#[test]
fn the_sides_are_left_out_for_words() {
    let names = |sides| {
        drawn(|ui| border_buttons(ui, &Look::LIGHT, &BorderButtons { none: true, all: false, sides }).1.iter().map(|(n, _)| *n).collect::<Vec<_>>())
    };
    assert_eq!(names(None), ["None", "Box"]);
    assert_eq!(names(Some([false; 4])), ["None", "Box", "Top", "Bottom", "Left", "Right"]);
}
