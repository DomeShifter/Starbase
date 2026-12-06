use super::*;

impl Editor {
    /// Light (with the histogram on top) or Colour: the group's sliders, as before.
    pub(super) fn group_panel(&mut self, ui: &mut Ui, g: usize) {
        if g == 0 {
            self.histogram_chart(ui);
            self.light_mode_switch(ui);
            if self.light_curve {
                self.curve_panel(ui);
                return;
            }
        }
        // Colour holds the mix under its sliders: rows sit closer so it fits without a scroll.
        let between = if g == 1 { 0.0 } else { house::XS };
        for k in knobs().iter().filter(|k| GROUPS[g].2.contains(&k.key)) {
            let mut v = (k.get)(&self.edits);
            let exposure = k.key == "exposure";
            let fmt = move |v: f32| shown(exposure, v);
            let step = if exposure { 0.05 } else { 1.0 };
            let (changed, rect) = slider_row(ui, k.label, &mut v, k.min, k.max, (0.0, step), fmt);
            house::target(ui.ctx(), &format!("photo_edit:slider:{}", k.key), rect);
            if changed {
                (k.set)(&mut self.edits, v);
            }
            ui.add_space(between);
        }
    }

    /// A small chart of the preview's tones: luminance filled, red, green and blue as lines.
    pub(super) fn histogram_chart(&self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
        house::target(ui.ctx(), "photo_edit:histogram", rect);
        let p = ui.painter();
        p.rect_filled(rect, 4.0, theme::menu_hover());
        if let Some(h) = &self.hist {
            let top = h.iter().flatten().copied().max().unwrap_or(1).max(1) as f32;
            let at = |i: usize, v: u32| {
                pos2(rect.left() + rect.width() * (i as f32 + 0.5) / 256.0, rect.bottom() - 2.0 - (rect.height() - 4.0) * (v as f32 / top).sqrt())
            };
            for (i, &n) in h[0].iter().enumerate() {
                p.line_segment(
                    [pos2(at(i, 0).x, rect.bottom() - 2.0), at(i, n)],
                    Stroke::new(rect.width() / 256.0, theme::text_dim().gamma_multiply(0.6)),
                );
            }
            // The red/green/blue lines name the channels, so they are fixed colours on purpose.
            for (c, col) in [(1, Color32::from_rgb(230, 90, 90)), (2, Color32::from_rgb(90, 200, 110)), (3, Color32::from_rgb(100, 140, 240))] {
                let line: Vec<egui::Pos2> = (0..256).map(|i| at(i, h[c][i])).collect();
                p.add(egui::Shape::line(line, Stroke::new(1.0, col.gamma_multiply(0.8))));
            }
        }
        ui.add_space(house::XS);
    }
}

/// Counts of the pixels per value (luminance, red, green, blue) on a fixed stride, so a big
/// picture costs little.
pub(super) fn histogram(img: &RgbaImage) -> Box<[[u32; 256]; 4]> {
    let mut h = Box::new([[0u32; 256]; 4]);
    let step = (img.width() as usize * img.height() as usize / 100_000).max(1);
    for p in img.pixels().step_by(step) {
        let l = 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        h[0][l.round().clamp(0.0, 255.0) as usize] += 1;
        for c in 0..3 {
            h[c + 1][p[c] as usize] += 1;
        }
    }
    h
}

/// Mean value of one histogram channel.
pub(super) fn hist_mean(h: &[u32; 256]) -> f64 {
    let n: u64 = h.iter().map(|&c| c as u64).sum();
    if n == 0 { 0.0 } else { h.iter().enumerate().map(|(i, &c)| i as u64 * c as u64).sum::<u64>() as f64 / n as f64 }
}

/// What an Adjust slider shows: every one on the same -100..+100 scale. Brightness is stored in
/// stops (-5..+5), so it is shown times 20.
pub(super) fn shown(exposure: bool, v: f32) -> String {
    let v = if exposure { v * 20.0 } else { v };
    match v.round() as i32 {
        0 => "0".to_string(),
        n => format!("{n:+}"),
    }
}
