//! Moving pictures in the Photos viewer (card 150): an animated GIF or WebP is shown by the
//! browser itself, as a page `<img>` over the picture's place on the canvas, so it loops forever
//! with no frame decoding here. Grids and thumbnails stay still (first frame).
//!
//! Whether a file moves is read from its own bytes (a header scan, bounded), once per picture.
//! The viewer hides Edit for a moving picture: Save copy would flatten it to one frame.

use egui::Rect;
use std::cell::RefCell;
use std::collections::HashMap;

/// The most of a file the scan walks (a GIF with many frames needs only its first two).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const SCAN_LIMIT: usize = 8 << 20;

/// Whether a file of this name or media type can be animated at all (GIF, WebP).
pub(super) fn may_move(name: &str, media: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(media, "image/gif" | "image/webp") || n.ends_with(".gif") || n.ends_with(".webp")
}

/// Whether these bytes are a GIF with more than one frame, or a WebP with the animation flag.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn is_animated(b: &[u8]) -> bool {
    let b = &b[..b.len().min(SCAN_LIMIT)];
    if b.len() >= 13 && (b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")) {
        return gif_frames(b) > 1;
    }
    if b.len() >= 16 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        // Chunks: the extended header (VP8X) carries the animation flag (bit 1 of its flags).
        let mut at = 12;
        while at + 8 <= b.len() && at < 4096 {
            let (tag, len) = (&b[at..at + 4], u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize);
            if tag == b"VP8X" {
                return b.get(at + 8).is_some_and(|f| f & 0x02 != 0);
            }
            if tag == b"ANIM" || tag == b"ANMF" {
                return true;
            }
            at += 8 + len + (len & 1);
        }
    }
    false
}

/// Counts a GIF's pictures (stops at the second: that is all anyone needs).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn gif_frames(b: &[u8]) -> usize {
    let flags = b[10];
    let mut at = 13 + if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let mut frames = 0;
    while at < b.len() {
        match b[at] {
            0x2C => {
                frames += 1;
                if frames > 1 {
                    return frames;
                }
                let Some(&f) = b.get(at + 9) else { return frames };
                at += 10 + if f & 0x80 != 0 { 3 << ((f & 7) + 1) } else { 0 };
                at += 1; // LZW minimum code size
                at = skip_blocks(b, at);
            }
            0x21 => at = skip_blocks(b, at + 2),
            _ => return frames, // trailer (0x3B) or junk
        }
    }
    frames
}

/// Skips a run of data sub-blocks (length byte, data) up to and including the 0 terminator.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn skip_blocks(b: &[u8], mut at: usize) -> usize {
    while let Some(&n) = b.get(at) {
        at += 1 + n as usize;
        if n == 0 {
            break;
        }
    }
    at
}

thread_local! {
    /// id -> whether it moves; absent while the file is still being read.
    static KNOWN: RefCell<HashMap<String, Option<bool>>> = RefCell::default();
}

/// Whether picture `id` moves: None while that is not known yet (the read is started).
pub(super) fn moves(id: &str, ctx: &egui::Context) -> Option<bool> {
    if let Some(k) = KNOWN.with(|k| k.borrow().get(id).copied()) {
        return k;
    }
    KNOWN.with(|k| k.borrow_mut().insert(id.to_string(), None));
    read(id, ctx);
    None
}

/// For the test hook: what is known about `id` (never starts a read).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn known(id: &str) -> Option<bool> {
    KNOWN.with(|k| k.borrow().get(id).copied()).flatten()
}

#[cfg(target_arch = "wasm32")]
fn read(id: &str, ctx: &egui::Context) {
    let (id, ctx) = (id.to_string(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let got = match crate::files::get_bytes(&super::video::raw_url(&id)).await {
            Ok((200, _, bytes)) => Some(is_animated(&bytes)),
            // Can't tell: show it still, with Edit (the safe, plain behaviour).
            _ => Some(false),
        };
        KNOWN.with(|k| k.borrow_mut().insert(id, got));
        ctx.request_repaint();
    });
}

/// Native builds (tests) have no server: tests set the answer with [`set_known`].
#[cfg(not(target_arch = "wasm32"))]
fn read(_id: &str, _ctx: &egui::Context) {}

#[cfg(test)]
pub(super) fn set_known(id: &str, moving: bool) {
    KNOWN.with(|k| k.borrow_mut().insert(id.to_string(), Some(moving)));
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::Rect;
    use wasm_bindgen::JsCast as _;

    pub const ID: &str = "starbase-photo-moving";

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    /// Shows the picture at `src` as an `<img>` with its box at `pic` (egui points), cut to `area`
    /// (the part of the viewer not under the bar or panels); `hidden` while a menu is open.
    pub fn show(src: &str, pic: Rect, area: Rect, ppp: f32, hidden: bool) {
        let (Some(win), Some(doc)) = (web_sys::window(), document()) else { return };
        let el = match doc.get_element_by_id(ID) {
            Some(e) => e,
            None => {
                let Ok(e) = doc.create_element("img") else { return };
                e.set_id(ID);
                let _ = e.set_attribute("alt", "");
                let _ = e.set_attribute("draggable", "false");
                if let Some(b) = doc.body() {
                    let _ = b.append_child(&e);
                }
                e
            }
        };
        if el.get_attribute("src").as_deref() != Some(src) {
            let _ = el.set_attribute("src", src);
        }
        let Some(html) = el.dyn_ref::<web_sys::HtmlElement>() else { return };
        let k = ppp as f64 / win.device_pixel_ratio().max(0.01);
        let origin =
            doc.get_element_by_id(crate::web::CANVAS_ID).map(|c| c.get_bounding_client_rect()).map(|r| (r.left(), r.top())).unwrap_or((0.0, 0.0));
        let vis = pic.intersect(area);
        let px = |v: f32| v as f64 * k;
        let clip = format!(
            "inset({}px {}px {}px {}px)",
            px((vis.min.y - pic.min.y).max(0.0)),
            px((pic.max.x - vis.max.x).max(0.0)),
            px((pic.max.y - vis.max.y).max(0.0)),
            px((vis.min.x - pic.min.x).max(0.0))
        );
        let st = html.style();
        for (k2, v) in [
            ("position", "fixed".to_string()),
            ("z-index", "5".to_string()),
            ("pointer-events", "none".to_string()),
            ("object-fit", "fill".to_string()),
            ("left", format!("{}px", origin.0 + px(pic.min.x))),
            ("top", format!("{}px", origin.1 + px(pic.min.y))),
            ("width", format!("{}px", px(pic.width()))),
            ("height", format!("{}px", px(pic.height()))),
            ("clip-path", clip),
            ("visibility", if hidden || !vis.is_positive() { "hidden" } else { "visible" }.to_string()),
        ] {
            let _ = st.set_property(k2, &v);
        }
    }

    pub fn hide() {
        if let Some(e) = document().and_then(|d| d.get_element_by_id(ID)) {
            e.remove();
        }
    }

    pub fn present() -> bool {
        document().and_then(|d| d.get_element_by_id(ID)).is_some()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::Rect;
    pub fn show(_src: &str, _pic: Rect, _area: Rect, _ppp: f32, _hidden: bool) {}
    pub fn hide() {}
    #[allow(dead_code)]
    pub fn present() -> bool {
        false
    }
}

#[cfg_attr(not(target_arch = "wasm32"), allow(unused_imports))]
pub(super) use imp::{hide, present, show};

#[cfg(test)]
mod tests {
    use super::*;

    fn gif(frames: usize) -> Vec<u8> {
        let mut b = b"GIF89a".to_vec();
        b.extend([1, 0, 1, 0, 0x80, 0, 0, 0, 0, 0, 255, 255, 255]); // 1x1, 2-colour table
        for _ in 0..frames {
            b.extend([0x21, 0xF9, 4, 0, 30, 0, 0, 0]); // graphic control
            b.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 0x01, 0]); // one picture
        }
        b.push(0x3B);
        b
    }

    #[test]
    fn a_gif_moves_only_with_two_pictures() {
        assert!(!is_animated(&gif(1)));
        assert!(is_animated(&gif(2)));
        assert!(is_animated(&gif(5)));
        assert!(!is_animated(&gif(0)));
    }

    #[test]
    fn webp_moves_with_the_animation_flag() {
        let webp = |flags: u8| {
            let mut b = b"RIFF".to_vec();
            b.extend([30, 0, 0, 0]);
            b.extend(b"WEBPVP8X");
            b.extend([10, 0, 0, 0, flags, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            b
        };
        assert!(is_animated(&webp(0x02)));
        assert!(!is_animated(&webp(0x10)));
    }

    #[test]
    fn junk_and_short_input_do_not_move_or_panic() {
        for b in [&b""[..], b"GIF89a", b"GIF89a\x01\0\x01\0\x80", b"RIFF", &[0xFF; 40], &gif(2)[..20]] {
            let _ = is_animated(b);
        }
        assert!(!is_animated(b"GIF89a\x01\0\x01\0\x80\0\0"));
    }

    #[test]
    fn only_gif_and_webp_may_move() {
        assert!(may_move("a.GIF", ""));
        assert!(may_move("x", "image/webp"));
        assert!(!may_move("a.jpg", "image/jpeg"));
    }
}
