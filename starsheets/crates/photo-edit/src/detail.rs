//! Detail (card 98): noise reduction, sharpen, vignette, grain, in that order, after tone and
//! colour. The same code makes the live preview, the 100 % view (only the part on screen) and the
//! saved file on the server, so what is shown is what is saved.
//!
//! Every effect is measured in pixels of the finished photo (`Frame`): the preview, which is
//! smaller, scales the radii down (so sharpening there is only roughly right), and a part of the
//! picture rendered at 100 % places the vignette and the grain by where it sits in the whole.
//! Grain is a hash of the pixel's position in the whole photo and of the photo's size, so a
//! render gives the same grain every time and the part on screen matches the saved file.

use image::RgbaImage;

use crate::model::Edits;

/// Where the pixels being rendered sit in the finished photo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// The finished photo's size in its own pixels (after crop and turns).
    pub full_w: u32,
    pub full_h: u32,
    /// The rendered image's top-left corner, in rendered pixels, within the whole photo drawn at `scale`.
    pub x0: u32,
    pub y0: u32,
    /// Rendered pixels per photo pixel: 1 at 100 %, less in the preview.
    pub scale: f32,
}

impl Frame {
    /// The whole photo at full size.
    pub fn whole(w: u32, h: u32) -> Frame {
        Frame { full_w: w.max(1), full_h: h.max(1), x0: 0, y0: 0, scale: 1.0 }
    }
    /// The whole photo drawn `w` × `h` when it really is `full_w` × `full_h` (the preview).
    pub fn scaled(w: u32, h: u32, full_w: u32, full_h: u32) -> Frame {
        let (fw, fh) = (full_w.max(1), full_h.max(1));
        let scale = (w.max(h) as f32 / fw.max(fh) as f32).clamp(1e-3, 1.0);
        Frame { full_w: fw, full_h: fh, x0: 0, y0: 0, scale }
    }
}

/// True when no Detail slider is in use.
fn is_identity(e: &Edits) -> bool {
    e.sharpen == 0 && e.noise == 0 && e.vignette == 0 && e.grain == 0
}

/// Applies the Detail sliders of `e` to `img`, which is placed in the photo by `f`. Nothing in
/// use: the bytes are left alone.
pub fn apply(img: &mut RgbaImage, e: &Edits, f: &Frame) {
    if is_identity(e) || img.width() == 0 || img.height() == 0 {
        return;
    }
    let s = f.scale.clamp(1e-3, 1.0);
    if e.noise > 0 {
        let n = e.noise.clamp(0, 100) as f32 / 100.0;
        let r = (((2.0 + 2.0 * n) * s).round() as usize).max(1);
        guided(img, r, 0.0004 + 0.012 * n * n);
    }
    if e.sharpen > 0 {
        sharpen(img, (e.sharpen_radius * s).max(0.3), e.sharpen.clamp(0, 150) as f32 / 100.0);
    }
    if e.vignette != 0 {
        vignette(img, e.vignette.clamp(-100, 100) as f32 / 100.0, f);
    }
    if e.grain > 0 {
        grain(img, e.grain.clamp(0, 100) as f32 / 100.0, f);
    }
}

/// How far (in drawn pixels) the Detail sliders of `e` look at neighbours: a part rendered on
/// its own needs this many real pixels around it to match the whole photo exactly.
pub fn reach(e: &Edits, scale: f32) -> u32 {
    let s = scale.clamp(1e-3, 1.0);
    let mut m = 0usize;
    if e.noise > 0 {
        let n = e.noise.clamp(0, 100) as f32 / 100.0;
        m += 2 * (((2.0 + 2.0 * n) * s).round() as usize).max(1);
    }
    if e.sharpen > 0 {
        m += ((e.sharpen_radius * s).max(0.3) * 3.0).ceil().max(1.0) as usize;
    }
    m as u32 + 1
}

fn luma(p: &[u8]) -> f32 {
    (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0
}

fn to_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// One box-blur pass each way, edges repeated.
fn box_blur(s: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let n = (2 * r + 1) as f32;
    let mut t = vec![0f32; s.len()];
    for y in 0..h {
        let row = &s[y * w..(y + 1) * w];
        let o = &mut t[y * w..(y + 1) * w];
        let mut acc = row[0] * r as f32;
        for i in 0..r {
            acc += row[i.min(w - 1)];
        }
        for x in 0..w {
            acc += row[(x + r).min(w - 1)];
            o[x] = acc / n;
            acc -= row[x.saturating_sub(r)];
        }
    }
    let mut o = vec![0f32; s.len()];
    let mut acc: Vec<f32> = t[..w].iter().map(|v| v * r as f32).collect();
    for y in 0..r {
        let ro = y.min(h - 1) * w;
        for x in 0..w {
            acc[x] += t[ro + x];
        }
    }
    for y in 0..h {
        let (add, sub) = ((y + r).min(h - 1) * w, y.saturating_sub(r) * w);
        for x in 0..w {
            acc[x] += t[add + x];
            o[y * w + x] = acc[x] / n;
            acc[x] -= t[sub + x];
        }
    }
    o
}

/// A true Gaussian blur (separable), edges repeated.
fn gauss(s: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = (sigma * 3.0).ceil().max(1.0) as isize;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = k.iter().sum();
    let k: Vec<f32> = k.iter().map(|v| v / sum).collect();
    let (wi, hi) = (w as isize, h as isize);
    let mut t = vec![0f32; s.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (j, kv) in k.iter().enumerate() {
                let xx = (x as isize + j as isize - r).clamp(0, wi - 1) as usize;
                acc += kv * s[y * w + xx];
            }
            t[y * w + x] = acc;
        }
    }
    let mut o = vec![0f32; s.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (j, kv) in k.iter().enumerate() {
                let yy = (y as isize + j as isize - r).clamp(0, hi - 1) as usize;
                acc += kv * t[yy * w + x];
            }
            o[y * w + x] = acc;
        }
    }
    o
}

/// Unsharp mask on brightness; the difference is added to red, green and blue alike (no colour fringes).
fn sharpen(img: &mut RgbaImage, sigma: f32, amount: f32) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let l: Vec<f32> = img.pixels().map(|p| luma(&p.0)).collect();
    let b = gauss(&l, w, h, sigma);
    for ((p, l), b) in img.pixels_mut().zip(&l).zip(&b) {
        let d = (l - b) * amount * 255.0;
        for v in p.0.iter_mut().take(3) {
            *v = to_u8(*v as f32 + d);
        }
    }
}

/// Edge-keeping smoothing: a guided filter with the brightness as guide (He et al.), per channel.
fn guided(img: &mut RgbaImage, r: usize, eps: f32) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let g: Vec<f32> = img.pixels().map(|p| luma(&p.0)).collect();
    let mg = box_blur(&g, w, h, r);
    let gg: Vec<f32> = g.iter().map(|v| v * v).collect();
    let vg: Vec<f32> = box_blur(&gg, w, h, r).iter().zip(&mg).map(|(a, m)| a - m * m).collect();
    for c in 0..3 {
        let p: Vec<f32> = img.pixels().map(|q| q.0[c] as f32 / 255.0).collect();
        let mp = box_blur(&p, w, h, r);
        let gp: Vec<f32> = g.iter().zip(&p).map(|(a, b)| a * b).collect();
        let mgp = box_blur(&gp, w, h, r);
        let (mut a, mut b) = (vec![0f32; p.len()], vec![0f32; p.len()]);
        for i in 0..p.len() {
            a[i] = (mgp[i] - mg[i] * mp[i]) / (vg[i] + eps);
            b[i] = mp[i] - a[i] * mg[i];
        }
        let (ma, mb) = (box_blur(&a, w, h, r), box_blur(&b, w, h, r));
        for (i, q) in img.pixels_mut().enumerate() {
            q.0[c] = to_u8((ma[i] * g[i] + mb[i]) * 255.0);
        }
    }
}

/// Darkens (negative) or lightens (positive) towards the corners of the whole photo.
fn vignette(img: &mut RgbaImage, amount: f32, f: &Frame) {
    let s = f.scale.clamp(1e-3, 1.0);
    let (cx, cy) = (f.full_w as f32 / 2.0, f.full_h as f32 / 2.0);
    let w = img.width() as usize;
    for (i, px) in img.pixels_mut().enumerate() {
        let p = &mut px.0;
        let (x, y) = ((i % w) as u32 + f.x0, (i / w) as u32 + f.y0);
        let (fx, fy) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
        let d = (((fx - cx) / cx).powi(2) + ((fy - cy) / cy).powi(2)) / 2.0; // 0 centre .. 1 corner
        let k = amount * d * d * 1.6;
        for c in p.iter_mut().take(3) {
            let v = *c as f32;
            *c = to_u8(if k < 0.0 { v * (1.0 + k).max(0.0) } else { v + (255.0 - v) * k.min(1.0) });
        }
    }
}

/// Film-like grain, strongest in the mid-tones; the same for the same pixel of the same photo.
fn grain(img: &mut RgbaImage, amount: f32, f: &Frame) {
    let s = f.scale.clamp(1e-3, 1.0);
    let seed = f.full_w.wrapping_mul(0x2545_f491) ^ f.full_h.wrapping_mul(0x9e37_79b9);
    let w = img.width() as usize;
    for (i, px) in img.pixels_mut().enumerate() {
        let p = &mut px.0;
        let x = (((i % w) as u32 + f.x0) as f32 / s) as u32;
        let y = (((i / w) as u32 + f.y0) as f32 / s) as u32;
        let mut h = x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca6b) ^ seed;
        h ^= h >> 15;
        h = h.wrapping_mul(0x85eb_ca6b);
        h ^= h >> 13;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 16;
        let n = ((h & 0xffff) as f32 / 32768.0 - 1.0) * amount * 40.0;
        let l = luma(p);
        let d = n * (0.3 + 0.7 * 4.0 * l * (1.0 - l));
        for c in p.iter_mut().take(3) {
            *c = to_u8(*c as f32 + d);
        }
    }
}
