//! The small map (card 98, design v2-8): when a picture is shown larger than its area (the photo
//! editor at 100 %), a small copy of the whole picture sits in the corner with a rectangle round the
//! part you can see. Click or drag on it to move the view there. Colours, corners and spacing come
//! from the design tokens, so every app that zooms a picture shows the same map.

use egui::{Id, Rect, Sense, Stroke, TextureId, Ui, Vec2, pos2, vec2};

use super::Look;
use crate::current::{radius, space};

/// The map's width; its height follows the picture's shape within [`MINI_MAP_MIN_H`]..[`MINI_MAP_MAX_H`].
pub const MINI_MAP_WIDTH: f32 = 128.0;
pub const MINI_MAP_MIN_H: f32 = 24.0;
pub const MINI_MAP_MAX_H: f32 = 96.0;

/// The map's size for a picture `w` x `h` pixels.
pub fn mini_map_size((w, h): (u32, u32)) -> Vec2 {
    let hh = (MINI_MAP_WIDTH * h as f32 / w.max(1) as f32).clamp(MINI_MAP_MIN_H, MINI_MAP_MAX_H);
    vec2(MINI_MAP_WIDTH, hh)
}

/// What the map did this frame.
pub struct MiniMapOut {
    /// Where the map was drawn (the picture part, without the frame).
    pub rect: Rect,
    /// The rectangle drawn round the visible part, in screen points.
    pub view_rect: Rect,
    /// Clicked or dragged: the picture point (in picture pixels) the view should now be centred on.
    pub centre_on: Option<Vec2>,
}

/// Draws the small map with its bottom-right corner at `bottom_right`. `picture` is a texture of the
/// whole picture (any size), `pixels` the picture's real size, `view` the visible part in picture
/// pixels.
pub fn mini_map(ui: &mut Ui, look: &Look, id: Id, bottom_right: egui::Pos2, picture: TextureId, pixels: (u32, u32), view: Rect) -> MiniMapOut {
    let size = mini_map_size(pixels);
    let rect = Rect::from_min_size(bottom_right - size, size);
    let p = ui.painter();
    p.rect(rect.expand(space::XS), radius::PANEL, look.card, Stroke::new(1.0, look.edge), egui::StrokeKind::Outside);
    p.image(picture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
    let k = vec2(size.x / pixels.0.max(1) as f32, size.y / pixels.1.max(1) as f32);
    let view_rect = Rect::from_min_size(rect.min + view.min.to_vec2() * k, view.size() * k).intersect(rect);
    p.rect_stroke(view_rect, 0, Stroke::new(1.5, look.text), egui::StrokeKind::Inside);
    let r = ui.interact(rect, id, Sense::click_and_drag());
    let centre_on = r.interact_pointer_pos().filter(|_| r.clicked() || r.dragged()).map(|at| (at - rect.min) / k);
    MiniMapOut { rect, view_rect, centre_on }
}
