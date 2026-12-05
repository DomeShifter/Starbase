//! The 100 % view (card 98): real pixels of the full-size photo, drag to pan, a small map of where
//! you are, and the "Fit / 100 %" switch under the picture. Only the part on screen gets Detail
//! (plus a margin of real pixels, so it matches the saved photo exactly).

use egui::{Color32, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use starbase_photo_edit::{Edits, Frame, RgbaImage, detail, detail_margin, render_base};

use super::{Editor, to_color_image};
use crate::house;

/// The small map's width (points) and the switch's part width.
const MAP_W: f32 = 128.0;
const PART_W: f32 = 64.0;

/// `e` without its Detail sliders: the cache key of the whole-photo base render.
pub(super) fn no_detail(e: &Edits) -> Edits {
    let d = Edits::default();
    Edits { sharpen: 0, sharpen_radius: d.sharpen_radius, noise: 0, vignette: 0, grain: 0, ..e.clone() }
}

/// The photo's real size from a JPEG or PNG header (before the EXIF turn), for the preview's
/// Detail radii. Other formats: None (the preview then uses its own size).
pub(super) fn header_dims(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() > 24 && b.starts_with(b"\x89PNG") {
        let be = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        return Some((be(16), be(20)));
    }
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let m = b[i + 1];
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        // SOF0..SOF15 except DHT (C4), JPG (C8) and DAC (CC).
        if (0xC0..=0xCF).contains(&m) && ![0xC4, 0xC8, 0xCC].contains(&m) {
            let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
            let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
            return (w > 0 && h > 0).then_some((w, h));
        }
        i += 2 + len;
    }
    None
}

impl Editor {
    /// The photo's real (upright) size before the edits: the full-size copy once it is here, else
    /// the file header's size turned like the preview, else the preview's own size.
    pub(super) fn full_size(&self) -> (u32, u32) {
        if let Some(f) = &self.full {
            return f.dimensions();
        }
        let (w, h) = self.src.as_ref().map_or((1, 1), |s| s.dimensions());
        match self.full_dims {
            Some((a, b)) if (a > b) != (w > h) && a != b && w != h => (b, a),
            Some(d) => d,
            None => (w, h),
        }
    }

    /// The visible part of the full-size render, in its pixels: [x, y, w, h].
    pub(super) fn view_rect(&self) -> [u32; 4] {
        self.view
    }

    /// One frame of the 100 % view over `stage` (the whole picture area). False: the full-size
    /// photo isn't here yet (the caller draws the fitted picture meanwhile).
    pub(super) fn zoom_ui(&mut self, ui: &mut Ui, stage: Rect) -> bool {
        let Some(full) = &self.full else { return false };
        let want = self.view_edits();
        let key = no_detail(&want);
        // A whole-photo render takes seconds on big photos: not while a slider is held.
        let busy = ui.input(|i| i.pointer.any_down());
        if self.full_base.as_ref().is_none_or(|(k, _)| *k != key && !busy) {
            self.full_base = Some((key, render_base(full, &want)));
            self.part_key = None;
        }
        let Some((_, base)) = &self.full_base else { return false };
        let ppp = ui.ctx().pixels_per_point();
        let (bw, bh) = base.dimensions();
        let vw = ((stage.width() * ppp) as u32).clamp(1, bw);
        let vh = ((stage.height() * ppp) as u32).clamp(1, bh);
        let shown = Rect::from_center_size(stage.center(), vec2(vw as f32, vh as f32) / ppp);
        let resp = ui.interact(stage, ui.scope_id().with("photo_edit_pan"), Sense::click_and_drag());
        house::target(ui.ctx(), "photo_edit:picture", shown);
        if resp.dragged() {
            self.pan -= resp.drag_delta() * ppp;
        }
        if !self.pan_set {
            // First look: the middle of the photo.
            self.pan = vec2((bw - vw) as f32 / 2.0, (bh - vh) as f32 / 2.0);
            self.pan_set = true;
        }
        self.pan.x = self.pan.x.clamp(0.0, (bw - vw) as f32);
        self.pan.y = self.pan.y.clamp(0.0, (bh - vh) as f32);
        let (x, y) = (self.pan.x as u32, self.pan.y as u32);
        self.view = [x, y, vw, vh];
        if self.part_key.as_ref() != Some(&(want.clone(), self.view)) {
            let m = detail_margin(&want, 1.0);
            let (x0, y0) = (x.saturating_sub(m), y.saturating_sub(m));
            let (x1, y1) = ((x + vw + m).min(bw), (y + vh + m).min(bh));
            let mut part = image::imageops::crop_imm(base, x0, y0, x1 - x0, y1 - y0).to_image();
            detail(&mut part, &want, &Frame { full_w: bw, full_h: bh, x0, y0, scale: 1.0 });
            let part: RgbaImage = image::imageops::crop_imm(&part, x - x0, y - y0, vw, vh).to_image();
            let img = to_color_image(&part);
            match &mut self.part {
                Some(t) => t.set(img, egui::TextureOptions::NEAREST),
                None => self.part = Some(ui.ctx().load_texture(format!("photo-edit-100-{}", self.id), img, egui::TextureOptions::NEAREST)),
            }
            self.uploads += 1;
            self.part_key = Some((want, self.view));
        }
        self.hits[2] = Some(shown);
        if let Some(t) = &self.part {
            ui.painter_at(stage).image(t.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        self.map_ui(ui, stage, (bw, bh));
        true
    }

    /// The small map above the switch: the whole photo with a frame where you are. A click there
    /// moves the view to that spot.
    fn map_ui(&mut self, ui: &mut Ui, stage: Rect, (bw, bh): (u32, u32)) {
        let Some(tex) = &self.preview else { return };
        let mh = (MAP_W * bh as f32 / bw.max(1) as f32).clamp(24.0, 96.0);
        let switch_top = stage.bottom() - house::S - house::BUTTON_HEIGHT;
        let map = Rect::from_min_size(pos2(stage.right() - house::S - MAP_W, switch_top - house::S - mh), vec2(MAP_W, mh));
        let p = ui.painter_at(stage);
        p.rect_filled(map.expand(3.0), 6, Color32::from_black_alpha(170));
        p.image(tex.id(), map, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let k = vec2(MAP_W / bw as f32, mh / bh as f32);
        let [x, y, w, h] = self.view;
        let frame = Rect::from_min_size(map.min + vec2(x as f32 * k.x, y as f32 * k.y), vec2(w as f32 * k.x, h as f32 * k.y));
        p.rect_stroke(frame, 0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
        let r = ui.interact(map, ui.scope_id().with("photo_edit_map"), Sense::click_and_drag());
        house::target(ui.ctx(), "photo_edit:map", map);
        if let Some(at) = r.interact_pointer_pos().filter(|_| r.clicked() || r.dragged()) {
            let c = (at - map.min) / k;
            self.pan = vec2(c.x - w as f32 / 2.0, c.y - h as f32 / 2.0);
            ui.ctx().request_repaint();
        }
    }

    /// The "Fit / 100 %" switch at the bottom right of the picture area.
    pub(super) fn zoom_switch(&mut self, ui: &mut Ui, stage: Rect) {
        let size = vec2(2.0 * PART_W, house::BUTTON_HEIGHT);
        let r = Rect::from_min_size(stage.max - size - vec2(house::S, house::S), size);
        let chosen = usize::from(self.zoom100);
        let (picked, parts) =
            ui.scope_builder(UiBuilder::new().max_rect(r), |ui| house::segmented(ui, &["Fit", "100 %"], chosen, &[PART_W, PART_W])).inner;
        if let (Some(a), Some(b)) = (parts.first(), parts.last()) {
            house::target(ui.ctx(), "photo_edit:zoom", a.rect.union(b.rect));
            house::target(ui.ctx(), "photo_edit:zoom:fit", a.rect);
            house::target(ui.ctx(), "photo_edit:zoom:100", b.rect);
        }
        if let Some(i) = picked {
            self.zoom100 = i == 1;
        }
    }
}
