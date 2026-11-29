//! The picture above Drive's sound player (card #74). The browser's `<audio>` element is only a
//! row of controls; the room above it used to stay empty (a black bar). When the file has no
//! album art, this draws a Starbase panel there instead: a soft gradient in the house blue and
//! green, a music note, and sound bars that move while the sound plays and rest while it's paused.
//! The panel's place depends only on the preview area, so nothing jumps between files or states.
//! Test hook: target `audio_face`, and `audio` in the preview's test state.

use egui::epaint::Mesh;
use egui::{Color32, Rect, Shape, pos2, vec2};

use crate::house;

/// The browser's audio controls, in egui points (Chromium draws them 54 px tall).
pub(super) const CONTROLS_H: f32 = 54.0;
/// The widest the panel and the controls get.
const MAX_W: f32 = 480.0;
/// How many sound bars.
pub(super) const BARS: usize = 5;
/// The bars' heights while paused (a fraction of the tallest), a still "sound" shape.
const RESTING: [f32; BARS] = [0.4, 0.7, 1.0, 0.6, 0.35];

/// What fills the room above the controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    /// The file's own album art.
    Art,
    /// The Starbase "a sound is playing" panel.
    Graphic,
}

impl Face {
    pub(super) fn label(self) -> &'static str {
        match self {
            Face::Art => "art",
            Face::Graphic => "graphic",
        }
    }
}

/// The panel when there is no album art; the art itself when there is. Drive does not read album
/// art out of sound files yet, so today every file gets the panel.
pub(super) fn face(has_art: bool) -> Face {
    if has_art { Face::Art } else { Face::Graphic }
}

/// Where the picture and the controls go inside the preview's `area`: one column, at most 480
/// wide, the picture (half as tall as it is wide, or what room is left) above the controls, the
/// pair centred. Depends on nothing else, so the player never moves while it plays.
pub(super) fn layout(area: Rect) -> (Rect, Rect) {
    let w = area.width().min(MAX_W).max(0.0);
    let gap = house::M;
    let pic_h = (w * 0.5).min(area.height() - CONTROLS_H - gap).max(0.0);
    let total = pic_h + if pic_h > 0.0 { gap } else { 0.0 } + CONTROLS_H;
    let top = area.center().y - total / 2.0;
    let left = area.center().x - w / 2.0;
    let pic = Rect::from_min_size(pos2(left, top), vec2(w, pic_h));
    let controls = Rect::from_min_size(pos2(left, top + total - CONTROLS_H), vec2(w, CONTROLS_H));
    (pic, controls)
}

/// The bars' heights (0.2 to 1 of the tallest) at time `t` seconds: each bar bobs at its own
/// speed while playing, and they stand still at [`RESTING`] while paused.
pub(super) fn bar_heights(t: f64, playing: bool) -> [f32; BARS] {
    if !playing {
        return RESTING;
    }
    let mut out = [0.0; BARS];
    for (i, h) in out.iter_mut().enumerate() {
        let speed = 5.0 + 1.7 * i as f64;
        let phase = 1.3 * i as f64;
        let wave = 0.5 + 0.5 * (t * speed + phase).sin() * (0.6 + 0.4 * (t * 1.9 + phase * 0.7).cos());
        *h = (0.2 + 0.8 * wave as f32).clamp(0.2, 1.0);
    }
    out
}

/// `a` moved `k` of the way to `b`.
fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// The panel's two gradient ends and the colour of its marks, for the theme in use.
fn colours(v: &egui::Visuals) -> (Color32, Color32, Color32) {
    let base = v.panel_fill;
    if v.dark_mode {
        (mix(base, house::BLUE, 0.45), mix(base, house::GREEN, 0.35), v.strong_text_color())
    } else {
        (mix(base, house::BLUE, 0.22), mix(base, house::GREEN, 0.2), house::BLUE)
    }
}

/// A rounded rectangle filled with a diagonal gradient from `a` (top left) to `b` (bottom right).
fn gradient_panel(rect: Rect, radius: f32, a: Color32, b: Color32) -> Shape {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0_f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    let span = (rect.width() + rect.height()).max(1.0);
    let at = |p: egui::Pos2| mix(a, b, ((p.x - rect.left()) + (p.y - rect.top())) / span);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), at(rect.center()));
    for (c, start) in corners {
        for s in 0..=8 {
            let ang = (start + 90.0 * s as f32 / 8.0).to_radians();
            let p = c + vec2(ang.cos(), ang.sin()) * r;
            mesh.colored_vertex(p, at(p));
        }
    }
    let n = mesh.vertices.len() as u32;
    for i in 1..n {
        mesh.add_triangle(0, i, if i + 1 < n { i + 1 } else { 1 });
    }
    Shape::mesh(mesh)
}

/// Draws the "a sound is playing" panel in `rect`; asks for the next frame while the bars move.
pub(super) fn draw(ui: &egui::Ui, rect: Rect, playing: bool) {
    if rect.height() < 1.0 {
        return;
    }
    let ctx = ui.ctx();
    house::target(ctx, "audio_face", rect);
    let (a, b, mark) = colours(ui.visuals());
    let painter = ui.painter_at(rect);
    painter.add(gradient_panel(rect, house::PANEL_RADIUS as f32 * 2.0, a, b));
    // The note above the bars, both centred; sized from the panel's height.
    let unit = (rect.height() / 6.0).clamp(8.0, 40.0);
    let note = Rect::from_center_size(pos2(rect.center().x, rect.center().y - unit * 0.9), vec2(unit * 2.0, unit * 2.0));
    if let Some(img) = crate::icons::icon_in("music_note", mark) {
        img.fit_to_exact_size(note.size()).paint_at(ui, note);
    }
    let t = ctx.input(|i| i.time);
    let heights = bar_heights(t, playing);
    let (bw, gap, tall) = (unit * 0.35, unit * 0.3, unit * 1.3);
    let row_w = bw * BARS as f32 + gap * (BARS - 1) as f32;
    let base_y = note.bottom() + unit * 0.4 + tall;
    for (i, h) in heights.iter().enumerate() {
        let x = rect.center().x - row_w / 2.0 + i as f32 * (bw + gap);
        let bar = Rect::from_min_max(pos2(x, base_y - tall * h), pos2(x + bw, base_y));
        painter.rect_filled(bar, (bw / 2.0) as u8, mark.gamma_multiply(0.85));
    }
    if playing {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_art_gets_the_graphic_and_art_keeps_the_art() {
        assert_eq!(face(false), Face::Graphic);
        assert_eq!(face(true), Face::Art);
        assert_eq!(face(false).label(), "graphic");
    }

    #[test]
    fn the_picture_sits_above_the_controls_and_keeps_its_place() {
        let area = Rect::from_min_size(pos2(80.0, 60.0), vec2(1000.0, 700.0));
        let (pic, controls) = layout(area);
        assert_eq!(pic.width(), 480.0);
        assert_eq!(controls.width(), 480.0);
        assert_eq!(controls.height(), CONTROLS_H);
        assert_eq!(pic.height(), 240.0);
        assert!(pic.bottom() < controls.top());
        assert!(area.contains_rect(pic) && area.contains_rect(controls));
        assert!((pic.center().x - area.center().x).abs() < 0.01);
        // A short window: the picture shrinks, the controls stay whole.
        let short = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 120.0));
        let (p2, c2) = layout(short);
        assert_eq!(c2.height(), CONTROLS_H);
        assert!(p2.height() >= 0.0 && p2.bottom() <= c2.top() && short.contains_rect(c2));
    }

    #[test]
    fn bars_move_while_playing_and_rest_while_paused() {
        assert_eq!(bar_heights(0.0, false), bar_heights(12.3, false));
        let (a, b) = (bar_heights(1.0, true), bar_heights(1.2, true));
        assert_ne!(a, b);
        for h in a.iter().chain(b.iter()) {
            assert!((0.2..=1.0).contains(h), "{h}");
        }
    }
}
