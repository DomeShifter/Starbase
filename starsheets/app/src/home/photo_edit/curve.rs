//! Light › Curve: the All / Red / Green / Blue switch, the shared curve box, the in → out readout,
//! Reset curve and the plain hint (card 97, design v2-2).

use super::*;
use starbase_design::ui as dui;
use starbase_photo_edit::{Channel, MAX_CURVE_POINTS, STRAIGHT};

impl Editor {
    /// The Sliders / Curve switch under Light's histogram (a dot on Curve when it is changed).
    pub(super) fn light_mode_switch(&mut self, ui: &mut Ui) {
        let half = (ui.available_width() / 2.0).floor();
        let dot = (!self.edits.curve.is_identity()).then(paint::accent);
        let (picked, parts) =
            dui::segmented_dots(ui, &dui::Look::DARK, &["Sliders", "Curve"], &[None, dot], usize::from(self.light_curve), &[half, half]);
        for (name, r) in ["sliders", "curve"].iter().zip(&parts) {
            house::target(ui.ctx(), &format!("photo_edit:light_mode:{name}"), r.rect);
        }
        if let Some(i) = picked {
            self.light_curve = i == 1;
            self.curve_point = None;
        }
        ui.add_space(house::S);
    }

    /// The Curve view of Light.
    pub(super) fn curve_panel(&mut self, ui: &mut Ui) {
        let quarter = (ui.available_width() / 4.0).floor();
        let labels: Vec<&str> = Channel::ALL.iter().map(|c| c.label()).collect();
        let dots: Vec<Option<Color32>> = Channel::ALL.iter().map(|c| c.dot().map(dui::data_colour)).collect();
        let chosen = Channel::ALL.iter().position(|c| *c == self.curve_channel).unwrap_or(0);
        let (picked, parts) = dui::segmented_dots(ui, &dui::Look::DARK, &labels, &dots, chosen, &[quarter; 4]);
        for (c, r) in Channel::ALL.iter().zip(&parts) {
            house::target(ui.ctx(), &format!("photo_edit:curve_channel:{}", c.label().to_lowercase()), r.rect);
        }
        if let Some(i) = picked {
            self.curve_channel = Channel::ALL[i];
            self.curve_point = None;
        }
        ui.add_space(house::S);
        // Square, but never taller than what is left of the panel minus the readout and hint, so
        // Light never needs a scroll (1280x720 and 960x640).
        let room = ui.clip_rect().bottom() - ui.cursor().top() - 100.0;
        let side = ui.available_width().min(room).max(160.0);
        let c = self.curve_channel;
        let mut pts = self.edits.curve.shown(c);
        let line = c.dot().map_or(theme::text(), dui::data_colour);
        let hist = self.hist.as_ref().map(|h| &h[0]);
        let out = ui
            .vertical_centered(|ui| {
                dui::curve_box(
                    ui,
                    &dui::Look::DARK,
                    side,
                    &mut pts,
                    &mut self.curve_point,
                    MAX_CURVE_POINTS,
                    line,
                    hist,
                    starbase_photo_edit::curve_eval,
                )
            })
            .inner;
        house::target(ui.ctx(), "photo_edit:curve_box", out.rect);
        if out.changed {
            self.edits.curve.set(c, pts.clone());
        }
        if !out.dragging {
            self.settle(false);
        }
        ui.add_space(house::XS);
        let mut reset = false;
        ui.horizontal(|ui| {
            let read = match self.curve_point.and_then(|i| pts.get(i)) {
                Some(p) => format!("Point: in {} \u{2192} out {}", p[0], p[1]),
                None => "Point: none chosen".to_string(),
            };
            let r = ui.label(RichText::new(read).size(house::NOTE).color(theme::text()));
            house::target(ui.ctx(), "photo_edit:curve_readout", r.rect);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = ui.add_enabled(!self.edits.curve.channel_is_identity(c), house::link("Reset curve"));
                house::target(ui.ctx(), "photo_edit:curve_reset", r.rect);
                reset = r.clicked();
            });
        });
        if reset {
            self.reset_curve();
        }
        ui.label(RichText::new("Click the line to add a point.\nDouble-click a point to remove it.").size(house::NOTE).color(theme::text_dim()));
    }

    /// Puts the shown channel's curve back (one undo step) and says so with Undo.
    pub fn reset_curve(&mut self) {
        let c = self.curve_channel;
        if self.edits.curve.channel_is_identity(c) {
            return;
        }
        self.settle(false);
        self.edits.curve.set(c, STRAIGHT.to_vec());
        self.curve_point = None;
        self.settle(false);
        self.message = Some(match c {
            Channel::All => "Curve put back to the original.".to_string(),
            c => format!("{} curve put back to the original.", c.label()),
        });
        self.undo_link = true;
    }

    /// Test hook: shows the named channel.
    pub fn curve_channel_set(&mut self, name: &str) -> Result<(), String> {
        self.curve_channel = Channel::ALL.into_iter().find(|c| c.label().eq_ignore_ascii_case(name)).ok_or("channel is all, red, green or blue")?;
        self.curve_point = None;
        Ok(())
    }

    /// Test hook: puts a point at (x, y) on the shown channel, moving one already at x (one undo step).
    pub fn curve_put(&mut self, x: u8, y: u8) -> Result<(), String> {
        let c = self.curve_channel;
        let mut pts = self.edits.curve.shown(c);
        let i = match pts.iter().position(|p| p[0] >= x) {
            Some(i) if pts[i][0] == x => {
                pts[i][1] = y;
                i
            }
            Some(i) => {
                pts.insert(i, [x, y]);
                i
            }
            None => {
                pts.push([x, y]);
                pts.len() - 1
            }
        };
        if pts.len() > MAX_CURVE_POINTS {
            return Err(format!("a curve holds at most {MAX_CURVE_POINTS} points"));
        }
        self.edits.curve.set(c, pts);
        self.curve_point = Some(i);
        self.settle(false);
        Ok(())
    }

    /// Test hook: removes point `i` of the shown channel (not an end).
    pub fn curve_remove(&mut self, i: usize) -> Result<(), String> {
        let c = self.curve_channel;
        let mut pts = self.edits.curve.shown(c);
        if i == 0 || i + 1 >= pts.len() {
            return Err("only a point between the two ends can be removed".into());
        }
        pts.remove(i);
        self.edits.curve.set(c, pts);
        self.curve_point = None;
        self.settle(false);
        Ok(())
    }

    /// The curve part of the test-hook snapshot.
    pub(super) fn curve_snapshot(&self) -> Json {
        let c = self.curve_channel;
        json!({
            "mode": if self.light_curve { "curve" } else { "sliders" },
            "channel": c.label().to_lowercase(),
            "points": self.edits.curve.shown(c),
            "selected": self.curve_point,
            "changed": !self.edits.curve.is_identity(),
            "channels": Channel::ALL.iter().filter(|c| !self.edits.curve.channel_is_identity(**c)).map(|c| c.label().to_lowercase()).collect::<Vec<_>>(),
        })
    }
}
