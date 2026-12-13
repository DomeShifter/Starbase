//! Card 312 P3.2: a picture's ThumbHash, a ~25-byte sketch of its colours and shape
//! (<https://evanw.github.io/thumbhash/>). Worked out from the 256-pixel thumbnail when the
//! thumbnails are made, kept in the index (`photos.th`) and sent in each listed row (`th`), so
//! the grid draws a blurred colour tile until the preview itself arrives.
//!
//! Never under the index lock: the thumbnail is decoded first, the hash written after (a short
//! UPDATE). An index from before has no hashes; nothing is worked out at start-up: a picture gets
//! its hash when its thumbnails are next made (or its content is read again, e.g. a copy).

use super::Photos;

/// The encoder takes at most 100 x 100 pixels.
const MAX_SIDE: u32 = 100;

/// The ThumbHash of an encoded thumbnail (JPEG/PNG bytes), None when it can't be decoded.
pub fn of_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let scale = (MAX_SIDE as f32 / w.max(h) as f32).min(1.0);
    let (tw, th) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    let small = if (tw, th) == (w, h) { img.to_rgba8() } else { image::imageops::thumbnail(&img.to_rgba8(), tw, th) };
    Some(thumbhash::rgba_to_thumb_hash(tw as usize, th as usize, small.as_raw()))
}

impl Photos {
    /// Gives the pictures with thumbnail key `key` their ThumbHash if they lack one: from
    /// `thumb256` (the bytes just made) or else the kept 256-pixel thumbnail. The index is held
    /// only to ask and to write, never while decoding.
    pub(super) fn fill_thumbhash(&self, key: &str, thumb256: Option<&[u8]>) {
        if !self.db().thumbhash_missing(key).unwrap_or(false) {
            return;
        }
        let th = match thumb256 {
            Some(b) => of_thumbnail(b),
            None => self.thumb_file(key, super::decode::SIZES[0]).and_then(|(f, _)| std::fs::read(f).ok()).and_then(|b| of_thumbnail(&b)),
        };
        if let Some(th) = th {
            let _ = self.db().put_thumbhash(key, &th);
        }
    }
}
