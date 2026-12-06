//! Starbase Photos' non-destructive editor: the edit model and the renderer.
//!
//! Pure Rust, no I/O, no threads: the web app previews edits live on the 1024 px thumbnail
//! (wasm32), the server renders thumbnails and exports (native). The original file is never
//! changed; edits are stored next to it (an XMP sidecar, written by the server).
//!
//! Order of operations (fixed): rot90 → flip → straighten → crop → surroundings (dehaze, clarity) → tone
//! (exposure, contrast, whites/blacks, highlights/shadows) → colour (temperature/tint, saturation/vibrance) → filter. The EXIF
//! orientation comes before all of these: `render` expects an image already turned upright.
//!
//! The results approximate Lightroom's sliders of the same names; they are not the same maths
//! (darktable's Lightroom import makes the same compromise). Exposure works in linear light;
//! the other tone and colour steps work on sRGB values.

#![forbid(unsafe_code)]

mod auto;
mod curve;
mod detail;
mod geometry;
mod mix;
mod model;
mod tone;

pub use auto::auto_enhance;
pub use curve::{Channel, MAX_POINTS as MAX_CURVE_POINTS, STRAIGHT, ToneCurve, eval as curve_eval};
pub use detail::Frame;
pub use image::RgbaImage;
pub use mix::{BANDS, Band, ColourMix, MixBand, nearest_band};
pub use model::{
    Aspect, Crop, DEFAULT_RADIUS, EditError, Edits, Filter, FilterName, MAX_ANGLE, MAX_EXPOSURE, MAX_RADIUS, MAX_RED_EYE, MAX_SHARPEN, MAX_SLIDER,
    MIN_CROP, MIN_RADIUS, RedEye, VERSION,
};

/// Renders `e` on `img` (already upright). Edits made in code are clamped to their ranges first,
/// so this never panics; untouched steps are skipped, so identity edits give the same bytes back.
pub fn render(img: &RgbaImage, e: &Edits) -> RgbaImage {
    let mut out = render_base(img, e);
    let f = Frame::whole(out.width(), out.height());
    detail::apply(&mut out, &sanitize(e), &f);
    out
}

/// `render` for a picture shown smaller than the photo really is (the editor's preview): the
/// photo is `full_w` × `full_h` before the edits, so the Detail radii shrink to match.
pub fn render_preview(img: &RgbaImage, e: &Edits, full_w: u32, full_h: u32) -> RgbaImage {
    let mut out = render_base(img, e);
    let (fw, fh) = output_size(full_w.max(1), full_h.max(1), e);
    let f = Frame::scaled(out.width(), out.height(), fw, fh);
    detail::apply(&mut out, &sanitize(e), &f);
    out
}

/// Everything but Detail (turns, crop, tone, colour, filter): the 100 % view keeps this for the
/// whole photo and adds Detail only to the part on screen (`detail`).
pub fn render_base(img: &RgbaImage, e: &Edits) -> RgbaImage {
    let e = sanitize(e);
    if img.width() == 0 || img.height() == 0 {
        return img.clone();
    }
    let mut out = if e.red_eye.is_empty() {
        geometry::apply(img, &e)
    } else {
        let mut fixed = img.clone();
        auto::apply_red_eye(&mut fixed, &e.red_eye);
        geometry::apply(&fixed, &e)
    };
    if !e.tone_is_identity() {
        tone::apply(&mut out, &e);
    }
    out
}

/// Adds the Detail sliders of `e` to `part`, which sits in the finished photo as `f` says.
/// Give the part a margin of a few pixels: sharpening and noise reduction look at neighbours.
pub fn detail(part: &mut RgbaImage, e: &Edits, f: &Frame) {
    detail::apply(part, &sanitize(e), f);
}

/// The margin (drawn pixels) a part needs around it for `detail` to match the whole render.
pub fn detail_margin(e: &Edits, scale: f32) -> u32 {
    detail::reach(&sanitize(e), scale)
}

/// The size `render` gives for a `w` × `h` image (both at least 1 when `w` and `h` are).
pub fn output_size(w: u32, h: u32, e: &Edits) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (w, h);
    }
    let e = sanitize(e);
    geometry::output_size(w, h, &e)
}

/// Brings hand-made edits into range: non-finite numbers become "no change", a bad crop becomes
/// the whole picture.
fn sanitize(e: &Edits) -> Edits {
    let fin = |x: f32, lo: f32, hi: f32, d: f32| if x.is_finite() { x.clamp(lo, hi) } else { d };
    let s = |x: i32| x.clamp(-MAX_SLIDER, MAX_SLIDER);
    let mut crop =
        Crop { l: fin(e.crop.l, 0.0, 1.0, 0.0), t: fin(e.crop.t, 0.0, 1.0, 0.0), r: fin(e.crop.r, 0.0, 1.0, 1.0), b: fin(e.crop.b, 0.0, 1.0, 1.0) };
    if crop.r - crop.l < MIN_CROP * 0.5 || crop.b - crop.t < MIN_CROP * 0.5 {
        crop = Crop::FULL;
    }
    Edits {
        rot90: e.rot90 % 4,
        flip_h: e.flip_h,
        angle: fin(e.angle, -MAX_ANGLE, MAX_ANGLE, 0.0),
        crop,
        aspect: e.aspect,
        exposure: fin(e.exposure, -MAX_EXPOSURE, MAX_EXPOSURE, 0.0),
        contrast: s(e.contrast),
        highlights: s(e.highlights),
        shadows: s(e.shadows),
        saturation: s(e.saturation),
        vibrance: s(e.vibrance),
        whites: s(e.whites),
        blacks: s(e.blacks),
        clarity: s(e.clarity),
        dehaze: s(e.dehaze),
        temperature: s(e.temperature),
        tint: s(e.tint),
        filter: e.filter.map(|f| Filter { name: f.name, amount: fin(f.amount, 0.0, 1.0, 0.0) }),
        red_eye: e
            .red_eye
            .iter()
            .take(MAX_RED_EYE)
            .map(|s| RedEye { x: fin(s.x, 0.0, 1.0, 0.0), y: fin(s.y, 0.0, 1.0, 0.0), r: fin(s.r, 0.001, 0.5, 0.01) })
            .collect(),
        curve: e.curve.sanitized(),
        mix: crate::mix::ColourMix(e.mix.0.map(|b| crate::mix::MixBand { hue: s(b.hue), saturation: s(b.saturation), brightness: s(b.brightness) })),
        sharpen: e.sharpen.clamp(0, MAX_SHARPEN),
        sharpen_radius: fin(e.sharpen_radius, MIN_RADIUS, MAX_RADIUS, DEFAULT_RADIUS),
        noise: e.noise.clamp(0, 100),
        vignette: e.vignette.clamp(-100, 100),
        grain: e.grain.clamp(0, 100),
    }
}
