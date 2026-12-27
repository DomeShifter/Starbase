//! The pictures of the character panel's tiles (cards 625 and 626), drawn by the page's own renderer and
//! kept: a character as ink on nothing, so it takes any colour; an emoji in its own colours.
use std::collections::HashMap;
use std::sync::Arc;

use egui::{Color32, Context, Rect, TextureHandle, Ui, pos2};
use starbase_design::ui::character_picker as picker;
use web_time::{Duration, Instant};
use wordcraft_doc::props::{Align, CharProps, LineSpacing};
use wordcraft_fonts::{FontDb, FontFace};
use wordcraft_ui_egui::previews;

/// As long as this may be drawn in one frame; what is left comes in the next ones. So opening and
/// scrolling never wait for a whole screen of pictures. (Only the few emoji that are slow by themselves
/// go over it.)
const DRAWING: Duration = Duration::from_millis(8);

#[derive(Default)]
pub struct Pictures {
    of: (u64, u32),
    made: HashMap<(String, u32), Option<TextureHandle>>,
    /// The colour emoji font, once it is there.
    emoji: Option<Arc<FontFace>>,
    until: Option<Instant>,
    waiting: bool,
}

impl Pictures {
    /// At the start of a frame. Pictures made with other fonts or for another screen are thrown away.
    pub fn frame(&mut self, ctx: &Context, fonts: u64) {
        let of = (fonts, ctx.pixels_per_point().to_bits());
        if self.of != of {
            *self = Pictures { of, emoji: FontDb::global().color_emoji(), ..Pictures::default() };
        }
        self.until = Some(Instant::now() + DRAWING);
        self.waiting = false;
    }

    /// Whether the last frame left some to draw.
    #[cfg(target_arch = "wasm32")]
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// Draws `t` in the middle of `r`. `Rect::NOTHING`: only makes its picture, for a frame to come.
    pub fn paint(&mut self, ui: &Ui, r: Rect, emoji: bool, t: &str, size: f32, colour: Color32) {
        let ctx = ui.ctx();
        let ppp = ctx.pixels_per_point();
        if emoji && self.emoji.is_none() {
            // Its font is on its way: a disc stands for each.
            if r.is_positive() {
                ui.painter().circle_filled(r.center(), size * 0.42, colour.gamma_multiply(0.16));
            }
            return;
        }
        let key = (t.to_string(), size.to_bits());
        if !self.made.contains_key(&key) {
            if self.until.is_some_and(|u| Instant::now() >= u) {
                self.waiting = true;
                ctx.request_repaint();
                return;
            }
            let image = match &self.emoji {
                Some(face) if emoji => colours(face, t, size * ppp),
                _ => ink(t, size, ppp),
            };
            let made = image.map(|i| ctx.load_texture(format!("character {t}"), i, egui::TextureOptions::LINEAR));
            self.made.insert(key.clone(), made);
        }
        if let Some(Some(tex)) = self.made.get(&key)
            && r.is_positive()
        {
            let area = Rect::from_center_size(r.center(), tex.size_vec2() / ppp);
            // On whole points of the screen, or the thin lines blur.
            let min = pos2((area.min.x * ppp).round() / ppp, (area.min.y * ppp).round() / ppp);
            let tint = if emoji { Color32::WHITE } else { colour };
            ui.painter().image(tex.id(), Rect::from_min_size(min, area.size()), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        }
    }
}

/// An emoji on a clear ground, `ppem` pixels of the screen to the em. `None` if the font has no picture of it
/// as one sign.
pub(crate) fn colours(face: &FontFace, t: &str, ppem: f32) -> Option<egui::ColorImage> {
    let glyphs = wordcraft_fonts::shape(face, t, &[], |c| c);
    let [glyph] = glyphs.as_slice() else { return None };
    let p = wordcraft_render::glyph_png(face, glyph.gid, f64::from(ppem)).filter(|_| glyph.gid != 0)?;
    let image = image::load_from_memory_with_format(&p.png, image::ImageFormat::Png).ok()?.to_rgba8();
    let size = [usize::try_from(image.width()).ok()?, usize::try_from(image.height()).ok()?];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

/// `t` drawn by the page's own renderer in the middle of a tile, as ink on nothing. `size` is in
/// screen points (the page's own are 1/72 inch, as the snippet takes them, one for one).
fn ink(t: &str, size: f32, ppp: f32) -> Option<egui::ColorImage> {
    // A mark that sits on a letter is shown on the dotted circle Unicode has for that.
    let mark = t.chars().next().is_some_and(
        |c| matches!(u32::from(c), 0x300..=0x36F | 0x483..=0x489 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20F0 | 0xFE20..=0xFE2F),
    );
    let shown = if mark { format!("\u{25CC}{t}") } else { t.to_string() };
    let side = picker::TILE - 2.0;
    let props = CharProps { font: Some(starbase_design::DEFAULT_FONT.to_string()), size: Some(size), ..Default::default() };
    let mut p = wordcraft_doc::Paragraph::with_text(&shown, props);
    p.props.align = Some(Align::Center);
    p.props.space_before = Some(((side - size * 1.172) / 2.0).max(0.0));
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    let mut img = previews::snippet(&wordcraft_doc::Document::new(), p, side, side, ppp, 0.0)?;
    previews::ink_mask(&mut img);
    Some(img)
}
