use super::quick::quick_fix;
use super::*;
use starbase_photo_edit::{BANDS, MixBand, nearest_band};

impl Editor {
    /// Colour: the four colour sliders, then Colour mix (8 swatches, Pick from photo, the chosen
    /// band's Reset and its Hue / Saturation / Brightness).
    pub(super) fn colour_panel(&mut self, ui: &mut Ui) {
        self.group_panel(ui, 1);
        house::gap(ui);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Colour mix").size(house::BODY).color(theme::text()).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let pill = quick_fix("Pick from photo", self.picking).icon(crate::icons::icon_in("colorize", paint::accent()));
                let r = ui.add(pill).on_hover_text("Click the photo to choose the colour range under the pointer (Esc stops)");
                house::target(ui.ctx(), "photo_edit:mix_pick", r.rect);
                if r.clicked() {
                    self.picking = !self.picking;
                }
            });
        });
        ui.add_space(house::XS);
        let items: Vec<starbase_design::ui::Swatch> = BANDS
            .iter()
            .zip(self.edits.mix.0)
            .map(|(b, m)| starbase_design::ui::Swatch {
                colour: starbase_design::ui::data_colour(b.swatch),
                name: b.label.into(),
                changed: !m.is_zero(),
            })
            .collect();
        let out = starbase_design::ui::swatch_row(ui, &starbase_design::ui::Look::DARK, &items, Some(self.mix_band));
        for (b, r) in BANDS.iter().zip(&out.rects) {
            house::target(ui.ctx(), &format!("photo_edit:mix_swatch:{}", b.key), *r);
        }
        if let Some(i) = out.clicked {
            self.mix_band = i;
        }
        let band = &BANDS[self.mix_band];
        let mut reset = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(band.label).size(house::NOTE).color(theme::text()).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = ui.add_enabled(!self.edits.mix.0[self.mix_band].is_zero(), house::link(&format!("Reset {}", band.label)));
                house::target(ui.ctx(), "photo_edit:mix_reset", r.rect);
                reset = r.clicked();
            });
        });
        if reset {
            self.reset_band(self.mix_band);
        }
        let i = self.mix_band;
        #[allow(clippy::type_complexity, reason = "three label/key/field rows")]
        let sliders: [(&str, &str, fn(&mut MixBand) -> &mut i32); 3] = [
            ("Hue", "hue", |b| &mut b.hue),
            ("Saturation", "saturation", |b| &mut b.saturation),
            ("Brightness", "brightness", |b| &mut b.brightness),
        ];
        for (label, key, field) in sliders {
            let mut v = *field(&mut self.edits.mix.0[i]) as f32;
            let (changed, rect) = slider_row(ui, label, &mut v, -100.0, 100.0, (0.0, 1.0), |v| shown(false, v));
            house::target(ui.ctx(), &format!("photo_edit:mix_slider:{key}"), rect);
            if changed {
                *field(&mut self.edits.mix.0[i]) = v.round() as i32;
            }
            ui.add_space(house::XS);
        }
        if self.picking {
            house::note(ui, "Press Esc to stop picking.");
        }
    }

    /// Puts one colour band back (one undo step) and says so with Undo.
    pub fn reset_band(&mut self, i: usize) {
        if self.edits.mix.0[i].is_zero() {
            return;
        }
        self.settle(false);
        self.edits.mix.0[i] = MixBand::default();
        self.settle(false);
        self.message = Some(format!("{} put back to the original.", BANDS[i].label));
        self.undo_link = true;
    }

    /// The colour under (`fx`, `fy`) (fractions of the shown picture) before the Colour mix, so
    /// a pick finds the range the mix will change.
    pub fn colour_at(&self, fx: f32, fy: f32) -> Option<[u8; 3]> {
        let src = self.tiny.as_ref().or(self.coarse.as_ref())?;
        let mut e = self.edits.clone();
        e.mix = Default::default();
        e.filter = None;
        let img = render(src, &e);
        let x = ((fx.clamp(0.0, 1.0) * img.width() as f32) as u32).min(img.width().saturating_sub(1));
        let y = ((fy.clamp(0.0, 1.0) * img.height() as f32) as u32).min(img.height().saturating_sub(1));
        let p = img.get_pixel_checked(x, y)?;
        Some([p[0], p[1], p[2]])
    }

    /// Picks the band under that point and switches picking off.
    pub fn pick_at(&mut self, fx: f32, fy: f32) -> Option<usize> {
        let i = nearest_band(self.colour_at(fx, fy)?);
        self.mix_band = i;
        self.picking = false;
        Some(i)
    }

    /// Picking on the shown picture `r`: a loupe with the band it would pick; a click picks.
    pub(super) fn pick_ui(&mut self, ui: &mut Ui, r: Rect) {
        let resp = ui.interact(r, ui.scope_id().with("mix-pick"), Sense::click());
        let frac = |p: egui::Pos2| ((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
        if let Some(p) = resp.hover_pos() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            let (fx, fy) = frac(p);
            if let Some(c) = self.colour_at(fx, fy) {
                let band = &BANDS[nearest_band(c)];
                let painter = ui.painter();
                painter.circle_filled(p, 18.0, starbase_design::ui::data_colour(c));
                painter.circle_stroke(p, 18.0, Stroke::new(3.0, Color32::WHITE));
                let tip = Rect::from_min_size(p + vec2(28.0, -14.0), vec2(124.0, 50.0));
                painter.rect_filled(tip, 6, starbase_design::ui::scrim());
                painter.text(tip.min + vec2(12.0, 8.0), egui::Align2::LEFT_TOP, band.label, egui::FontId::proportional(house::NOTE), Color32::WHITE);
                painter.text(
                    tip.min + vec2(12.0, 28.0),
                    egui::Align2::LEFT_TOP,
                    "Click to pick",
                    egui::FontId::proportional(house::NOTE),
                    Color32::WHITE,
                );
            }
        }
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            let (fx, fy) = frac(p);
            self.pick_at(fx, fy);
        }
    }
}
