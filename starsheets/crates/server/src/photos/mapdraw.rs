//! Draws one square picture of the detailed world map (card 45): land, green, ice, water, borders
//! and roads in the Photos map's own dark colours. The app writes the names itself, sharp at any
//! zoom and never over a picture.
//!
//! Past the last level of the file the same piece is drawn again, larger: lines stay sharp.

use starbase_design::current::photos as ink;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::mapfile::Bad;
use super::mappiece::{EXTENT, Kind, Piece};

/// Raised whenever the pictures change (colours, widths): it is part of their address, which
/// browsers keep for good.
pub const STYLE: u32 = 1;
/// The widths a picture may be asked in, in pixels. The app lays each over 512 points.
pub const SIZES: [u32; 2] = [512, 640];
/// The width of a picture in points, which line widths are meant for.
const POINTS: f64 = 512.0;
/// Shapes are cut this far outside the picture (pixels), so that the cut never shows.
const MARGIN: f64 = 12.0;
/// Corners are put on a grid of this many pixels, and those that fall together are dropped. Two
/// areas that share a border stay together, because the same corner always lands on the same spot.
const GRID: f64 = 0.25;

type Pt = [f64; 2];

/// Where the picture lies on its piece.
struct Place {
    /// Pixels per unit of the piece, and the picture's corner in pixels.
    scale: f64,
    corner: Pt,
    /// The part of the piece to draw, in its units: left, top, right, bottom.
    lo: Pt,
    hi: Pt,
}

impl Place {
    /// Picture (`z`, `x`, `y`), `px` wide, on the piece of level `level` that holds it.
    fn new(level: u8, z: u8, x: u32, y: u32, px: u32) -> Place {
        let times = 1u32 << (z - level);
        let px = f64::from(px);
        let scale = px * f64::from(times) / f64::from(EXTENT);
        let corner = [f64::from(x % times) * px, f64::from(y % times) * px];
        let lo = corner.map(|c| (c - MARGIN) / scale);
        let hi = corner.map(|c| (c + px + MARGIN) / scale);
        Place { scale, corner, lo, hi }
    }

    fn to_px(&self, p: Pt) -> [f32; 2] {
        std::array::from_fn(|i| (((p[i] * self.scale - self.corner[i]) / GRID).round() * GRID) as f32)
    }

    /// 0 all outside on one side, 1 partly, 2 all inside.
    fn covers(&self, pts: &[[i16; 2]]) -> u8 {
        let (mut lo, mut hi) = ([i16::MAX; 2], [i16::MIN; 2]);
        for p in pts {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let at = |v: i16| f64::from(v);
        if (0..2).any(|i| at(hi[i]) < self.lo[i] || at(lo[i]) > self.hi[i]) {
            0
        } else if (0..2).all(|i| at(lo[i]) >= self.lo[i] && at(hi[i]) <= self.hi[i]) {
            2
        } else {
            1
        }
    }
}

fn wide(p: &[i16; 2]) -> Pt {
    [f64::from(p[0]), f64::from(p[1])]
}

/// A ring cut to the box, one side after another (Sutherland and Hodgman). Edges that come to lie
/// on the box are outside the picture by `MARGIN`.
fn cut_ring(ring: Vec<Pt>, lo: Pt, hi: Pt) -> Vec<Pt> {
    let mut out = ring;
    for (axis, edge, keep_above) in [(0, lo[0], true), (0, hi[0], false), (1, lo[1], true), (1, hi[1], false)] {
        let inside = |p: &Pt| if keep_above { p[axis] >= edge } else { p[axis] <= edge };
        let from = std::mem::take(&mut out);
        let Some(mut a) = from.last().copied() else { break };
        for b in from {
            if inside(&a) != inside(&b) {
                let t = (edge - a[axis]) / (b[axis] - a[axis]);
                let other = 1 - axis;
                let mut p = [0.0; 2];
                p[axis] = edge;
                p[other] = a[other] + t * (b[other] - a[other]);
                out.push(p);
            }
            if inside(&b) {
                out.push(b);
            }
            a = b;
        }
    }
    out
}

/// The part of the stretch from `a` to `b` inside the box (Liang and Barsky).
fn cut_stretch(a: Pt, b: Pt, lo: Pt, hi: Pt) -> Option<(Pt, Pt)> {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for i in 0..2 {
        let d = b[i] - a[i];
        if d == 0.0 {
            if a[i] < lo[i] || a[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((lo[i] - a[i]) / d, (hi[i] - a[i]) / d);
        from = from.max(t0.min(t1));
        to = to.min(t0.max(t1));
    }
    let at = |t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
    (from <= to).then(|| (if from > 0.0 { at(from) } else { a }, if to < 1.0 { at(to) } else { b }))
}

/// Draws a run of corners, leaving out those that fall on the one before.
struct Pen<'a> {
    to: &'a mut PathBuilder,
    last: Option<[f32; 2]>,
}

impl Pen<'_> {
    fn at(&mut self, p: [f32; 2]) {
        match self.last {
            Some(l) if l == p => return,
            Some(_) => self.to.line_to(p[0], p[1]),
            None => self.to.move_to(p[0], p[1]),
        }
        self.last = Some(p);
    }
}

fn add_ring(to: &mut PathBuilder, w: &Place, pts: &[[i16; 2]]) {
    let cut;
    let whole = match w.covers(pts) {
        0 => return,
        1 => {
            cut = cut_ring(pts.iter().map(wide).collect(), w.lo, w.hi);
            false
        }
        _ => {
            cut = Vec::new();
            true
        }
    };
    let mut pen = Pen { to, last: None };
    if whole {
        pts.iter().for_each(|p| pen.at(w.to_px(wide(p))));
    } else {
        cut.iter().for_each(|p| pen.at(w.to_px(*p)));
    }
    if pen.last.is_some() {
        to.close();
    }
}

fn add_line(to: &mut PathBuilder, w: &Place, pts: &[[i16; 2]]) {
    if w.covers(pts) == 0 {
        return;
    }
    let mut pen = Pen { to, last: None };
    let mut end: Option<Pt> = None;
    for s in pts.windows(2) {
        let Some((a, b)) = cut_stretch(wide(&s[0]), wide(&s[1]), w.lo, w.hi) else {
            end = None;
            continue;
        };
        if end != Some(a) {
            pen.last = None;
        }
        pen.at(w.to_px(a));
        pen.at(w.to_px(b));
        end = Some(b);
    }
}

fn paint(c: u32, alpha: u8) -> Paint<'static> {
    let mut p = Paint { anti_alias: true, ..Paint::default() };
    let [_, r, g, b] = c.to_be_bytes();
    p.set_color_rgba8(r, g, b, alpha);
    p
}

/// The colour of a kind of area.
fn fill(k: Kind) -> u32 {
    match k {
        Kind::Land => ink::MAP_LAND,
        Kind::Green => ink::MAP_GREEN,
        Kind::Ice => ink::MAP_ICE,
        _ => ink::MAP_SEA,
    }
}

/// The colour and the width (points) of a kind of line at level `z`: finer from far away.
fn line(k: Kind, z: u8) -> (u32, f32) {
    let near = f32::from(z.clamp(3, 14)) - 6.0;
    let grow = |at_6: f32, step: f32| (at_6 + near * step).max(0.5);
    match k {
        Kind::River => (ink::MAP_SEA, grow(0.9, 0.12)),
        Kind::Region => (ink::MAP_REGION_LINE, 0.9),
        Kind::Minor => (ink::MAP_ROAD_SMALL, grow(0.8, 0.12)),
        Kind::Major => (ink::MAP_ROAD, grow(0.9, 0.15)),
        Kind::Highway => (ink::MAP_HIGHWAY, grow(1.1, 0.18)),
        _ => (ink::MAP_COUNTRY_LINE, 1.2),
    }
}

/// How strongly a kind of line shows on a piece enlarged by 2^`up`: its few corners, far apart, make
/// borders of regions and roads a web of straight lines, so those fade out, the regions first.
fn strength(k: Kind, up: u8) -> u8 {
    match (k, up) {
        (Kind::Region, 3) => 110,
        (Kind::Region, 4..) => 0,
        (Kind::Minor | Kind::Major | Kind::Highway, 3) => 190,
        (Kind::Minor | Kind::Major | Kind::Highway, 4) => 90,
        (Kind::Minor | Kind::Major | Kind::Highway, 5..) => 0,
        _ => 255,
    }
}

/// Picture (`z`, `x`, `y`) as a PNG, `px` wide. `piece` is the one of level `level` that holds it;
/// None = the map has nothing there, which is open sea.
pub fn draw(piece: Option<&Piece>, level: u8, z: u8, x: u32, y: u32, px: u32) -> Result<Vec<u8>, Bad> {
    const NO: Bad = "a picture couldn't be drawn";
    let mut pic = Pixmap::new(px, px).ok_or(NO)?;
    let [_, r, g, b] = ink::MAP_SEA.to_be_bytes();
    pic.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    if let Some(p) = piece {
        let w = Place::new(level, z, x, y, px);
        let all = |k: Kind| p.shapes.iter().filter(move |s| s.kind == k).flat_map(|s| s.parts.clone());
        for k in [Kind::Land, Kind::Green, Kind::Ice, Kind::Water] {
            // One path for a whole kind: neighbouring areas that share a border show no line there.
            let mut path = PathBuilder::new();
            all(k).for_each(|i| add_ring(&mut path, &w, p.part(i)));
            if let Some(path) = path.finish() {
                pic.fill_path(&path, &paint(fill(k), 255), FillRule::Winding, Transform::identity(), None);
            }
        }
        for k in [Kind::River, Kind::Region, Kind::Minor, Kind::Major, Kind::Highway, Kind::Country] {
            let alpha = strength(k, z - level);
            if alpha == 0 {
                continue;
            }
            let mut path = PathBuilder::new();
            all(k).for_each(|i| add_line(&mut path, &w, p.part(i)));
            if let Some(path) = path.finish() {
                let (colour, width) = line(k, z);
                let width = width * (f64::from(px) / POINTS) as f32;
                let s = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
                pic.stroke_path(&path, &paint(colour, alpha), &s, Transform::identity(), None);
            }
        }
    }
    // Nothing is see-through: three bytes a pixel.
    let rgb: Vec<u8> = pic.data().as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, px, px);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    let mut w = e.write_header().map_err(|_| NO)?;
    w.write_image_data(&rgb).map_err(|_| NO)?;
    w.finish().map_err(|_| NO)?;
    Ok(out)
}
