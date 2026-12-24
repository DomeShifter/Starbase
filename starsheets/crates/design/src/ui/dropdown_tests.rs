//! Card 589: the drop-down button's inner space is measured from what it really paints.

use super::*;
use egui::Shape;

/// What one button painted: its rect, the word's left and right, the triangle's box, its fill.
struct Seen {
    rect: Rect,
    word: Option<(f32, f32, f32)>,
    tri: Option<(Rect, Color32)>,
}

fn walk(s: &Shape, text: &mut Vec<(Pos2, f32, f32)>, tri: &mut Vec<(Rect, Color32)>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|x| walk(x, text, tri)),
        Shape::Text(t) => text.push((t.pos, t.galley.rect.width(), t.galley.rect.height())),
        Shape::Path(p) if p.closed => tri.push((Rect::from_points(&p.points), p.fill)),
        _ => {}
    }
}

fn seen(build: impl Fn() -> Dropdown, enabled: bool) -> Seen {
    let ctx = egui::Context::default();
    let raw = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 100.0))), ..Default::default() };
    let rect = std::cell::Cell::new(Rect::NOTHING);
    let mut out = egui::FullOutput::default();
    for _ in 0..2 {
        out = ctx.run_ui(raw(), |ui| {
            ui.add_space(10.0);
            ui.add_enabled_ui(enabled, |ui| rect.set(ui.add(build()).rect));
        });
        out.textures_delta.clear();
    }
    let (mut words, mut tris) = (Vec::new(), Vec::new());
    for c in &out.shapes {
        walk(&c.shape, &mut words, &mut tris);
    }
    assert!(tris.len() <= 1, "one arrow at most, got {}", tris.len());
    Seen { rect: rect.get(), word: words.last().map(|(p, w, h)| (p.x, p.x + w, p.y + h / 2.0)), tri: tris.first().copied() }
}

fn word_dropdown<'a>(look: &'a Look, label: &'static str, icon: bool) -> impl Fn() -> Dropdown + 'a {
    move || dropdown_button(look, icon.then(|| Image::new("bytes://card589.png")), label)
}

const TOL: f32 = 0.6;

#[test]
fn space_is_even_and_the_arrow_is_close_to_the_word() {
    for look in [Look::LIGHT, Look::DARK] {
        for label in ["Editing", "Suggesting", "Viewing", "Commenting"] {
            let s = seen(word_dropdown(&look, label, false), true);
            let (left, right, mid) = s.word.expect("the word is painted");
            let (tri, fill) = s.tri.expect("the arrow is painted");
            assert!((left - s.rect.left() - PAD).abs() < TOL, "{label}: space left of the word {} (want {PAD})", left - s.rect.left());
            assert!((tri.left() - right - GAP).abs() < TOL, "{label}: word to arrow {} (want {GAP})", tri.left() - right);
            assert!((s.rect.right() - tri.right() - PAD).abs() < TOL, "{label}: arrow to the edge {} (want {PAD})", s.rect.right() - tri.right());
            assert!((tri.center().y - s.rect.center().y).abs() < 1.0, "{label}: arrow is in the vertical middle");
            assert!((mid - s.rect.center().y).abs() < 1.0, "{label}: word is in the vertical middle");
            assert_eq!(fill, look.text, "{label}: the arrow takes the Look's text colour");
        }
    }
}

#[test]
fn with_an_icon_the_word_follows_it_by_the_usual_gap() {
    let look = Look::LIGHT;
    let s = seen(word_dropdown(&look, "Editing", true), true);
    let (left, _, _) = s.word.expect("word");
    // A Material icon fills 20 of its 24 units.
    let want = PAD + super::super::ICON_SIZE * 20.0 / 24.0 + GAP;
    assert!((left - s.rect.left() - want).abs() < TOL, "the word starts {} after the edge (want {want})", left - s.rect.left());
}

#[test]
fn the_button_is_as_wide_as_its_word() {
    let look = Look::LIGHT;
    let wide = seen(move || Dropdown::outlined(&look, "Editing"), true).rect.width();
    let narrow = seen(move || Dropdown::outlined(&look, "Viewing"), true).rect.width();
    assert!(wide != narrow, "the button is as wide as its word, nothing is stretched");
}

#[test]
fn the_arrow_is_the_toolbars_triangle() {
    let s = seen(word_dropdown(&Look::LIGHT, "Editing", false), true);
    let (tri, _) = s.tri.unwrap();
    assert!((tri.width() - 20.0 * 400.0 / 960.0).abs() < 0.01, "width {}", tri.width());
    assert!((tri.height() - 20.0 * 200.0 / 960.0).abs() < 0.01, "height {}", tri.height());
}

#[test]
fn a_fixed_width_box_has_the_arrow_at_its_right_edge_and_cuts_a_long_word() {
    let look = Look::LIGHT;
    let s = seen(move || Dropdown::field(&look, "A very long font name that cannot fit", 120.0), true);
    let (tri, _) = s.tri.unwrap();
    let (_, right, _) = s.word.unwrap();
    assert!((s.rect.width() - 120.0).abs() < 0.01);
    assert!((s.rect.right() - tri.right() - PAD).abs() < TOL, "arrow {} from the edge", s.rect.right() - tri.right());
    assert!(right <= tri.left(), "the word stops before the arrow");
}

#[test]
fn a_button_that_is_off_keeps_its_arrow_in_a_grey() {
    let look = Look::LIGHT;
    let on = seen(word_dropdown(&look, "Viewing", false), true);
    let off = seen(word_dropdown(&look, "Viewing", false), false);
    assert!(off.tri.is_some(), "still has its arrow");
    assert_ne!(on.tri.unwrap().1, off.tri.unwrap().1, "greyed");
    assert_eq!(on.rect.width(), off.rect.width());
}

#[test]
fn an_arrow_only_button_centres_the_arrow() {
    let look = Look::LIGHT;
    let s = seen(move || Dropdown::quiet(&look, "").name("Font sizes"), true);
    let (tri, _) = s.tri.unwrap();
    assert!((tri.center().x - s.rect.center().x).abs() < 0.01);
    assert!(s.word.is_none());
}

#[test]
fn width_with_is_the_width_the_button_has_with_that_word() {
    let look = Look::LIGHT;
    for word in ["Editing", "Suggesting", "Viewing"] {
        let real = seen(move || Dropdown::outlined(&look, word), true).rect.width();
        let ctx = egui::Context::default();
        let said = std::cell::Cell::new(0.0);
        let raw = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 100.0))), ..Default::default() };
        for _ in 0..2 {
            let mut out = ctx.run_ui(raw(), |ui| said.set(Dropdown::outlined(&look, "x").width_with(ui, word)));
            out.textures_delta.clear();
        }
        assert!((real - said.get()).abs() < TOL, "{word}: drawn {real}, said {}", said.get());
    }
}

/// Card 578: a hand is for links only; a drop-down button keeps the arrow.
#[test]
fn the_button_gives_no_hand_pointer() {
    let look = Look::LIGHT;
    let ctx = egui::Context::default();
    let raw = |ev: Vec<egui::Event>| egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 100.0))),
        events: ev,
        ..Default::default()
    };
    let go = |ev| {
        let mut out = ctx.run_ui(raw(ev), |ui| drop(ui.add(Dropdown::outlined(&look, "Editing"))));
        out.textures_delta.clear();
        out
    };
    go(vec![]);
    go(vec![egui::Event::PointerMoved(pos2(30.0, 20.0))]);
    let out = go(vec![]);
    assert_ne!(out.platform_output.cursor_icon, egui::CursorIcon::PointingHand);
}
