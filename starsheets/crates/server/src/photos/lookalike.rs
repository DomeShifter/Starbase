//! Look-alike pictures (card #199): smaller copies, copies saved again, turned or mirrored copies
//! and copies with mild colour changes, found without any AI model. Server only for now; the
//! route and the screen come next (spec v2 steps 4-6), AI neighbours and the crop search after.
//!
//! - **Sketch hash** ([`Sketch`], tier 1). Made from the 256-pixel thumbnail right after it is
//!   kept (the pixels live in the decoding child, so it is read back: about a millisecond), or by
//!   the back-fill on the shared low-priority thread. Kept per thumbnail key in
//!   `lookalike_hash`, so a moved or renamed picture keeps it and exact copies share it; rows no
//!   picture uses any more go with the unused-thumbnail sweep.
//! - **Turn-proof search** ([`Bands`]). One pHash is stored; the 7 turned and mirrored versions
//!   are made from it (sign flips and a transpose of the DCT, [`turn_bits`]). Two hashes at most
//!   [`NEAR_BITS`] apart agree exactly on one of 9 parts of 7 bits, so the search looks up 9
//!   tables instead of every pair. New hashes are searched as they arrive (`searched = 0`).
//! - **Close check** ([`same_frame`], tier 3). Every suspect pair is checked once, on the
//!   1024-pixel thumbnails: edge maps (colour changes do not count), a small shift search from
//!   coarse to fine, normalised correlation at least [`C_MIN`] over the whole frame and at least
//!   [`B_MIN`] in every block with detail (one failing block = something moved = not a copy).
//!   A pair whose 1024-pixel thumbnail was cleared from the cache waits until it is made again;
//!   it is never decoded from the share just for this. Verdicts are kept in `lookalike_pair`.
//! - **Guards.** Flat pictures (sky, a white page, a dark frame) need almost equal hashes, the
//!   same shape and detail in most blocks (G4); camera shots taken at different times are
//!   different shots, never copies (G3, bursts).
//!
//! Only 90-degree turns and mirrors are matched: a slightly straightened horizon is not (H17).
//! AI neighbours (tier 2) and the crop search that confirms them are in lookalike_ai.rs: they
//! find cropped copies and copies with strong colour changes, only while AI tags are on.
#![allow(clippy::needless_range_loop)]

use std::collections::{HashMap, HashSet};
use std::path::Path;

use image::{GrayImage, RgbImage, imageops};
use rusqlite::{OptionalExtension, params};

use super::Photos;
use super::index::Index;

/// The sketch hash's version: a higher one hashes every picture again.
pub const HASH_VERSION: i64 = 1;
/// The close check's version: a higher one checks every pair again.
/// 3 (card 319 review round 2): "saved" now needs the same framing (no zoom, the same shape),
/// so every older "saved" label waits for a new check and its copy is kept meanwhile.
/// 4 (card 319 v3 S1): "Colours changed" from a 6/255 mean shift (was 12), so every "saved"
/// label judged under the old threshold is judged again; its copy is kept meanwhile.
pub const CHECK_VERSION: i64 = 4;

/// SQL condition (card 320 data review 2): the pair's verdict is FINAL, judged `verdict` at the
/// current [`CHECK_VERSION`]. A pair judged under an older version is NOT final: it counts as
/// waiting everywhere the pairs are read (groups, "checking", Keep), never as its old verdict.
/// Every reader of `lookalike_pair` goes through this or [`not_final_sql`].
pub fn final_sql(verdict: i64) -> String {
    format!("(verdict = {verdict} AND version >= {CHECK_VERSION})")
}

/// SQL condition: the pair still waits for the close check (never judged, or judged under an
/// older [`CHECK_VERSION`]). The same set [`pending`] picks up.
pub fn not_final_sql() -> String {
    format!("(verdict = {WAITING} OR version < {CHECK_VERSION})")
}
/// Two pHashes at most this many bits apart (on one of the 8 turns) are suspects.
pub const NEAR_BITS: u32 = 8;
/// ... and at most this many when either picture is flat (G4).
pub const FLAT_BITS: u32 = 2;
/// Shapes (width / height) further apart than this are not the same frame.
pub const ASPECT_TOL: f32 = 0.04;
/// ... and for flat pictures (G4).
pub const FLAT_ASPECT_TOL: f32 = 0.01;
/// A picture with fewer strong edges than this (of 62 x 62 on a 64-pixel grey copy) is flat.
pub const FLAT_EDGES: i64 = 60;
/// The close check's whole-frame correlation of edge maps must be at least this.
pub const C_MIN: f32 = 0.80;
/// ... and in every 8 x 8 block with detail.
pub const B_MIN: f32 = 0.60;
/// A block has detail when its edge map varies at least this much (grey levels).
pub(super) const DETAIL: f32 = 6.0;
/// Flat pictures need detail in at least this share of blocks (G4).
pub(super) const FLAT_DETAIL_SHARE: f32 = 0.70;
/// Mean colour (of 255) or saturation (of 1) further apart than this: "Colours changed".
/// 6 (card 319 v3 S1, was 12): JPEG re-saves at quality 60-95 and resizes move a channel's mean
/// by under 3 (measured in lookalike_tests), so a 6 shift is a real colour change.
pub(super) const COLOUR_DIFF: f32 = 6.0;
pub(super) const SAT_DIFF: f32 = 0.08;
/// The close check's working size (longest side, pixels).
pub(super) const WORK: u32 = 256;
/// At most this many close checks per pass, then the thread yields (H5).
pub const MAX_CHECKS: usize = 5000;

/// Suspects from the sketch hash; the AI neighbours (PR-c) will add [`TIER_AI`].
pub const TIER_SKETCH: i64 = 1;
pub const TIER_AI: i64 = 2;
/// Card 207: a picture linked to its identical set's representative (see [`search_pairs`]).
/// Checked like tier 1 (turn 0): two 64-bit hashes cannot tell two frames of a burst apart.
pub const TIER_IDENTICAL: i64 = 3;
/// `lookalike_pair.verdict`.
pub const WAITING: i64 = 0;
pub const SAME: i64 = 1;
pub const DIFFERENT: i64 = 2;

/// Index schema 11 (index.rs `migrate`).
pub const SCHEMA_V11: &str = "BEGIN;
    -- One sketch hash per thumbnail key. flat < 0: the 256-pixel thumbnail could not be read
    -- (hashed again when it is next made). searched = 0: not yet compared with the others.
    CREATE TABLE IF NOT EXISTS lookalike_hash(
        thumb TEXT PRIMARY KEY,
        phash INTEGER NOT NULL,
        dhash INTEGER NOT NULL,
        w INTEGER NOT NULL,
        h INTEGER NOT NULL,
        flat INTEGER NOT NULL,
        version INTEGER NOT NULL,
        searched INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX IF NOT EXISTS lookalike_hash_searched ON lookalike_hash(searched);
    -- Suspect pairs (a < b, thumbnail keys) and the close check's verdict. turn maps a onto b
    -- (turn_bits); reason: smaller, saved, colours, turned; or why not (burst, moved, flat...).
    CREATE TABLE IF NOT EXISTS lookalike_pair(
        a TEXT NOT NULL,
        b TEXT NOT NULL,
        turn INTEGER NOT NULL,
        tier INTEGER NOT NULL,
        version INTEGER NOT NULL DEFAULT 0,
        verdict INTEGER NOT NULL DEFAULT 0,
        reason TEXT,
        crop_pct INTEGER,
        -- The close check's correlation (the worst block's when rejected for it), for tuning.
        score REAL,
        PRIMARY KEY(a, b)
    );
    CREATE INDEX IF NOT EXISTS lookalike_pair_b ON lookalike_pair(b);
    CREATE INDEX IF NOT EXISTS lookalike_pair_verdict ON lookalike_pair(verdict);
    PRAGMA user_version = 11;
    COMMIT;";

/// Card 320: each picture's sub-seconds and picture-data hash (`decode::shot_marks`), read
/// once from the file when one of its pairs is checked. A row = read (NULLs: none found).
pub const SCHEMA_V15: &str = "BEGIN;
    CREATE TABLE IF NOT EXISTS lookalike_shot(
        thumb TEXT PRIMARY KEY,
        subsec TEXT,
        scan TEXT
    );
    PRAGMA user_version = 15;
    COMMIT;";

/// Card 319: the marks the best-copy ranking reads (`copy_marks::Marks`), on the same row. A
/// row read before 319 has `marks_version` NULL: the back-fill reads its header again.
pub const SCHEMA_V16_COLUMNS: [(&str, &str); 8] = [
    ("quality", "INTEGER"),
    ("software", "TEXT"),
    ("notes", "INTEGER"),
    ("date_changed", "INTEGER"),
    ("people", "TEXT"),
    ("rating", "INTEGER"),
    ("edited_name", "INTEGER"),
    ("marks_version", "INTEGER"),
];

/// Steps to schema 16: adds each of [`SCHEMA_V16_COLUMNS`] that `lookalike_shot` lacks. A column
/// already there (an index or kept copy stepped down by hand, which keeps the table) is kept, so
/// the step can run again, like index.rs's steps 13 and 14.
pub fn schema_v16(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    let have: std::collections::HashSet<String> =
        conn.prepare("SELECT name FROM pragma_table_info('lookalike_shot')")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut sql = String::from("BEGIN;");
    for (col, ty) in SCHEMA_V16_COLUMNS {
        if !have.contains(col) {
            sql.push_str(&format!("ALTER TABLE lookalike_shot ADD COLUMN {col} {ty};"));
        }
    }
    let r = conn.execute_batch(&(sql + "PRAGMA user_version = 16; COMMIT;"));
    if r.is_err() && !conn.is_autocommit() {
        // Leave nothing half-done: the next open tries the whole step again.
        let _ = conn.execute_batch("ROLLBACK;");
    }
    r
}

/// A picture's sketch: pHash (signs of the 8 x 8 lowest DCT frequencies of a 32 x 32 grey copy,
/// bit `v * 8 + u`, the DC bit always 0), dHash (64 bits), the thumbnail's shape and its count
/// of strong edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sketch {
    pub phash: u64,
    pub dhash: u64,
    pub w: u32,
    pub h: u32,
    pub flat: i64,
}

impl Sketch {
    pub fn is_flat(&self) -> bool {
        self.flat < FLAT_EDGES
    }
}

pub(super) fn resized(g: &GrayImage, w: u32, h: u32) -> GrayImage {
    imageops::resize(g, w, h, imageops::FilterType::Triangle)
}

/// The sketch of an upright grey picture (any size; production: the 256-pixel thumbnail).
pub fn sketch(g: &GrayImage) -> Sketch {
    // pHash: separable DCT, only the 8 lowest frequencies each way.
    let s = resized(g, 32, 32);
    let px = |x: usize, y: usize| s.get_pixel(x as u32, y as u32)[0] as f32;
    let mut cos = [[0f32; 32]; 8];
    for u in 0..8 {
        for x in 0..32 {
            cos[u][x] = (std::f32::consts::PI * (2 * x + 1) as f32 * u as f32 / 64.0).cos();
        }
    }
    let mut rows = [[0f32; 8]; 32]; // rows[y][u]
    for y in 0..32 {
        for u in 0..8 {
            rows[y][u] = (0..32).map(|x| px(x, y) * cos[u][x]).sum();
        }
    }
    let mut phash = 0u64;
    for v in 0..8 {
        for u in 0..8 {
            let c: f32 = (0..32).map(|y| rows[y][u] * cos[v][y]).sum();
            if (u, v) != (0, 0) && c > 0.0 {
                phash |= 1 << (v * 8 + u);
            }
        }
    }
    let d = resized(g, 9, 8);
    let mut dhash = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            if d.get_pixel(x + 1, y)[0] > d.get_pixel(x, y)[0] {
                dhash |= 1 << (y * 8 + x);
            }
        }
    }
    let e = resized(g, 64, 64);
    let p = |x: u32, y: u32| e.get_pixel(x, y)[0] as i32;
    let mut flat = 0;
    for y in 1..63 {
        for x in 1..63 {
            if (p(x + 1, y) - p(x - 1, y)).abs() + (p(x, y + 1) - p(x, y - 1)).abs() > 24 {
                flat += 1;
            }
        }
    }
    Sketch { phash, dhash, w: g.width(), h: g.height(), flat }
}

/// The sketch of a kept thumbnail's bytes (JPEG or PNG).
pub fn sketch_bytes(bytes: &[u8]) -> Option<Sketch> {
    image::load_from_memory(bytes).ok().map(|i| sketch(&i.to_luma8()))
}

/// A turn: bit 0 transpose (x and y swap), then bit 1 mirror left-right, bit 2 mirror top-bottom.
/// The 8 values are the 90-degree turns and mirrors.
pub type Turn = u8;

/// The pHash of the picture turned by `t`, from its pHash: a transpose swaps the frequencies, a
/// mirror flips the sign of the odd ones (cos(pi(2(31-x)+1)u/64) = (-1)^u cos(pi(2x+1)u/64)).
pub fn turn_bits(t: Turn, h: u64) -> u64 {
    let mut out = 0u64;
    for v in 0..8usize {
        for u in 0..8usize {
            let (su, sv) = if t & 1 != 0 { (v, u) } else { (u, v) };
            let mut bit = (h >> (sv * 8 + su)) & 1;
            if (u, v) != (0, 0) && ((t & 2 != 0 && !u.is_multiple_of(2)) ^ (t & 4 != 0 && !v.is_multiple_of(2))) {
                bit ^= 1;
            }
            out |= bit << (v * 8 + u);
        }
    }
    out
}

/// The turn that undoes `t`.
pub fn inverse(t: Turn) -> Turn {
    // A transpose with exactly one mirror is a quarter turn: its inverse swaps the mirrors.
    if t & 1 != 0 && (t & 6 == 2 || t & 6 == 4) { t ^ 6 } else { t }
}

/// `img` turned by `t`.
pub fn turn_image(img: &RgbImage, t: Turn) -> RgbImage {
    let mut out = if t & 1 != 0 { RgbImage::from_fn(img.height(), img.width(), |x, y| *img.get_pixel(y, x)) } else { img.clone() };
    if t & 2 != 0 {
        imageops::flip_horizontal_in_place(&mut out);
    }
    if t & 4 != 0 {
        imageops::flip_vertical_in_place(&mut out);
    }
    out
}

fn aspect_close(a: (u32, u32), b: (u32, u32), tol: f32) -> bool {
    let ra = a.0.max(1) as f32 / a.1.max(1) as f32;
    let rb = b.0.max(1) as f32 / b.1.max(1) as f32;
    (ra / rb - 1.0).abs() <= tol
}

/// Is `b` a suspect copy of `a` turned by `t`? The sketch rule of tier 1, with G4 for flat ones.
pub fn suspect(a: &Sketch, b: &Sketch, t: Turn) -> bool {
    let shape = if t & 1 != 0 { (a.h, a.w) } else { (a.w, a.h) };
    let flat = a.is_flat() || b.is_flat();
    let (bits, tol) = if flat { (FLAT_BITS, FLAT_ASPECT_TOL) } else { (NEAR_BITS, ASPECT_TOL) };
    (turn_bits(t, a.phash) ^ b.phash).count_ones() <= bits && aspect_close(shape, (b.w, b.h), tol)
}

/// The 9 parts of 7 bits (bits 1..=63; bit 0 is the DC bit, always 0).
const PARTS: usize = 9;
fn part(h: u64, k: usize) -> u64 {
    (h >> (1 + 7 * k)) & 0x7f
}

/// Tables of pHashes by each of their 9 parts: every stored hash within [`NEAR_BITS`] of a query
/// shares at least one part with it exactly.
pub struct Bands {
    hashes: Vec<u64>,
    tables: Vec<HashMap<u64, Vec<u32>>>,
}

impl Bands {
    pub fn new(hashes: Vec<u64>) -> Bands {
        let mut tables = vec![HashMap::<u64, Vec<u32>>::new(); PARTS];
        for (i, &h) in hashes.iter().enumerate() {
            for (k, t) in tables.iter_mut().enumerate() {
                t.entry(part(h, k)).or_default().push(i as u32);
            }
        }
        Bands { hashes, tables }
    }

    /// Indexes of the stored hashes at most `max` (<= [`NEAR_BITS`]) bits from `q`.
    pub fn near(&self, q: u64, max: u32) -> Vec<usize> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (k, t) in self.tables.iter().enumerate() {
            for &i in t.get(&part(q, k)).map(Vec::as_slice).unwrap_or(&[]) {
                if seen.insert(i) && (self.hashes[i as usize] ^ q).count_ones() <= max {
                    out.push(i as usize);
                }
            }
        }
        out.sort_unstable();
        out
    }
}

// ---- Close check (tier 3) ----

/// What the close check found.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// The same frame. `colours`: mean colour or saturation changed; `shift_pct`: how much of the
    /// frame the best fit cut off (a slight crop).
    Same { colours: bool, corr: f32, shift_pct: u32 },
    /// Not a copy, and why (for tuning): "edges", "moved", "flat".
    Different(&'static str, f32),
}

pub(super) struct Work {
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) edges: Vec<f32>,
}

pub(super) fn grey(img: &RgbImage) -> GrayImage {
    image::DynamicImage::ImageRgb8(img.clone()).to_luma8()
}

pub(super) fn edge_map(g: &GrayImage) -> Work {
    let (w, h) = (g.width() as usize, g.height() as usize);
    let p = |x: usize, y: usize| g.as_raw()[y * w + x] as f32;
    let mut edges = vec![0f32; w * h];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            edges[y * w + x] = ((p(x + 1, y) - p(x - 1, y)).abs() + (p(x, y + 1) - p(x, y - 1)).abs()) * 0.5;
        }
    }
    Work { w, h, edges }
}

/// Normalised correlation of `a` and `b` shifted by (dx, dy) (a(x, y) against b(x+dx, y+dy)),
/// over the part of the overlap `x0..x1, y0..y1` (in a's pixels). Also how much either varies.
pub(super) fn ncc(a: &Work, b: &Work, dx: i32, dy: i32, (x0, y0, x1, y1): (usize, usize, usize, usize)) -> (f32, f32) {
    // Only where both exist, so the loop needs no checks.
    let x0 = x0.max((-dx).max(0) as usize);
    let y0 = y0.max((-dy).max(0) as usize);
    let x1 = x1.min((b.w as i32 - dx).max(0) as usize);
    let y1 = y1.min((b.h as i32 - dy).max(0) as usize);
    if x1 <= x0 || y1 <= y0 {
        return (0.0, 0.0);
    }
    let (mut n, mut sa, mut sb, mut saa, mut sbb, mut sab) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
    for y in y0..y1 {
        let by = (y as i32 + dy) as usize;
        let ra = &a.edges[y * a.w + x0..y * a.w + x1];
        let start = by * b.w + (x0 as i32 + dx) as usize;
        let rb = &b.edges[start..start + ra.len()];
        for (&va, &vb) in ra.iter().zip(rb) {
            let (va, vb) = (va as f64, vb as f64);
            sa += va;
            sb += vb;
            saa += va * va;
            sbb += vb * vb;
            sab += va * vb;
        }
        n += ra.len() as f64;
    }
    if n < 4.0 {
        return (0.0, 0.0);
    }
    let va = (saa / n - (sa / n).powi(2)).max(0.0);
    let vb = (sbb / n - (sb / n).powi(2)).max(0.0);
    let spread = va.sqrt().max(vb.sqrt()) as f32;
    if va < 1e-6 || vb < 1e-6 {
        return (0.0, spread);
    }
    (((sab / n - sa / n * sb / n) / (va * vb).sqrt()) as f32, spread)
}

pub(super) fn overlap(a: &Work, b: &Work, dx: i32, dy: i32) -> (usize, usize, usize, usize) {
    let x0 = (-dx).max(0) as usize;
    let y0 = (-dy).max(0) as usize;
    let x1 = (a.w as i32).min(b.w as i32 - dx).max(0) as usize;
    let y1 = (a.h as i32).min(b.h as i32 - dy).max(0) as usize;
    (x0, y0, x1.max(x0), y1.max(y0))
}

/// How much one picture is zoomed against the other, as a percentage cut (about twice the zoom):
/// the left and right halves (and the top and bottom ones) each find their own best shift near
/// the whole picture's; a zoom moves them apart. A half with no detail stays at `at` (no zoom).
pub(super) fn zoom_pct(a: &Work, b: &Work, at: (i32, i32)) -> u32 {
    let half = |xr: (usize, usize), yr: (usize, usize)| -> (i32, i32) {
        let score = |sx: i32, sy: i32| -> Option<f32> {
            let (x0, y0, x1, y1) = overlap(a, b, sx, sy);
            let r = (x0.max(xr.0), y0.max(yr.0), x1.min(xr.1), y1.min(yr.1));
            (r.2 > r.0 + 8 && r.3 > r.1 + 8).then(|| ncc(a, b, sx, sy, r).0)
        };
        let mut best = (at.0, at.1, score(at.0, at.1).unwrap_or(f32::MIN));
        for sy in at.1 - 3..=at.1 + 3 {
            for sx in at.0 - 3..=at.0 + 3 {
                if let Some(c) = score(sx, sy).filter(|c| *c > best.2) {
                    best = (sx, sy, c);
                }
            }
        }
        (best.0, best.1)
    };
    let (w, h) = (a.w, a.h);
    let (l, r) = (half((0, w / 2), (0, h)), half((w / 2, w), (0, h)));
    let (t, d) = (half((0, w), (0, h / 2)), half((0, w), (h / 2, h)));
    // One pixel apart is resampling noise, not a zoom.
    let zx = (r.0 - l.0).unsigned_abs().saturating_sub(1) as f32 / (w.max(2) as f32 / 2.0);
    let zy = (d.1 - t.1).unsigned_abs().saturating_sub(1) as f32 / (h.max(2) as f32 / 2.0);
    (zx.max(zy) * 200.0).round() as u32
}

fn best_shift(a: &Work, b: &Work, around: (i32, i32), r: i32) -> (i32, i32, f32) {
    let mut best = (around.0, around.1, f32::MIN);
    for dy in around.1 - r..=around.1 + r {
        for dx in around.0 - r..=around.0 + r {
            let (c, _) = ncc(a, b, dx, dy, overlap(a, b, dx, dy));
            if c > best.2 {
                best = (dx, dy, c);
            }
        }
    }
    best
}

pub(super) fn colour_stats(img: &RgbImage) -> [f32; 4] {
    let mut s = [0f64; 4];
    for p in img.pixels() {
        let [r, g, b] = p.0.map(f64::from);
        s[0] += r;
        s[1] += g;
        s[2] += b;
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        s[3] += if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
    }
    let n = img.pixels().len().max(1) as f64;
    s.map(|v| (v / n) as f32)
}

/// The same-frame close check: is `b` the picture `a` turned by `t` (from the search), maybe
/// smaller, saved again, with colours changed or shifted a little? Both are upright thumbnails
/// (production: the 1024-pixel ones). `flat`: either is flat (G4).
pub fn same_frame(a: &RgbImage, b: &RgbImage, t: Turn, flat: bool) -> Verdict {
    let a = turn_image(a, t);
    let (aw, ah) = a.dimensions();
    let s = WORK as f32 / aw.max(ah).max(1) as f32;
    let (w, h) = (((aw as f32 * s).round() as u32).max(16), ((ah as f32 * s).round() as u32).max(16));
    let tri = imageops::FilterType::Triangle;
    let (ca, cb) = (imageops::resize(&a, w, h, tri), imageops::resize(b, w, h, tri));
    let (ga, gb) = (grey(&ca), grey(&cb));
    // Coarse (a quarter of the size, shifts up to 4 pixels = 6%), then fine around it.
    let (qa, qb) = (edge_map(&resized(&ga, w / 4, h / 4)), edge_map(&resized(&gb, w / 4, h / 4)));
    let (cx, cy, _) = best_shift(&qa, &qb, (0, 0), 4);
    let (fa, fb) = (edge_map(&ga), edge_map(&gb));
    // One coarse pixel is 4 fine ones: +-3 covers it and its neighbours' halves.
    let (dx, dy, corr) = best_shift(&fa, &fb, (cx * 4, cy * 4), 3);
    if corr < C_MIN {
        return Verdict::Different("edges", corr);
    }
    // Block check: every 8 x 8 block of the overlap with detail must agree too.
    let (x0, y0, x1, y1) = overlap(&fa, &fb, dx, dy);
    let (mut detailed, mut worst) = (0, 1f32);
    for by in 0..8 {
        for bx in 0..8 {
            let r = (x0 + (x1 - x0) * bx / 8, y0 + (y1 - y0) * by / 8, x0 + (x1 - x0) * (bx + 1) / 8, y0 + (y1 - y0) * (by + 1) / 8);
            let (c, spread) = ncc(&fa, &fb, dx, dy, r);
            if spread >= DETAIL {
                detailed += 1;
                worst = worst.min(c);
            }
        }
    }
    if worst < B_MIN {
        return Verdict::Different("moved", worst);
    }
    if flat && (detailed as f32) < FLAT_DETAIL_SHARE * 64.0 {
        return Verdict::Different("flat", corr);
    }
    let (sa, sb) = (colour_stats(&ca), colour_stats(&cb));
    let colours = (0..3).any(|i| (sa[i] - sb[i]).abs() > COLOUR_DIFF) || (sa[3] - sb[3]).abs() > SAT_DIFF;
    let kept = ((x1 - x0) * (y1 - y0)) as f32 / (w * h) as f32;
    // A cut on all sides, scaled back up, barely shifts the picture: its halves move apart instead
    // (card 319 review round 2), so the larger of the two is the cut.
    let cut = (((1.0 - kept) * 100.0).round().max(0.0) as u32).max(zoom_pct(&fa, &fb, (dx, dy)));
    Verdict::Same { colours, corr, shift_pct: cut }
}

/// G3: two camera shots taken at different times are different shots (a burst), never copies.
/// `taken` is the EXIF time ("2024-07-14T19:05:33[+01:00]"), only for pictures with camera
/// details. Compared to the second: what follows is the time zone, not sub-seconds (card 320).
pub fn different_shots(a: Option<&str>, b: Option<&str>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return false };
    a.get(..19).unwrap_or(a) != b.get(..19).unwrap_or(b)
}

/// Sub-seconds compared as a fraction: "0480" is "048" (an editor that drops a trailing 0 has
/// not made a different shot).
pub fn same_fraction(a: &str, b: &str) -> bool {
    a.trim_end_matches('0') == b.trim_end_matches('0')
}

/// What G3 knows about one picture (card 320).
#[derive(Clone, Debug, Default)]
pub struct Shot {
    /// The EXIF taken time, with or without camera details.
    pub taken: Option<String>,
    /// Make or model is set.
    pub camera: bool,
    /// SubSecTimeOriginal (digits).
    pub subsec: Option<String>,
    /// Hash of the compressed picture data (JPEG only).
    pub scan: Option<String>,
}

/// G3's answer for a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Nothing says they are different shots: the close check decides.
    Check,
    /// Camera shots taken in different seconds: different shots, not look-alikes.
    Burst,
    /// Different picture data taken a moment apart (other sub-seconds in the same second, or
    /// another time without camera details): if the close check finds them alike, they are
    /// "moment" (Taken a moment apart, James 10 Dec), never "saved" and never ticked for the Bin.
    Moment,
}

/// G3 (card 320). Identical picture data is always the same picture saved again, whatever its
/// EXIF says (9 such copies carry rewritten dates).
pub fn gate(a: &Shot, b: &Shot) -> Gate {
    if let (Some(x), Some(y)) = (&a.scan, &b.scan)
        && x == y
    {
        return Gate::Check;
    }
    fn cam(s: &Shot) -> Option<&str> {
        s.taken.as_deref().filter(|_| s.camera)
    }
    if different_shots(cam(a), cam(b)) {
        return Gate::Burst;
    }
    let (Some(ta), Some(tb)) = (a.taken.as_deref(), b.taken.as_deref()) else { return Gate::Check };
    let (sa, sb) = (ta.get(..19).unwrap_or(ta), tb.get(..19).unwrap_or(tb));
    if sa == sb {
        return match (&a.subsec, &b.subsec) {
            (Some(x), Some(y)) if !same_fraction(x, y) => Gate::Moment,
            _ => Gate::Check,
        };
    }
    // Other times without camera details: only with picture data known to differ.
    if a.scan.is_some() && b.scan.is_some() { Gate::Moment } else { Gate::Check }
}

// ---- The index ----

/// Keeps a thumbnail's sketch (None: its thumbnail could not be read), to be searched.
pub fn put(ix: &Index, thumb: &str, s: Option<&Sketch>) -> rusqlite::Result<()> {
    let s = s.copied().unwrap_or(Sketch { phash: 0, dhash: 0, w: 0, h: 0, flat: -1 });
    ix.conn().execute(
        "INSERT OR REPLACE INTO lookalike_hash(thumb, phash, dhash, w, h, flat, version, searched) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
        params![thumb, s.phash as i64, s.dhash as i64, s.w, s.h, s.flat, HASH_VERSION],
    )?;
    Ok(())
}

/// Up to `n` thumbnail keys of pictures (not videos) with no sketch at this version.
pub fn todo(ix: &Index, n: usize) -> rusqlite::Result<Vec<String>> {
    let mut s = ix.conn().prepare(
        "SELECT DISTINCT p.thumb FROM photos p LEFT JOIN lookalike_hash h ON h.thumb = p.thumb
         WHERE p.thumb IS NOT NULL AND p.media LIKE 'image/%' AND (h.thumb IS NULL OR h.version < ?1) LIMIT ?2",
    )?;
    s.query_map(params![HASH_VERSION, n as i64], |r| r.get(0))?.collect()
}

/// Back-fill: sketches up to `n` pictures from their 256-pixel thumbnails (`thumb256`: the
/// file of a key, None when it is not kept). Returns how many it looked at. Every one is
/// written as soon as it is made, so a restart carries on where it stopped.
pub fn backfill(ix: &Index, thumb256: &dyn Fn(&str) -> Option<std::path::PathBuf>, n: usize) -> rusqlite::Result<usize> {
    let keys = todo(ix, n)?;
    for k in &keys {
        let s = thumb256(k).and_then(|f| std::fs::read(f).ok()).and_then(|b| sketch_bytes(&b));
        put(ix, k, s.as_ref())?;
    }
    Ok(keys.len())
}

fn row_sketch(r: &rusqlite::Row) -> rusqlite::Result<(String, Sketch, bool)> {
    Ok((
        r.get(0)?,
        Sketch { phash: r.get::<_, i64>(1)? as u64, dhash: r.get::<_, i64>(2)? as u64, w: r.get(3)?, h: r.get(4)?, flat: r.get(5)? },
        r.get::<_, i64>(6)? == 0,
    ))
}

/// Sketches searched per step at most (card 206: the index is held for one step).
pub const SEARCH_BATCH: usize = 256;
/// Suspect pairs kept per step at most: a step stops after the sketch that reached it (thousands
/// of copies of one scene would otherwise make one sketch a step of thousands of pairs each).
pub const SEARCH_PAIRS: usize = 20_000;

/// Compares every sketch not yet searched with all the others (the 8 turns) and keeps the
/// suspect pairs, step by step. Returns how many sketches it searched. (The worker runs one
/// step at a time: [`Photos::lookalike_step`].)
#[cfg(test)]
pub fn search(ix: &Index) -> rusqlite::Result<usize> {
    let mut n = 0;
    loop {
        match search_step(ix, SEARCH_BATCH, SEARCH_PAIRS)? {
            0 => return Ok(n),
            k => n += k,
        }
    }
}

/// One step of [`search`]: up to `max_new` sketches not yet searched, compared with all the
/// others, stopping early once `max_pairs` pairs were found; their pairs kept and they marked
/// searched in one transaction. Finds the same pairs as one search of everything. Returns how
/// many sketches it searched. (The worker runs the three parts with the index let go during the
/// comparing: [`Photos::lookalike_step`].)
#[cfg(test)]
pub fn search_step(ix: &Index, max_new: usize, max_pairs: usize) -> rusqlite::Result<usize> {
    let all = search_load(ix)?;
    let (pairs, done) = search_pairs(&all, max_new, max_pairs);
    search_save(ix, &pairs, &done)?;
    Ok(done.len())
}

/// Every sketch that can be searched: key, sketch, not yet searched.
pub type SearchRows = Vec<(String, Sketch, bool)>;
/// A suspect pair found by a search step: a < b, the turn mapping a onto b, the tier.
pub type SearchPair = (String, String, Turn, i64);
/// A sketch a search step searched (its key and the sketch compared).
pub type Searched = (String, Sketch);

/// Reads the sketches for a search step: all of them when one is not yet searched, else none
/// (card 552). `searched` is on the sketch's own row, so a new sketch can't be there without it.
pub fn search_load(ix: &Index) -> rusqlite::Result<SearchRows> {
    let new = "SELECT EXISTS(SELECT 1 FROM lookalike_hash WHERE searched = 0 AND flat >= 0 AND version = ?1)";
    if !ix.conn().prepare_cached(new)?.query_row([HASH_VERSION], |r| r.get::<_, bool>(0))? {
        return Ok(Vec::new());
    }
    let mut s = ix.conn().prepare_cached("SELECT thumb, phash, dhash, w, h, flat, searched FROM lookalike_hash WHERE flat >= 0 AND version = ?1")?;
    s.query_map([HASH_VERSION], row_sketch)?.collect()
}

fn ordered(x: &str, y: &str, t: Turn, tier: i64) -> SearchPair {
    // Kept with a < b; the turn maps a onto b.
    if x < y { (x.to_string(), y.to_string(), t, tier) } else { (y.to_string(), x.to_string(), inverse(t), tier) }
}

/// The comparing of a search step, with no index needed: the suspect pairs of up to `max_new`
/// new sketches, and the sketches it searched.
///
/// Identical sketches (card 207): sketches equal in every field (pHash, dHash, the 256-pixel
/// thumbnail's width and height in pixels, its edge count) form one identical set; exact copies
/// of a picture always do. Only the set's representative (its lowest key among all sketches)
/// takes part in the band search; every other member gets one pair, with the representative
/// ([`TIER_IDENTICAL`]). So 3000 copies of a scene make about 3000 pairs, not 4.5 million. A new
/// representative (a copy with a lower key came later) also links to the set's lowest searched
/// member, which keeps the set joined; with nothing added in between that pair is one a member
/// already made, so small steps still find exactly the pairs of one search of everything.
pub fn search_pairs(all: &SearchRows, max_new: usize, max_pairs: usize) -> (Vec<SearchPair>, Vec<Searched>) {
    let (mut pairs, mut done) = (Vec::new(), Vec::new());
    if !all.iter().any(|(_, _, new)| *new) {
        return (pairs, done);
    }
    // Per identical set: its representative and its lowest-key member already searched.
    let mut rep: HashMap<Sketch, usize> = HashMap::new();
    let mut old: HashMap<Sketch, usize> = HashMap::new();
    for (i, (k, s, new)) in all.iter().enumerate() {
        let r = rep.entry(*s).or_insert(i);
        if *k < all[*r].0 {
            *r = i;
        }
        if !new {
            let o = old.entry(*s).or_insert(i);
            if *k < all[*o].0 {
                *o = i;
            }
        }
    }
    let mut reps: Vec<usize> = rep.values().copied().collect();
    reps.sort_unstable();
    let bands = Bands::new(reps.iter().map(|&i| all[i].1.phash).collect());
    for (i, (key, a, _)) in all.iter().enumerate().filter(|(_, (_, _, new))| *new) {
        if done.len() >= max_new || (!done.is_empty() && pairs.len() >= max_pairs) {
            break;
        }
        done.push((key.clone(), *a));
        let r = rep[a];
        if r != i {
            pairs.push(ordered(key, &all[r].0, 0, TIER_IDENTICAL));
            continue;
        }
        if let Some(&o) = old.get(a) {
            pairs.push(ordered(key, &all[o].0, 0, TIER_IDENTICAL));
        }
        for t in 0..8u8 {
            for j in bands.near(turn_bits(t, a.phash), NEAR_BITS) {
                let (other, b, _) = &all[reps[j]];
                if other == key || !suspect(a, b, t) {
                    continue;
                }
                pairs.push(ordered(key, other, t, TIER_SKETCH));
            }
        }
    }
    (pairs, done)
}

/// Keeps a step's pairs and marks its sketches searched, in one transaction. A sketch made
/// again meanwhile (another hash) stays new, to be searched again.
pub fn search_save(ix: &Index, pairs: &[SearchPair], done: &[Searched]) -> rusqlite::Result<()> {
    if done.is_empty() {
        return Ok(());
    }
    let tx = ix.conn().unchecked_transaction()?;
    {
        let mut add = tx.prepare_cached("INSERT OR IGNORE INTO lookalike_pair(a, b, turn, tier) VALUES(?1, ?2, ?3, ?4)")?;
        for (x, y, turn, tier) in pairs {
            add.execute(params![x, y, turn, tier])?;
        }
        let mut mark = tx.prepare_cached("UPDATE lookalike_hash SET searched = 1 WHERE thumb = ?1 AND phash = ?2 AND dhash = ?3 AND version = ?4")?;
        for (k, s) in done {
            mark.execute(params![k, s.phash as i64, s.dhash as i64, HASH_VERSION])?;
        }
    }
    tx.commit()
}

/// A suspect pair waiting for the close check.
#[derive(Clone, Debug)]
pub struct Pending {
    pub a: String,
    pub b: String,
    pub turn: Turn,
    pub tier: i64,
    pub flat: bool,
}

/// Up to `n` pairs not yet checked at this check version (oldest first).
pub fn pending(ix: &Index, n: usize) -> rusqlite::Result<Vec<Pending>> {
    let mut s = ix.conn().prepare(
        "SELECT p.a, p.b, p.turn, p.tier, MIN(ha.flat, hb.flat) FROM lookalike_pair p
         JOIN lookalike_hash ha ON ha.thumb = p.a JOIN lookalike_hash hb ON hb.thumb = p.b
         WHERE (p.verdict = ?3 OR p.version < ?1) ORDER BY p.rowid LIMIT ?2",
    )?;
    // Same set as `not_final_sql()` (aliased table here).
    s.query_map(params![CHECK_VERSION, n as i64, WAITING], |r| {
        Ok(Pending { a: r.get(0)?, b: r.get(1)?, turn: r.get::<_, i64>(2)? as u8, tier: r.get(3)?, flat: r.get::<_, i64>(4)? < FLAT_EDGES })
    })?
    .collect()
}

/// Keeps the close check's verdict for a pair.
pub fn decide(ix: &Index, a: &str, b: &str, verdict: i64, reason: &str, crop_pct: u32, score: f32) -> rusqlite::Result<()> {
    ix.conn().execute(
        "UPDATE lookalike_pair SET verdict = ?3, reason = ?4, crop_pct = ?5, version = ?6, score = ?7 WHERE a = ?1 AND b = ?2",
        params![a, b, verdict, reason, crop_pct, CHECK_VERSION, score as f64],
    )?;
    Ok(())
}

/// [`decide`], only while the pair still waits: a check that began before another one finished the
/// pair never writes over that answer. (Call it with the index held: look and write are one.)
pub fn decide_waiting(ix: &Index, p: &Pending, verdict: i64, reason: &str, crop_pct: u32, score: f32) -> rusqlite::Result<()> {
    let sql = format!("SELECT EXISTS(SELECT 1 FROM lookalike_pair WHERE a = ?1 AND b = ?2 AND {})", not_final_sql());
    if ix.conn().query_row(&sql, params![p.a, p.b], |r| r.get::<_, bool>(0))? {
        decide(ix, &p.a, &p.b, verdict, reason, crop_pct, score)?;
    }
    Ok(())
}

/// For G3 and the labels: the EXIF time of a thumbnail's picture when it has camera details,
/// and its pixel count.
pub fn facts(ix: &Index, thumb: &str) -> rusqlite::Result<(Option<String>, Dims)> {
    Ok(ix
        .conn()
        .query_row(
            "SELECT CASE WHEN make IS NOT NULL OR model IS NOT NULL THEN taken END, COALESCE(width, 0), COALESCE(height, 0)
             FROM photos WHERE thumb = ?1 LIMIT 1",
            [thumb],
            |r| Ok((r.get(0)?, (r.get::<_, i64>(1)?.max(0) as u64, r.get::<_, i64>(2)?.max(0) as u64))),
        )
        .optional()?
        .unwrap_or((None, (0, 0))))
}

/// G3's facts for a thumbnail's picture: its path (None: no picture uses it) and what the
/// index knows, with the sub-seconds and picture hash when `lookalike_shot` has them (`read`).
pub fn shot(ix: &Index, thumb: &str) -> rusqlite::Result<(Option<String>, Shot, bool)> {
    let row = ix
        .conn()
        .query_row(
            "SELECT p.path, p.taken, p.make IS NOT NULL OR p.model IS NOT NULL, s.thumb IS NOT NULL, s.subsec, s.scan
             FROM photos p LEFT JOIN lookalike_shot s ON s.thumb = p.thumb WHERE p.thumb = ?1 LIMIT 1",
            [thumb],
            |r| Ok((r.get(0)?, Shot { taken: r.get(1)?, camera: r.get(2)?, subsec: r.get(4)?, scan: r.get(5)? }, r.get(3)?)),
        )
        .optional()?;
    Ok(row.map(|(p, s, read)| (Some(p), s, read)).unwrap_or((None, Shot::default(), false)))
}

/// Keeps a picture's marks after a SUCCESSFUL read of its file (card 319; a failed read stores
/// nothing, so a NULL here always means "not recorded in the file"). Only the marks columns are
/// written; `subsec`/`scan` belong to card 320 and are set only when no row exists yet and
/// `whole` (the file was read whole, as `shot_of` does), never replaced. `edited` = the file
/// name ends in -edited / _edited.
pub fn marks_save(ix: &Index, thumb: &str, m: &super::copy_marks::Marks, edited: bool, whole: bool) -> rusqlite::Result<()> {
    let people = m.people.as_ref().map(|p| serde_json::to_string(p).unwrap_or_default());
    let tx = ix.conn().unchecked_transaction()?;
    if whole {
        tx.execute("INSERT OR IGNORE INTO lookalike_shot(thumb, subsec, scan) VALUES(?1, ?2, ?3)", params![thumb, m.subsec, m.scan])?;
    }
    tx.execute(
        "UPDATE lookalike_shot SET quality = ?2, software = ?3, notes = ?4, date_changed = ?5, people = ?6, rating = ?7,
         edited_name = ?8, marks_version = ?9 WHERE thumb = ?1",
        params![thumb, m.quality, m.software, m.notes, m.date_changed, people, m.rating, edited, super::copy_marks::MARKS_VERSION],
    )?;
    tx.commit()
}

/// Thumbs in confirmed same-picture pairs whose marks are missing or older than
/// `copy_marks::MARKS_VERSION` (the back-fill's next `limit`), with a path and whether a
/// `lookalike_shot` row exists (card 320 read it). Pairs whose thumb no picture uses are left
/// out before the limit, so they never stall the queue.
pub fn marks_stale(ix: &Index, limit: usize) -> rusqlite::Result<Vec<(String, String, bool)>> {
    let mut s = ix.conn().prepare(
        "SELECT h.thumb, (SELECT path FROM photos p WHERE p.thumb = h.thumb ORDER BY path LIMIT 1), s.thumb IS NOT NULL
         FROM (SELECT a AS thumb FROM lookalike_pair WHERE verdict = ?1 UNION SELECT b FROM lookalike_pair WHERE verdict = ?1) h
         LEFT JOIN lookalike_shot s ON s.thumb = h.thumb
         WHERE (s.thumb IS NULL OR s.marks_version IS NULL OR s.marks_version < ?2)
           AND EXISTS(SELECT 1 FROM photos p WHERE p.thumb = h.thumb) LIMIT ?3",
    )?;
    let rows =
        s.query_map(params![SAME, super::copy_marks::MARKS_VERSION, limit as i64], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?, r.get(2)?)))?;
    Ok(rows.filter_map(Result::ok).filter_map(|(t, p, has)| Some((t, p?, has))).collect())
}

/// Failed reads of one picture before the back-fill leaves it until the next start.
pub const MARKS_TRIES: u32 = 3;

/// One back-fill batch (card 319): up to `n` stale pictures, `read(path, whole)` = the file's
/// bytes (`whole`: no row yet, read it like `shot_of`; else the header). A failed or empty read
/// writes nothing and counts a try in `tries` (left alone after [`MARKS_TRIES`]). Stops when
/// `stopped`. The index is locked only to query and to store. Returns the pictures tried.
pub fn backfill_marks_batch(
    db: &std::sync::Mutex<Index>,
    tries: &std::sync::Mutex<std::collections::HashMap<String, u32>>,
    n: usize,
    stopped: &dyn Fn() -> bool,
    read: &dyn Fn(&str, bool) -> std::io::Result<Vec<u8>>,
) -> usize {
    let lock = || db.lock().unwrap_or_else(|e| e.into_inner());
    let tries_of = || tries.lock().unwrap_or_else(|e| e.into_inner());
    let skip: std::collections::HashSet<String> = tries_of().iter().filter(|e| *e.1 >= MARKS_TRIES).map(|e| e.0.clone()).collect();
    let todo = marks_stale(&lock(), n + skip.len()).unwrap_or_default();
    let mut tried = 0;
    for (thumb, path, has_row) in todo.iter().filter(|t| !skip.contains(&t.0)).take(n) {
        if stopped() {
            break;
        }
        tried += 1;
        // A header read that hit the cap before the picture data is read again whole (the EXIF
        // or XMP may come later: HEIC, PNG, a big XMP), never stored as "not recorded".
        let got = match read(path, !has_row) {
            Ok(buf) if *has_row && buf.len() as u64 >= super::copy_marks::HEADER_CAP && !super::copy_marks::header_complete(&buf) => read(path, true),
            r => r,
        };
        let saved = match got {
            Ok(buf) if !buf.is_empty() => {
                let m = super::copy_marks::copy_marks(&buf);
                let edited = super::copy_marks::edited_name(path);
                marks_save(&lock(), thumb, &m, edited, !has_row).is_ok()
            }
            _ => false,
        };
        if saved {
            tries_of().remove(thumb);
        } else {
            *tries_of().entry(thumb.clone()).or_default() += 1;
        }
    }
    tried
}

/// The label of a confirmed pair: "turned", "colours", "smaller" (one has under 80% of the
/// other's pixels) or "saved" (saved again).
/// A picture's width and height in pixels (0 when unknown).
pub type Dims = (u64, u64);

/// Two shapes further apart than this are not the same framing (0.5%).
pub const FRAMING_TOL: f64 = 0.005;
/// The most a "saved" pair may be cut or zoomed (percent, after rounding): resampling noise only.
pub const SAVED_CUT_MAX: u32 = 1;

/// Evidence two pictures have the same framing, needed before a pair is called "saved" again
/// (card 319 review round 2, James 10 Dec: erring towards "cropped" keeps the copy): both sizes
/// known, the same shape within [`FRAMING_TOL`], each side scaled by the same factor (the same
/// size, or a uniform resize) and no cut or zoom beyond [`SAVED_CUT_MAX`].
pub fn same_framing(a: Dims, b: Dims, cut_pct: u32) -> bool {
    if a.0 == 0 || a.1 == 0 || b.0 == 0 || b.1 == 0 || cut_pct > SAVED_CUT_MAX {
        return false;
    }
    let (sx, sy) = (b.0 as f64 / a.0 as f64, b.1 as f64 / a.1 as f64);
    (sx / sy - 1.0).abs() <= FRAMING_TOL
}

pub fn reason(turn: Turn, colours: bool, pixels: (u64, u64)) -> &'static str {
    let (lo, hi) = (pixels.0.min(pixels.1), pixels.0.max(pixels.1));
    if turn != 0 {
        "turned"
    } else if colours {
        "colours"
    } else if hi > 0 && (lo as f64) < 0.8 * hi as f64 {
        "smaller"
    } else {
        "saved"
    }
}

/// Forgets sketches and pairs of thumbnail keys no picture uses any more (with the unused-
/// thumbnail sweep).
pub fn sweep(ix: &Index) -> rusqlite::Result<()> {
    ix.conn().execute_batch(
        "DELETE FROM lookalike_hash WHERE thumb NOT IN (SELECT thumb FROM photos WHERE thumb IS NOT NULL);
         DELETE FROM lookalike_pair WHERE a NOT IN (SELECT thumb FROM lookalike_hash) OR b NOT IN (SELECT thumb FROM lookalike_hash);
         DELETE FROM lookalike_shot WHERE thumb NOT IN (SELECT thumb FROM lookalike_hash);",
    )
}

/// How the work stands: sketches made / pictures, pairs waiting / confirmed (the route's
/// "Still checking", card #199 PR-b).
#[cfg_attr(not(test), allow(dead_code))]
pub fn counts(ix: &Index) -> rusqlite::Result<[i64; 4]> {
    ix.conn().query_row(
        &format!(
            "SELECT (SELECT COUNT(*) FROM lookalike_hash WHERE version = ?1),
                (SELECT COUNT(DISTINCT thumb) FROM photos WHERE thumb IS NOT NULL AND media LIKE 'image/%'),
                (SELECT COUNT(*) FROM lookalike_pair WHERE {waiting}),
                (SELECT COUNT(*) FROM lookalike_pair WHERE {same})",
            waiting = not_final_sql(),
            same = final_sql(SAME)
        ),
        [HASH_VERSION],
        |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
    )
}

pub(super) fn load_rgb(f: &Path) -> Option<RgbImage> {
    image::open(f).ok().map(|i| i.to_rgb8())
}

// ---- The worker step (on the shared low-priority thread, after faces and before AI tags) ----

/// Sketches made per step of the back-fill.
const BACKFILL_BATCH: usize = 32;

impl Photos {
    /// Sketches a thumbnail just kept (its 256-pixel copy is read back).
    pub(super) fn sketch_thumb(&self, key: &str) {
        let s = self.thumb_file(key, super::decode::SIZES[0]).and_then(|(f, _)| std::fs::read(f).ok()).and_then(|b| sketch_bytes(&b));
        let _ = put(&self.db(), key, s.as_ref());
    }

    /// One step of look-alike work: back-fill, search, close checks. True when it did something
    /// (the caller looks again instead of sleeping).
    pub(super) fn lookalike_step(&self) -> bool {
        // One step at a time (tests run steps beside the worker): a step never keeps pairs or answers
        // it worked out from what another one has finished since.
        let _one = self.lookalike_steps.lock().unwrap_or_else(|e| e.into_inner());
        let thumb256 = |k: &str| self.thumb_file(k, super::decode::SIZES[0]).map(|(f, _)| f);
        // Small batches: the index is held while they are read (about a millisecond each).
        if self.with_db(|ix| backfill(ix, &thumb256, BACKFILL_BATCH)).unwrap_or(0) > 0 {
            return true;
        }
        // The search compares with the index let go: only reading the sketches and keeping a
        // step's pairs hold it (card 206: the photo list answers in between).
        let all = self.with_db(search_load).unwrap_or_default();
        let (pairs, done) = search_pairs(&all, SEARCH_BATCH, SEARCH_PAIRS);
        if !done.is_empty() {
            // An error is not "did something": the worker sleeps instead of spinning.
            return self.with_db(|ix| search_save(ix, &pairs, &done)).is_ok();
        }
        // Tier 2 and its crop search run only while AI tags are on (with them off nothing changes).
        let ai = self.tags_on();
        if ai && self.lookalike_ai_step() {
            return true;
        }
        let mut did = false;
        for p in self.with_db(|ix| pending(ix, MAX_CHECKS)).unwrap_or_default() {
            if self.stopped() || self.queued() != (0, 0) {
                break;
            }
            if p.tier == TIER_AI && !ai {
                continue;
            }
            if self.check_pair(&p) {
                did = true;
            }
        }
        // Card 319: last, the best-copy marks of pictures confirmed before 319 (header reads).
        if !did && !self.stopped() && self.queued() == (0, 0) {
            did = self.backfill_marks(BACKFILL_BATCH) > 0;
        }
        did
    }

    /// Checks one suspect pair; false when a 1024-pixel thumbnail is not kept (it waits).
    pub(super) fn check_pair(&self, p: &Pending) -> bool {
        let big = super::decode::SIZES[super::decode::SIZES.len() - 1];
        let (Some((fa, _)), Some((fb, _))) = (self.thumb_file(&p.a, big), self.thumb_file(&p.b, big)) else { return false };
        let ((_, pa), (_, pb)) = self.with_db(|ix| (facts(ix, &p.a).unwrap_or_default(), facts(ix, &p.b).unwrap_or_default()));
        let (sa, sb) = (self.shot_of(&p.a), self.shot_of(&p.b));
        let g = gate(&sa, &sb);
        let decided = if g == Gate::Burst {
            (DIFFERENT, "burst", 0, 0.0)
        } else if p.tier == TIER_AI {
            let (Some(a), Some(b)) = (load_rgb(&fa), load_rgb(&fb)) else { return false };
            match super::lookalike_ai::crop_search(&a, &b, p.flat) {
                (t, Verdict::Same { colours, shift_pct, corr }) => {
                    let bw = colours && super::lookalike_ai::mono(&a) != super::lookalike_ai::mono(&b);
                    (SAME, super::lookalike_ai::crop_reason(t, colours, bw, shift_pct, (pa, pb)), shift_pct, corr)
                }
                (_, Verdict::Different(why, score)) => (DIFFERENT, why, 0, score),
            }
        } else {
            let (Some(a), Some(b)) = (load_rgb(&fa), load_rgb(&fb)) else { return false };
            match same_frame(&a, &b, p.turn, p.flat) {
                Verdict::Same { colours, shift_pct, corr } => {
                    // A cut of 5% or more is a crop, not a re-save (card 319, James 10 Dec).
                    let bw = colours && super::lookalike_ai::mono(&a) != super::lookalike_ai::mono(&b);
                    (SAME, super::lookalike_ai::crop_reason(p.turn, colours, bw, shift_pct, (pa, pb)), shift_pct, corr)
                }
                Verdict::Different(why, score) => (DIFFERENT, why, 0, score),
            }
        };
        // Separate photos taken a moment apart stay look-alikes, never "saved again" (card 320).
        let reason = if g == Gate::Moment && decided.0 == SAME { "moment" } else { decided.1 };
        let _ = self.with_db(|ix| decide_waiting(ix, p, decided.0, reason, decided.2, decided.3));
        true
    }

    /// G3's facts for a thumbnail's picture; its sub-seconds and picture hash are read from the
    /// file the first time (kept in `lookalike_shot`, the index let go while reading).
    fn shot_of(&self, thumb: &str) -> Shot {
        let (path, mut s, read) = self.with_db(|ix| shot(ix, thumb)).unwrap_or((None, Shot::default(), false));
        if read {
            return s;
        }
        let Some(path) = path else { return s };
        let Some(f) = self.store.open_safe(&path) else { return s };
        let mut buf = Vec::new();
        if std::io::Read::read_to_end(&mut std::io::Read::take(f, super::MAX_FILE), &mut buf).is_err() {
            return s;
        }
        // Card 319: one read gives the ranking's marks too.
        let m = super::copy_marks::copy_marks(&buf);
        (s.subsec, s.scan) = (m.subsec.clone(), m.scan.clone());
        let edited = super::copy_marks::edited_name(&path);
        let _ = self.with_db(|ix| marks_save(ix, thumb, &m, edited, true));
        s
    }

    /// Card 319 back-fill (the low-priority worker): reads up to `n` stale pictures' marks
    /// ([`backfill_marks_batch`]: a header read capped at `copy_marks::HEADER_CAP` when card 320
    /// already has the row, else the file up to `MAX_FILE` like `shot_of`). 0 = nothing to try.
    pub fn backfill_marks(&self, n: usize) -> usize {
        let read = |path: &str, whole: bool| -> std::io::Result<Vec<u8>> {
            let f = self.store.open_safe(path).ok_or_else(|| std::io::Error::other("cannot open"))?;
            let cap = if whole { super::MAX_FILE } else { super::copy_marks::HEADER_CAP };
            let mut buf = Vec::new();
            std::io::Read::read_to_end(&mut std::io::Read::take(f, cap), &mut buf)?;
            Ok(buf)
        };
        backfill_marks_batch(self.db_lock(), &self.marks_tries, n, &|| self.stopped(), &read)
    }
}
