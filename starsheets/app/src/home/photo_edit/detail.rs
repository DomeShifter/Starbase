//! The Detail tool (card 98 slice 2): Sharpen with its Radius under it, Noise reduction, Vignette,
//! Grain. The effects themselves are in `starbase-photo-edit` (the same code saves the file). At
//! Fit the panel says plainly that sharpening is only roughly right there and offers 100 %.

use super::*;

/// Detail's sliders, in the panel's order. Radius is indented under Sharpen.
pub(super) fn detail_knobs() -> [Knob; 5] {
    fn i(v: f32, lo: i32, hi: i32) -> i32 {
        (v.round() as i32).clamp(lo, hi)
    }
    [
        Knob { key: "sharpen", label: "Sharpen", min: 0.0, max: 150.0, get: |e| e.sharpen as f32, set: |e, v| e.sharpen = i(v, 0, 150) },
        Knob {
            key: "sharpen_radius",
            label: "Radius",
            min: 0.5,
            max: 3.0,
            get: |e| e.sharpen_radius,
            set: |e, v| e.sharpen_radius = ((v * 10.0).round() / 10.0).clamp(0.5, 3.0),
        },
        Knob { key: "noise", label: "Noise reduction", min: 0.0, max: 100.0, get: |e| e.noise as f32, set: |e, v| e.noise = i(v, 0, 100) },
        Knob { key: "vignette", label: "Vignette", min: -100.0, max: 100.0, get: |e| e.vignette as f32, set: |e, v| e.vignette = i(v, -100, 100) },
        Knob { key: "grain", label: "Grain", min: 0.0, max: 100.0, get: |e| e.grain as f32, set: |e, v| e.grain = i(v, 0, 100) },
    ]
}

/// What a Detail slider shows: the radius in pixels, the rest as whole numbers.
pub(super) fn detail_shown(key: &str, v: f32) -> String {
    if key == "sharpen_radius" { format!("{v:.1} px") } else { format!("{}", v.round() as i32) }
}

impl Editor {
    pub(super) fn detail_panel(&mut self, ui: &mut Ui) {
        let look = starbase_design::ui::Look::DARK;
        if self.zoom100 {
            ui.label(RichText::new("Showing 100 %: what you see is what the saved photo will look like.").size(house::NOTE).color(theme::text_dim()));
        } else {
            let r = egui::Frame::new().fill(theme::menu_hover()).corner_radius(8).inner_margin(house::M).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Shown smaller than full size, so sharpening and noise are only roughly right here.")
                        .size(house::NOTE)
                        .color(theme::text()),
                );
                ui.add_space(house::S);
                let b = ui.add(starbase_design::ui::secondary_button(&look, "View at 100 %"));
                house::target(ui.ctx(), "photo_edit:view_100", b.rect);
                if b.clicked() {
                    self.zoom100 = true;
                }
            });
            house::target(ui.ctx(), "photo_edit:detail_note", r.response.rect);
        }
        ui.add_space(house::S);
        let d = Edits::default();
        for k in detail_knobs() {
            let mut v = (k.get)(&self.edits);
            let key = k.key;
            let indent = key == "sharpen_radius";
            let default = (k.get)(&d);
            let step = if indent { 0.1 } else { 1.0 };
            let (changed, rect) = if indent {
                ui.horizontal(|ui| {
                    ui.add_space(house::L);
                    ui.vertical(|ui| slider_row(ui, k.label, &mut v, k.min, k.max, (default, step), move |v| detail_shown(key, v))).inner
                })
                .inner
            } else {
                slider_row(ui, k.label, &mut v, k.min, k.max, (default, step), move |v| detail_shown(key, v))
            };
            house::target(ui.ctx(), &format!("photo_edit:slider:{key}"), rect);
            if changed {
                (k.set)(&mut self.edits, v);
            }
            ui.add_space(house::XS);
        }
    }
}
