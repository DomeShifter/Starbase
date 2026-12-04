use super::*;

impl Editor {
    /// The crop box over the picture at `r` (the straightened frame): everything else inside
    /// `outer` dimmed, thirds lines, handles to drag.
    pub(super) fn crop_ui(&mut self, ui: &mut Ui, r: Rect, outer: Rect) {
        let c = self.edits.crop;
        let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
        let cr = Rect::from_min_max(at(c.l, c.t), at(c.r, c.b));
        let p = ui.painter();
        let dim = Color32::from_black_alpha(150);
        let o = outer.union(r);
        for d in [
            Rect::from_min_max(o.min, pos2(o.right(), cr.top())),
            Rect::from_min_max(pos2(o.left(), cr.bottom()), o.max),
            Rect::from_min_max(pos2(o.left(), cr.top()), pos2(cr.left(), cr.bottom())),
            Rect::from_min_max(pos2(cr.right(), cr.top()), pos2(o.right(), cr.bottom())),
        ] {
            p.rect_filled(d, 0, dim);
        }
        let thin = Stroke::new(1.0, Color32::from_white_alpha(140));
        for k in [1.0 / 3.0, 2.0 / 3.0] {
            p.vline(cr.left() + cr.width() * k, cr.y_range(), thin);
            p.hline(cr.x_range(), cr.top() + cr.height() * k, thin);
        }
        p.rect_stroke(cr, 0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
        for corner in [cr.left_top(), cr.right_top(), cr.left_bottom(), cr.right_bottom()] {
            let sx = if corner.x == cr.left() { 1.0 } else { -1.0 };
            let sy = if corner.y == cr.top() { 1.0 } else { -1.0 };
            let thick = Stroke::new(4.0, Color32::WHITE);
            p.line_segment([corner, corner + vec2(18.0 * sx, 0.0)], thick);
            p.line_segment([corner, corner + vec2(0.0, 18.0 * sy)], thick);
        }
        let resp = ui.interact(cr.expand(GRAB), egui::Id::unique("photo_edit_crop"), Sense::drag());
        if let Some(pos) = resp.hover_pos().or(resp.interact_pointer_pos()) {
            let g = self.grab.unwrap_or_else(|| grab_at(cr, pos));
            ui.ctx().set_cursor_icon(match g {
                Grab::Move => egui::CursorIcon::Grab,
                Grab::Edges(l, t, rr, b) if (l && t) || (rr && b) => egui::CursorIcon::ResizeNwSe,
                Grab::Edges(l, t, rr, b) if (rr && t) || (l && b) => egui::CursorIcon::ResizeNeSw,
                Grab::Edges(l, _, rr, _) if l || rr => egui::CursorIcon::ResizeHorizontal,
                _ => egui::CursorIcon::ResizeVertical,
            });
        }
        if resp.drag_started()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            self.grab = Some(grab_at(cr, pos));
        }
        if resp.dragged()
            && let Some(g) = self.grab
        {
            let d = resp.drag_delta();
            let (dx, dy) = (d.x / r.width().max(1.0), d.y / r.height().max(1.0));
            self.edits.crop = drag_crop(self.edits.crop, g, dx, dy, self.aspect_ratio(), r.width() / r.height().max(1.0));
        }
        if resp.drag_stopped() {
            self.grab = None;
        }
    }

    /// The strip under the picture in Crop: Rotate left, the straighten ruler, Flip.
    pub(super) fn crop_tools_ui(&mut self, ui: &mut Ui, r: Rect) {
        let mid = r.center().x;
        let ruler_w = (r.width() - 220.0).clamp(120.0, 380.0);
        let ruler = Rect::from_center_size(pos2(mid, r.top() + 46.0), vec2(ruler_w, 28.0));
        let text = format!("Straighten  {:+.1}\u{B0}", self.edits.angle);
        ui.painter().text(pos2(mid, r.top() + 14.0), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(house::NOTE), theme::text_dim());
        let mut angle = self.edits.angle;
        if ruler_ui(ui, ruler, &mut angle) {
            self.edits.angle = angle;
        }
        house::target(ui.ctx(), "photo_edit:ruler", ruler);
        let spot = |x: f32| Rect::from_min_size(pos2(x, r.top() + 30.0), vec2(44.0, 32.0));
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(spot(ruler.left() - 56.0)).layout(Layout::left_to_right(Align::Center)));
        house::form_style(&mut left);
        let rot = bar_icon(&mut left, "rotate_left", "Rotate left (R)", true);
        house::target(left.ctx(), "photo_edit:rotate", rot.rect);
        if rot.clicked() {
            self.rotate();
        }
        let mut right = ui.new_child(egui::UiBuilder::new().max_rect(spot(ruler.right() + 12.0)).layout(Layout::left_to_right(Align::Center)));
        house::form_style(&mut right);
        let flip = bar_icon(&mut right, "flip", "Flip (H)", true);
        house::target(right.ctx(), "photo_edit:flip", flip.rect);
        if flip.clicked() {
            self.flip();
        }
    }

    pub(super) fn crop_panel(&mut self, ui: &mut Ui) {
        heading(ui, "Shape");
        let current = self.edits.aspect.map_or_else(|| "free".to_string(), name_of);
        for (name, label) in ASPECTS {
            let on = current == name;
            let (clicked, rect) = ratio_row(ui, label, on);
            house::target(ui.ctx(), &format!("photo_edit:ratio:{name}"), rect);
            if clicked {
                self.set_aspect(name);
            }
        }
        house::gap(ui);
        heading(ui, "Turn the box");
        let can = self.can_turn();
        ui.add_enabled_ui(can, |ui| {
            // One shared two-part switch across the panel (mockup v2-6), not two chips.
            let half = (ui.available_width() / 2.0).floor();
            let (picked, parts) = house::segmented(ui, &["Wide", "Tall"], usize::from(self.tall), &[half, half]);
            for (name, part) in ["wide", "tall"].iter().zip(&parts) {
                house::target(ui.ctx(), &format!("photo_edit:{name}"), part.rect);
            }
            if let Some(i) = picked {
                self.set_tall(i == 1);
            }
        });
        if !can {
            house::note(ui, "Pick 4:3, 3:2, 16:9 or 4:5 to turn it wide or tall.");
        }
        house::gap(ui);
        house::note(
            ui,
            "Drag the corners or edges of the box on the picture, or drag inside it to move it. The arrow keys nudge the box (Shift for more).",
        );
    }
}

/// One line of the ratio list: the name, a tick when chosen.
pub(super) fn ratio_row(ui: &mut Ui, label: &str, on: bool) -> (bool, Rect) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    if r.hovered() {
        ui.painter().rect_filled(rect, 6, Color32::from_white_alpha(14));
    }
    let ink = if on { paint::accent() } else { theme::text() };
    if on && let Some(tick) = crate::icons::icon("check") {
        let t = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(16.0, 16.0));
        tick.tint(ink).paint_at(ui, t);
    }
    ui.painter().text(pos2(rect.left() + 36.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(house::BODY), ink);
    (r.clicked(), rect)
}

/// The straighten ruler: ticks every degree (longer every five), -45 to +45 across its width. A
/// click or drag puts the angle where the pointer is (to a tenth, sticking at 0); a double click is 0.
pub(super) fn ruler_ui(ui: &mut Ui, r: Rect, angle: &mut f32) -> bool {
    let resp = ui.interact(r, egui::Id::NULL.with("photo_edit_ruler"), Sense::click_and_drag());
    // A press focuses the ruler; then Left / Right step the angle by one degree (Shift = five).
    if resp.is_pointer_button_down_on() || resp.clicked() {
        resp.request_focus();
    }
    resp.widget_info(|| egui::WidgetInfo::slider(true, f64::from(*angle), "Straighten"));
    let (x0, x1) = (r.left() + 8.0, r.right() - 8.0);
    let at = |deg: f32| x0 + (x1 - x0) * ((deg + 45.0) / 90.0);
    let p = ui.painter_at(r.expand(2.0));
    for d in -45..=45 {
        let long = d % 5 == 0;
        let h = if long { 12.0 } else { 6.0 };
        p.vline(
            at(d as f32),
            r.center().y - h / 2.0..=r.center().y + h / 2.0,
            Stroke::new(1.0, Color32::from_white_alpha(if long { 150 } else { 70 })),
        );
    }
    let now = at(*angle);
    p.line_segment([pos2(now, r.top() + 2.0), pos2(now, r.bottom() - 2.0)], Stroke::new(2.0, paint::accent()));
    p.circle_filled(pos2(now, r.top() + 2.0), 3.0, paint::accent());
    let before = *angle;
    if resp.double_clicked() {
        *angle = 0.0;
    } else if (resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let deg = ((pos.x - x0) / (x1 - x0).max(1.0) * 90.0 - 45.0).clamp(-45.0, 45.0);
        let deg = (deg * 10.0).round() / 10.0;
        *angle = if deg.abs() < 0.4 { 0.0 } else { deg };
    }
    if resp.has_focus() {
        // Keep Left / Right for the ruler instead of letting egui move the focus along.
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let step = ui.input_mut(|i| {
            let mut n = 0.0;
            for (mods, k) in [(Modifiers::SHIFT, 5.0), (Modifiers::NONE, 1.0)] {
                if i.consume_key(mods, Key::ArrowRight) {
                    n += k;
                }
                if i.consume_key(mods, Key::ArrowLeft) {
                    n -= k;
                }
            }
            n
        });
        if step != 0.0 {
            *angle = (angle.round() + step).clamp(-45.0, 45.0);
        }
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), 4.0, Stroke::new(1.0, paint::accent()), egui::StrokeKind::Outside);
    }
    *angle != before
}

/// Width and height of the box around a `w` × `h` picture turned by `angle` degrees.
pub(super) fn tilted_size(w: f32, h: f32, angle: f32) -> (f32, f32) {
    let a = angle.to_radians();
    let (s, c) = (a.sin().abs(), a.cos().abs());
    (w * c + h * s, w * s + h * c)
}

/// A `w` × `h` picture turned `angle` degrees clockwise and fitted into `area`: the box around
/// it and its corners (top-left, top-right, bottom-right, bottom-left of the picture).
pub(super) fn tilted_quad(area: Rect, w: f32, h: f32, angle: f32) -> (Rect, [egui::Pos2; 4]) {
    let (bw, bh) = tilted_size(w, h, angle);
    let fit = (area.width() / bw.max(1.0)).min(area.height() / bh.max(1.0));
    let a = angle.to_radians();
    let (s, c) = (a.sin(), a.cos());
    let m = area.center();
    let (hw, hh) = (w * fit / 2.0, h * fit / 2.0);
    let turn = |x: f32, y: f32| pos2(m.x + c * x - s * y, m.y + s * x + c * y);
    let bound = Rect::from_center_size(m, vec2(bw, bh) * fit);
    (bound, [turn(-hw, -hh), turn(hw, -hh), turn(hw, hh), turn(-hw, hh)])
}

/// The largest crop of shape `aspect` (width / height in pixels) around `c`'s middle, inside the
/// picture, whose own shape is `frame` (width / height).
pub(super) fn fit_aspect(c: Crop, aspect: f32, frame: f32) -> Crop {
    // In fractions, a crop w × h has the pixel shape (w / h) · frame.
    let want = aspect / frame.max(1e-6);
    let (cx, cy) = ((c.l + c.r) / 2.0, (c.t + c.b) / 2.0);
    let (mut w, mut h) = (c.r - c.l, c.b - c.t);
    if w / h > want {
        w = h * want;
    } else {
        h = w / want;
    }
    // Never bigger than the picture.
    if w > 1.0 {
        h /= w;
        w = 1.0;
    }
    if h > 1.0 {
        w /= h;
        h = 1.0;
    }
    let l = (cx - w / 2.0).clamp(0.0, 1.0 - w);
    let t = (cy - h / 2.0).clamp(0.0, 1.0 - h);
    Crop { l, t, r: l + w, b: t + h }
}

/// Which part of the crop box `pos` grabs: an edge or corner near the border, else the inside.
pub(super) fn grab_at(cr: Rect, pos: egui::Pos2) -> Grab {
    let l = (pos.x - cr.left()).abs() <= GRAB;
    let r = !l && (pos.x - cr.right()).abs() <= GRAB;
    let t = (pos.y - cr.top()).abs() <= GRAB;
    let b = !t && (pos.y - cr.bottom()).abs() <= GRAB;
    if l || r || t || b { Grab::Edges(l, t, r, b) } else { Grab::Move }
}

/// The crop after dragging `g` by (`dx`, `dy`) (fractions of the picture), keeping `aspect`
/// (pixels) when one is chosen; `frame` is the picture's own width / height.
pub(super) fn drag_crop(c: Crop, g: Grab, dx: f32, dy: f32, aspect: Option<f32>, frame: f32) -> Crop {
    let mut n = c;
    match g {
        Grab::Move => {
            let (w, h) = (c.r - c.l, c.b - c.t);
            n.l = (c.l + dx).clamp(0.0, 1.0 - w);
            n.t = (c.t + dy).clamp(0.0, 1.0 - h);
            n.r = n.l + w;
            n.b = n.t + h;
            return n;
        }
        Grab::Edges(l, t, r, b) => {
            if l {
                n.l = (c.l + dx).clamp(0.0, c.r - MIN_CROP);
            }
            if r {
                n.r = (c.r + dx).clamp(c.l + MIN_CROP, 1.0);
            }
            if t {
                n.t = (c.t + dy).clamp(0.0, c.b - MIN_CROP);
            }
            if b {
                n.b = (c.b + dy).clamp(c.t + MIN_CROP, 1.0);
            }
            let Some(a) = aspect else { return n };
            // Keep the shape: the side dragged leads, the other follows (from the fixed edge).
            let want = a / frame.max(1e-6);
            let (w, h) = (n.r - n.l, n.b - n.t);
            if (l || r) && !(t || b) || ((l || r) && (t || b) && dx.abs() >= dy.abs()) {
                let mut nh = w / want;
                if t {
                    nh = nh.min(n.b);
                    n.t = n.b - nh;
                } else {
                    nh = nh.min(1.0 - n.t);
                    n.b = n.t + nh;
                }
                let nw = nh * want;
                if l { n.l = n.r - nw } else { n.r = n.l + nw }
            } else {
                let mut nw = h * want;
                if l {
                    nw = nw.min(n.r);
                    n.l = n.r - nw;
                } else {
                    nw = nw.min(1.0 - n.l);
                    n.r = n.l + nw;
                }
                let nh = nw / want;
                if t { n.t = n.b - nh } else { n.b = n.t + nh }
            }
        }
    }
    n
}

/// An aspect preset from its contract name ("1:1", "free", …).
pub(super) fn aspect_from(name: &str) -> Option<Aspect> {
    serde_json::from_value(json!(name)).ok()
}
