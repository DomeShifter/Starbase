//! Card 312 P3.2: colour tiles. Each listed picture may carry its ThumbHash (`th`, ~25 bytes,
//! base64), which decodes to a ~32-pixel picture of its colours. The grid draws it, stretched
//! over the tile (linear filtering: a soft blur), until the preview itself arrives; a picture
//! without one keeps the grey tile. The tile's rect comes from the row's width and height, as
//! before, so the swap to the preview moves nothing.
//!
//! Textures are made only for tiles drawn, a few a frame, and the ones not drawn for a while go
//! (a 100k library never holds 100k of them).

use base64::Engine;
use std::collections::HashMap;

/// At most this many hashes decoded into textures per frame (each ~32 x 32: well under 0.1 ms).
pub(super) const PER_FRAME: usize = 64;
/// Kept textures before the ones not drawn lately go.
const KEEP: usize = 800;

/// What a grid tile showed last frame (test hook: `PhotoMode::tile_look`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Look {
    /// The grey loading tile (no hash, or not decoded yet).
    Grey,
    /// The picture's ThumbHash colours.
    Colour,
    /// The preview itself.
    Preview,
}

#[derive(Default)]
pub(super) struct HashTiles {
    /// By the hash text: its texture (None: the hash didn't decode) and the frame it was last drawn.
    tex: HashMap<String, (Option<egui::TextureHandle>, u64)>,
    frame: u64,
    made_this_frame: usize,
}

/// A ThumbHash (base64 as the listing sends it) as a picture, None when it doesn't decode.
pub(super) fn decode(th: &str) -> Option<egui::ColorImage> {
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD.decode(th.trim_end_matches('=')).ok()?;
    // The decoder reads a 5-byte header first; anything shorter is not a hash.
    if bytes.len() < 5 {
        return None;
    }
    let (w, h, rgba) = thumbhash::thumb_hash_to_rgba(&bytes).ok()?;
    (w > 0 && h > 0 && rgba.len() == w * h * 4).then(|| egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

impl HashTiles {
    /// A new frame: the per-frame budget starts again; textures not drawn lately go when too many.
    pub(super) fn begin(&mut self) {
        self.frame += 1;
        self.made_this_frame = 0;
        if self.tex.len() > KEEP {
            let mut last: Vec<u64> = self.tex.values().map(|v| v.1).collect();
            last.sort_unstable();
            let cut = last[self.tex.len() - KEEP / 2];
            self.tex.retain(|_, v| v.1 >= cut);
        }
    }

    /// The colour tile of hash `th`, made now when within this frame's budget.
    pub(super) fn get(&mut self, ctx: &egui::Context, th: &str) -> Option<egui::TextureId> {
        let frame = self.frame;
        if let Some(e) = self.tex.get_mut(th) {
            e.1 = frame;
            return e.0.as_ref().map(|t| t.id());
        }
        if self.made_this_frame >= PER_FRAME {
            ctx.request_repaint();
            return None;
        }
        self.made_this_frame += 1;
        let t = decode(th).map(|img| ctx.load_texture(format!("th:{th}"), img, egui::TextureOptions::LINEAR));
        let id = t.as_ref().map(|t| t.id());
        self.tex.insert(th.to_string(), (t, frame));
        id
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.tex.len()
    }
}
