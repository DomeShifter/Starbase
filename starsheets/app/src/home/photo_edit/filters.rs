use super::*;

impl Editor {
    pub(super) fn filters_panel(&mut self, ui: &mut Ui) {
        let current = self.edits.filter.map(|f| name_of(f.name));
        let side = ((ui.available_width() - 2.0 * house::S) / 3.0).floor();
        let mut picked: Option<Option<&str>> = None;
        let mut row = |ui: &mut Ui, items: &[(Option<&'static str>, &'static str, Option<usize>)]| {
            ui.horizontal(|ui| {
                for (name, label, tex) in items {
                    let on = current.as_deref() == *name;
                    ui.vertical(|ui| {
                        ui.set_width(side);
                        let (r, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click());
                        let p = ui.painter();
                        let t = match tex {
                            Some(i) => self.filter_tex.get(*i),
                            None => self.original.as_ref(),
                        };
                        p.rect_filled(r, 8, theme::menu_hover());
                        if let Some(t) = t {
                            let [w, h] = t.size();
                            p.image(t.id(), r, super::super::photos::cover_uv(w as f32, h as f32), Color32::WHITE);
                        }
                        if on {
                            p.rect_stroke(r, 8, Stroke::new(3.0, paint::accent()), egui::StrokeKind::Inside);
                        } else if resp.hovered() {
                            p.rect_stroke(r, 8, Stroke::new(1.0, theme::edge()), egui::StrokeKind::Inside);
                        }
                        let resp = resp.on_hover_text(*label);
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, *label));
                        let colour = if on { paint::accent() } else { theme::text() };
                        let (cap, _) = ui.allocate_exact_size(vec2(side, 18.0), Sense::hover());
                        ui.painter().text(cap.left_center(), egui::Align2::LEFT_CENTER, *label, egui::FontId::proportional(house::NOTE), colour);
                        if resp.clicked() {
                            picked = Some(*name);
                        }
                    });
                }
            });
        };
        let mut all: Vec<(Option<&'static str>, &'static str, Option<usize>)> = vec![(None, "None", None)];
        all.extend(FILTERS.iter().enumerate().map(|(i, (n, l))| (Some(*n), *l, Some(i))));
        for chunk in all.chunks(3) {
            row(ui, chunk);
        }
        if let Some(p) = picked {
            let amount = self.edits.filter.map_or(1.0, |f| f.amount);
            self.edits.filter = p.and_then(filter_from).map(|name| Filter { name, amount });
        }
        if let Some(f) = &mut self.edits.filter {
            house::gap(ui);
            let mut a = f.amount * 100.0;
            if slider_row(ui, "Strength", &mut a, 0.0, 100.0, (100.0, 1.0), |v| format!("{}", v.round() as i32)).0 {
                f.amount = (a / 100.0).clamp(0.0, 1.0);
            }
        }
    }

    /// The filter tiles, made again only when the other edits change.
    pub(super) fn update_filter_tiles(&mut self, ctx: &egui::Context) {
        let Some(tiny) = &self.tiny else { return };
        let mut base = uncropped(&self.edits);
        base.filter = None;
        base.crop = self.edits.crop;
        if self.filter_for.as_ref() == Some(&base) && self.filter_tex.len() == FILTERS.len() {
            return;
        }
        let imgs: Vec<egui::ColorImage> = FILTERS
            .iter()
            .map(|(name, _)| {
                let mut e = base.clone();
                e.filter = filter_from(name).map(|name| Filter { name, amount: 1.0 });
                to_color_image(&render(tiny, &e))
            })
            .collect();
        if self.filter_tex.len() == imgs.len() {
            for (t, img) in self.filter_tex.iter_mut().zip(imgs) {
                t.set(img, egui::TextureOptions::LINEAR);
            }
        } else {
            self.filter_tex = imgs
                .into_iter()
                .enumerate()
                .map(|(i, img)| ctx.load_texture(format!("photo-edit-filter-{i}"), img, egui::TextureOptions::LINEAR))
                .collect();
        }
        self.uploads += FILTERS.len() as u64;
        self.filter_for = Some(base);
    }
}

/// A filter from its contract name ("bw", "sepia", …).
pub(super) fn filter_from(name: &str) -> Option<FilterName> {
    serde_json::from_value(json!(name)).ok()
}
