//! A square tone-curve box: faint grid and histogram, the straight line dashed, the curve through
//! its points. Click the line to add a point, drag a point to move it, double-click a point (not
//! an end) to remove it. The photo editor's Light › Curve is the first user.
//!
//! Points are (in, out) pairs, 0..=255 each, sorted by `in`; the first and last are the ends of
//! the line. The caller passes the function that draws the line through them (so the box shows
//! exactly what the picture gets).

use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use super::Look;

/// How near (px) the pointer must be to a point to grab it, or to the line to add one.
const GRAB: f32 = 10.0;
/// Point radius.
const DOT: f32 = 5.5;

pub struct CurveBoxOut {
    /// The box.
    pub rect: Rect,
    /// The points changed this frame (added, moved or removed).
    pub changed: bool,
    /// A drag is going on (the caller settles its undo step when this ends).
    pub dragging: bool,
    /// Each point's on-screen spot, in point order (for tests and the test hook).
    pub spots: Vec<Pos2>,
}

/// Draws the box `side` px square and handles the pointer. `pts` must hold at least the two ends;
/// `chosen` is the selected point (filled with the accent colour, shown in the caller's readout).
/// `max` caps the number of points. `hist` (256 counts) is drawn faintly behind the line.
#[allow(clippy::too_many_arguments, reason = "one call site per box; a struct adds nothing")]
pub fn curve_box(
    ui: &mut Ui,
    look: &Look,
    side: f32,
    pts: &mut Vec<[u8; 2]>,
    chosen: &mut Option<usize>,
    max: usize,
    line: Color32,
    hist: Option<&[u32; 256]>,
    eval: impl Fn(&[[u8; 2]], f32) -> f32,
) -> CurveBoxOut {
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click_and_drag());
    let to_screen = |p: [f32; 2]| pos2(rect.left() + rect.width() * p[0] / 255.0, rect.bottom() - rect.height() * p[1] / 255.0);
    let to_value = |p: Pos2| {
        let x = ((p.x - rect.left()) / rect.width() * 255.0).round().clamp(0.0, 255.0);
        let y = ((rect.bottom() - p.y) / rect.height() * 255.0).round().clamp(0.0, 255.0);
        (x, y)
    };
    let drag_id = resp.id.with("drag");
    let mut changed = false;
    let spot = |pts: &[[u8; 2]], i: usize| to_screen([pts[i][0] as f32, pts[i][1] as f32]);
    let nearest = |pts: &[[u8; 2]], p: Pos2| {
        (0..pts.len()).map(|i| (i, spot(pts, i).distance(p))).filter(|(_, d)| *d <= GRAB).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    };

    if resp.double_clicked()
        && let Some(p) = resp.interact_pointer_pos()
        && let Some(i) = nearest(pts, p)
        && i > 0
        && i + 1 < pts.len()
    {
        pts.remove(i);
        *chosen = None;
        changed = true;
    } else if (resp.drag_started() || resp.clicked())
        // Where the button went down, not where the pointer is now: a drag only starts once the
        // pointer has moved a few pixels, and by then a quick drag is already off the point.
        && let Some(p) = ui.input(|i| i.pointer.press_origin()).or_else(|| resp.interact_pointer_pos())
    {
        if let Some(i) = nearest(pts, p) {
            *chosen = Some(i);
        } else {
            let (x, _) = to_value(p);
            let on_line = to_screen([x, eval(pts, x / 255.0) * 255.0]).y;
            let free = !pts.iter().any(|q| q[0] as f32 == x);
            if (on_line - p.y).abs() <= GRAB && pts.len() < max && free {
                let at = pts.iter().position(|q| q[0] as f32 > x).unwrap_or(pts.len());
                pts.insert(at, [x as u8, (eval(pts, x / 255.0) * 255.0).round() as u8]);
                *chosen = Some(at);
                changed = true;
            } else {
                *chosen = None;
            }
        }
        if resp.drag_started() {
            ui.data_mut(|d| d.insert_temp(drag_id, *chosen));
        }
    }
    let held: Option<usize> = if resp.dragged() { ui.data(|d| d.get_temp::<Option<usize>>(drag_id)).flatten() } else { None };
    if let Some(i) = held.filter(|&i| i < pts.len())
        && let Some(p) = resp.interact_pointer_pos()
    {
        let (x, y) = to_value(p);
        let lo = if i == 0 { 0.0 } else { pts[i - 1][0] as f32 + 1.0 };
        let hi = if i + 1 == pts.len() { 255.0 } else { pts[i + 1][0] as f32 - 1.0 };
        let new = [x.clamp(lo, hi.max(lo)) as u8, y as u8];
        if pts[i] != new {
            pts[i] = new;
            changed = true;
        }
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<Option<usize>>(drag_id));
    }

    // Drawing.
    let painter = ui.painter_at(rect.expand(DOT + 1.0));
    painter.rect_filled(rect, 4.0, look.card);
    let grid = Stroke::new(1.0, look.edge.gamma_multiply(0.5));
    for k in 1..4 {
        let f = k as f32 / 4.0;
        painter.vline(rect.left() + rect.width() * f, rect.y_range(), grid);
        painter.hline(rect.x_range(), rect.top() + rect.height() * f, grid);
    }
    if let Some(h) = hist {
        let top = h.iter().copied().max().unwrap_or(1).max(1) as f32;
        let w = rect.width() / 256.0;
        for (i, &n) in h.iter().enumerate() {
            let tall = rect.height() * 0.45 * (n as f32 / top).sqrt();
            let x = rect.left() + w * (i as f32 + 0.5);
            painter.line_segment([pos2(x, rect.bottom()), pos2(x, rect.bottom() - tall)], Stroke::new(w + 0.5, look.dim.gamma_multiply(0.25)));
        }
    }
    let diag = egui::Shape::dashed_line(&[rect.left_bottom(), rect.right_top()], Stroke::new(1.0, look.dim.gamma_multiply(0.6)), 4.0, 4.0);
    painter.extend(diag);
    let curve: Vec<Pos2> = (0..=128)
        .map(|k| {
            let x = k as f32 / 128.0;
            to_screen([x * 255.0, eval(pts, x) * 255.0])
        })
        .collect();
    painter.add(egui::Shape::line(curve, Stroke::new(2.0, line)));
    let spots: Vec<Pos2> = (0..pts.len()).map(|i| spot(pts, i)).collect();
    for (i, s) in spots.iter().enumerate() {
        let fill = if *chosen == Some(i) { look.accent } else { look.card };
        painter.circle(*s, DOT, fill, Stroke::new(1.5, look.text));
    }
    if resp.hovered() {
        let near = resp.hover_pos().is_some_and(|p| nearest(pts, p).is_some());
        ui.ctx().set_cursor_icon(if near || held.is_some() { egui::CursorIcon::Grab } else { egui::CursorIcon::Crosshair });
    }
    CurveBoxOut { rect, changed, dragging: resp.dragged(), spots }
}
