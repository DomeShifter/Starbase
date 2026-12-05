use super::*;

impl Editor {
    /// Quick fix: Auto fix (one click, then fine-tune in Light and Colour) and Fix red eyes.
    pub(super) fn quick_panel(&mut self, ui: &mut Ui) {
        house::note(ui, "One click, then fine-tune in Light and Colour. Undo takes it back.");
        ui.add_space(house::S);
        let w = ui.available_width();
        let auto =
            ui.add_sized([w, 36.0], quick_fix("Auto fix", false)).on_hover_text("Set brightness, contrast and colour balance from the picture");
        self.hits[0] = Some(auto.rect);
        house::target(ui.ctx(), "photo_edit:auto", auto.rect);
        if auto.clicked() {
            self.auto();
        }
        house::gap(ui);
        ui.separator();
        house::gap(ui);
        heading(ui, "Red eye");
        let possible = self.red_eye_possible();
        let red = ui.add_sized([w, 36.0], quick_fix("Fix red eyes", self.red_eye_on && possible));
        let (clicked, rect) = (red.clicked(), red.rect);
        self.hits[1] = Some(rect);
        house::target(ui.ctx(), "photo_edit:red_eye", rect);
        if clicked && possible {
            self.red_eye_on = !self.red_eye_on;
        }
        if !possible {
            house::note(ui, "Red eye works on the picture before it is turned or cropped: reset those first.");
        } else if self.red_eye_on {
            house::note(ui, "Then click each eye, or drag a circle around it. Undo takes it back.");
        }
    }

    /// Click an eye (or drag out a circle) to take the red out; `r` is the whole picture.
    pub(super) fn red_eye_ui(&mut self, ui: &mut Ui, r: Rect) {
        let resp = ui.interact(r, ui.scope_id().with("red-eye"), Sense::click_and_drag());
        let side = r.width().min(r.height()).max(1.0);
        let to_frac = |p: egui::Pos2| ((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
        let origin = ui.input(|i| i.pointer.press_origin());
        if let (true, Some(o), Some(now)) = (resp.dragged(), origin, resp.interact_pointer_pos()) {
            ui.painter().circle_stroke(o, o.distance(now).max(2.0), Stroke::new(1.5, Color32::WHITE));
        }
        if resp.drag_stopped() {
            if let (Some(o), Some(now)) = (origin, resp.interact_pointer_pos()) {
                let (x, y) = to_frac(o);
                self.add_red_eye(x, y, (o.distance(now) / side).max(0.01));
            }
        } else if resp.clicked()
            && let Some(now) = resp.interact_pointer_pos()
        {
            let (x, y) = to_frac(now);
            self.add_red_eye(x, y, 0.03);
        }
    }
}

/// A pill-shaped choice (aspect presets, Red eye): the shared quiet button, lit when `on`.
/// A Quick fixes button: the house outlined pill in the editor's accent, filled while it is on.
pub(super) fn quick_fix(label: &str, on: bool) -> starbase_design::ui::Pill {
    let pill = house::secondary_in(label, paint::accent());
    if on { pill.fill(paint::accent().gamma_multiply(0.25)) } else { pill }
}
