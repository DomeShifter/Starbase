//! A picture that stands for several identical files, drawn as a stack (card 319, design v2 B1):
//! the copies lie behind the top picture at full size, turned -6° and +5° and moved 7 px, with a
//! light paper border and a shadow; the top picture gets a 3 px light border and an
//! "N identical files" pill. Shared by Photos' Look-alikes and Exact copies tiles.
use egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

/// The room a stack needs around its picture so the turned copies are not clipped (10–14 px).
pub const PAD: f32 = 12.0;
const PAPER: Color32 = Color32::from_rgb(0xC4, 0xC7, 0xCC);
const TOP_EDGE: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xED);

/// "1 identical file" is never shown: a single file is not a stack.
pub fn pill_text(files: u64) -> Option<String> {
    (files > 1).then(|| format!("{} identical files", crate::ui::thousands(files)))
}

fn turned(r: Rect, deg: f32, shift: Vec2) -> Vec<Pos2> {
    let (s, c) = deg.to_radians().sin_cos();
    let m = r.center() + shift;
    let h = r.size() / 2.0;
    [vec2(-h.x, -h.y), vec2(h.x, -h.y), vec2(h.x, h.y), vec2(-h.x, h.y)].iter().map(|v| m + vec2(v.x * c - v.y * s, v.x * s + v.y * c)).collect()
}

/// The copies behind the top picture: how far each is turned (degrees) and moved.
fn behind(files: u64) -> impl Iterator<Item = (f32, Vec2)> {
    [(5.0, vec2(7.0, -3.0)), (-6.0, vec2(-7.0, 2.0))].into_iter().take(files.saturating_sub(1).min(2) as usize)
}

/// Everything [`paint_back`] paints for `pic` (the turned copies, their border and shadow) lies
/// inside this, so a layout can keep text clear of a stack. A single file: `pic` itself.
pub fn back_bounds(pic: Rect, files: u64) -> Rect {
    let mut all = pic;
    for (deg, shift) in behind(files) {
        for p in turned(pic, deg, shift).into_iter().chain(turned(pic, deg, shift + vec2(0.0, 3.0))) {
            all.extend_with(p);
        }
    }
    if all == pic { pic } else { all.expand(1.0) }
}

/// Draws the copies behind `pic` (call BEFORE painting the picture). `files` counts every file
/// of the stack, the top one included; 1 file draws nothing. At most two copies show.
pub fn paint_back(painter: &egui::Painter, pic: Rect, files: u64) {
    for (deg, shift) in behind(files) {
        let shadow: Vec<Pos2> = turned(pic, deg, shift + vec2(0.0, 3.0));
        painter.add(Shape::convex_polygon(shadow, Color32::from_black_alpha(90), Stroke::NONE));
        painter.add(Shape::convex_polygon(turned(pic, deg, shift), Color32::from_gray(0x5A), Stroke::new(2.0, PAPER)));
    }
}

/// The top picture's border and the pill (call AFTER painting the picture). Returns the pill's
/// rect, `None` for a single file.
pub fn paint_front(ui: &egui::Ui, painter: &egui::Painter, pic: Rect, files: u64) -> Option<Rect> {
    let text = pill_text(files)?;
    painter.rect_stroke(pic, 3, Stroke::new(3.0, TOP_EDGE), egui::StrokeKind::Outside);
    let font = egui::FontId::proportional(crate::ui::text::NOTE);
    let galley = painter.layout_no_wrap(text.clone(), font, Color32::WHITE);
    let size = galley.size() + vec2(16.0, 6.0);
    let at = Rect::from_min_size(pos2(pic.right() - size.x - 6.0, pic.bottom() - size.y - 6.0), size);
    painter.rect_filled(at, 11, Color32::from_black_alpha(200));
    painter.galley(at.min + vec2(8.0, 3.0), galley, Color32::WHITE);
    // Named, so a reader (and a test) finds it: "3 identical files".
    ui.interact(at, ui.scope_id().with(("stack-pill", pic.min.x as i32, pic.min.y as i32)), egui::Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
    Some(at)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_single_file_is_not_a_stack() {
        assert_eq!(super::pill_text(1), None);
        assert_eq!(super::pill_text(3).as_deref(), Some("3 identical files"));
        assert_eq!(super::pill_text(2400).as_deref(), Some("2,400 identical files"));
    }
}
