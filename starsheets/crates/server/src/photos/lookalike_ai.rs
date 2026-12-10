//! Look-alike pictures, tier 2 (card #199 part 3): AI neighbours and the crop search. They find
//! what the sketch hash (lookalike.rs, tier 1) cannot: cropped copies and copies with strong
//! colour changes or turned black and white. Only while AI tags are on (James's decision): with
//! them off nothing here runs and nothing changes.
//!
//! - **AI neighbours** ([`ai_search`]). For each picture with a fingerprint of the current model,
//!   its neighbours with cosine at least [`AI_COSINE`] become suspects (`tier` [`TIER_AI`]), only
//!   for pairs tier 1 did not already suggest. A sign-bit copy of each fingerprint (768 bits) is
//!   compared by bit counting first; the exact cosine is worked out only for the closest
//!   [`AI_CLOSEST`]. Incremental: the setting `lookalike_ai` ("model rowid") marks how far it got,
//!   so fingerprints are searched as they arrive. Switching the model searches again with the new
//!   fingerprints; verdicts already kept stay (they do not depend on the model).
//! - **Crop search** ([`crop_search`], the close check for AI suspects). Either picture may be the
//!   crop of the other, turned 0 or mirrored only. Scale 1.0 down to [`CROP_MIN`] of the larger
//!   one in [`CROP_STEPS`] steps, position found at 1/8 size, then refined at 1/4, 1/2 and full
//!   (position and scale). Accepted on the same edge-map tests as the same-frame check (whole
//!   overlap at least [`C_MIN`], every detailed block at least [`B_MIN`]), so colour changes do
//!   not count against a copy but a moved subject does.

use image::{GrayImage, RgbImage, imageops};
use rusqlite::params;

use super::Photos;
use super::faces;
use super::index::Index;
use super::lookalike::{
    B_MIN, C_MIN, COLOUR_DIFF, DETAIL, FLAT_DETAIL_SHARE, SAT_DIFF, TIER_AI, Turn, Verdict, WAITING, WORK, Work, colour_stats, edge_map, grey, ncc,
    overlap, resized,
};
use super::tags;

/// Fingerprints at least this close (cosine) are suspects.
pub const AI_COSINE: f32 = 0.90;
/// Exact cosine only for this many closest by bit count.
pub const AI_CLOSEST: usize = 20;
const SIGN_WORDS: usize = tags::FINGERPRINT_LEN / 64;
/// New fingerprints searched per step.
const AI_BATCH: usize = 256;
/// While tagging runs, wait for this many new fingerprints (each pass reads all of them).
const AI_MIN_NEW: i64 = 64;
/// The setting that marks how far the search got: "model rowid".
const MARK: &str = "lookalike_ai";

/// The smallest crop searched: this share of the larger picture's width or height.
pub const CROP_MIN: f32 = 0.30;
/// Scales from 1.0 down to [`CROP_MIN`].
pub const CROP_STEPS: usize = 20;
/// A fit that cuts at least this much (percent of the area) is labelled "cropped".
pub const CROP_LABEL_MIN: u32 = 5;
/// The search sizes: 1/8, 1/4, 1/2, full (of the work copy).
const LEVELS: [u32; 4] = [8, 4, 2, 1];
/// Fits from the coarse search refined at the finer sizes.
const KEEP: usize = 6;

/// A fingerprint's signs, one bit per number.
pub type Signs = [u64; SIGN_WORDS];

pub fn signs(emb: &[u8]) -> Signs {
    let mut s = [0u64; SIGN_WORDS];
    for (i, c) in emb.as_chunks::<4>().0.iter().take(tags::FINGERPRINT_LEN).enumerate() {
        if c[3] & 0x80 == 0 {
            s[i / 64] |= 1 << (i % 64);
        }
    }
    s
}

fn floats(emb: &[u8]) -> Vec<f32> {
    emb.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

fn hamming(a: &Signs, b: &Signs) -> u32 {
    a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum()
}

fn mark(ix: &Index) -> (String, i64) {
    faces::setting(ix, MARK)
        .and_then(|v| {
            let (m, r) = v.split_once(' ')?;
            Some((m.to_string(), r.parse().ok()?))
        })
        .unwrap_or_default()
}

/// Fingerprints of `model` not yet searched (all of them after a model switch).
pub fn ai_new(ix: &Index, model: &str) -> rusqlite::Result<i64> {
    let (m, r) = mark(ix);
    let from = if m == model { r } else { 0 };
    ix.conn().query_row("SELECT COUNT(*) FROM ai_fingerprints WHERE model = ?1 AND rowid > ?2", params![model, from], |x| x.get(0))
}

/// Searches up to `n` fingerprints not yet searched against all of `model` and keeps the
/// suspect pairs. Returns how many it searched.
pub fn ai_search(ix: &Index, model: &str, n: usize) -> rusqlite::Result<usize> {
    let (m, r) = mark(ix);
    let from = if m == model { r } else { 0 };
    let all: Vec<(i64, String, Signs)> = {
        let mut s = ix.conn().prepare("SELECT rowid, thumb, emb FROM ai_fingerprints WHERE model = ?1 ORDER BY rowid")?;
        s.query_map([model], |r| Ok((r.get(0)?, r.get(1)?, signs(&r.get::<_, Vec<u8>>(2)?))))?.collect::<rusqlite::Result<_>>()?
    };
    let new: Vec<usize> = (0..all.len()).filter(|&i| all[i].0 > from).take(n).collect();
    let Some(&last) = new.last() else {
        if m != model {
            faces::set_setting(ix, MARK, &format!("{model} {from}"))?;
        }
        return Ok(0);
    };
    // One transaction for the batch (card 206): its pairs and the mark are written together.
    let tx = ix.conn().unchecked_transaction()?;
    let mut emb = ix.conn().prepare("SELECT emb FROM ai_fingerprints WHERE rowid = ?1")?;
    let mut add = ix.conn().prepare("INSERT OR IGNORE INTO lookalike_pair(a, b, turn, tier) VALUES(?1, ?2, 0, ?3)")?;
    let mut near: Vec<(u32, usize)> = Vec::with_capacity(all.len());
    for &i in &new {
        let (rid, key, s) = &all[i];
        near.clear();
        near.extend(all.iter().enumerate().filter(|(j, o)| *j != i && o.1 != *key).map(|(j, o)| (hamming(s, &o.2), j)));
        let k = AI_CLOSEST.min(near.len());
        if k == 0 {
            continue;
        }
        if k < near.len() {
            near.select_nth_unstable(k - 1);
        }
        let mine = floats(&emb.query_row([rid], |r| r.get::<_, Vec<u8>>(0))?);
        for &(_, j) in &near[..k] {
            let (orid, other, _) = &all[j];
            let theirs = floats(&emb.query_row([orid], |r| r.get::<_, Vec<u8>>(0))?);
            let cos: f32 = mine.iter().zip(&theirs).map(|(x, y)| x * y).sum();
            if cos >= AI_COSINE {
                let (a, b) = if key < other { (key, other) } else { (other, key) };
                add.execute(params![a, b, TIER_AI])?;
            }
        }
    }
    faces::set_setting(ix, MARK, &format!("{model} {}", all[last].0))?;
    drop((emb, add));
    tx.commit()?;
    Ok(new.len())
}

/// After AI fingerprints were deleted ("Delete all AI tags", forget.rs): AI suspects not yet
/// checked go with them (confirmed pairs stay: they need no AI), and the mark moves back so new
/// fingerprints are searched even when SQLite hands out the same row numbers again.
pub fn ai_forget(ix: &Index) -> rusqlite::Result<()> {
    ix.conn().execute(
        "DELETE FROM lookalike_pair WHERE tier = ?1 AND verdict = ?2
         AND (a NOT IN (SELECT thumb FROM ai_fingerprints) OR b NOT IN (SELECT thumb FROM ai_fingerprints))",
        params![TIER_AI, WAITING],
    )?;
    let (m, r) = mark(ix);
    let top: i64 = ix.conn().query_row("SELECT COALESCE(MAX(rowid), 0) FROM ai_fingerprints", [], |x| x.get(0))?;
    if r > top {
        faces::set_setting(ix, MARK, &format!("{m} {top}"))?;
    }
    Ok(())
}

// ---- The crop search ----

/// The small picture's size in the big one's pixels at scale `s` (1.0 = as large as fits).
fn crop_size(big: (u32, u32), small: (u32, u32), s: f32) -> (u32, u32) {
    let fit = (big.0 as f32 / small.0.max(1) as f32).min(big.1 as f32 / small.1.max(1) as f32);
    (((small.0 as f32 * fit * s).round() as u32).clamp(1, big.0), ((small.1 as f32 * fit * s).round() as u32).clamp(1, big.1))
}

fn edges_at(g: &GrayImage, size: (u32, u32), k: u32) -> Work {
    edge_map(&resized(g, (size.0 / k).max(3), (size.1 / k).max(3)))
}

/// The best position of `small` inside `big` (edge maps): everywhere, or within `r` of `around`.
fn place(small: &Work, big: &Work, around: Option<(i32, i32)>, r: i32) -> (i32, i32, f32) {
    let (mx, my) = ((big.w as i32 - small.w as i32).max(0), (big.h as i32 - small.h as i32).max(0));
    let (x0, x1, y0, y1) = match around {
        None => (0, mx, 0, my),
        Some((x, y)) => {
            let (x, y) = (x.clamp(0, mx), y.clamp(0, my));
            ((x - r).max(0), (x + r).min(mx), (y - r).max(0), (y + r).min(my))
        }
    };
    let mut best = (x0, y0, f32::MIN);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (c, _) = ncc(small, big, x, y, overlap(small, big, x, y));
            if c > best.2 {
                best = (x, y, c);
            }
        }
    }
    best
}

/// A fit: which way round (`big_is_a`), the small one's turn, scale, position, correlation.
#[derive(Clone, Copy, Debug)]
struct Fit {
    way: usize,
    s: f32,
    x: i32,
    y: i32,
    corr: f32,
}

fn work_copy(img: &RgbImage) -> RgbImage {
    let s = (WORK as f32 / img.width().max(img.height()).max(1) as f32).min(1.0);
    let (w, h) = (((img.width() as f32 * s).round() as u32).max(16), ((img.height() as f32 * s).round() as u32).max(16));
    imageops::resize(img, w, h, imageops::FilterType::Triangle)
}

/// The crop search: is one of `a` and `b` (upright thumbnails, production: the 1024-pixel ones) a
/// crop of the other, maybe mirrored, smaller or with its colours changed? The answer's
/// `shift_pct` is how much of the larger picture's area the crop cut; the turn maps the smaller
/// one onto the larger (0 or 2, mirrored). `flat`: either is flat (G4).
///
/// Black and white (card 204): our grey copy (`grey`) weighs red, green and blue one way; an
/// editor that turned a copy black and white may have used another mix (the plain average, the
/// lightness of max and min, one channel), and then edges between colours of about the same
/// brightness differ and the block check fails (a crop of scene 5 averaged: worst block 0.09).
/// So when exactly one side has no colour and the first search says Different, the mix is fitted
/// on that search's best overlap (least squares, see [`fit_mix`]) and the search runs once more
/// with the colour side in that mix, counting only blocks with clear edges ([`MONO_DETAIL`], [`MONO_B_MIN`]).
/// Other pairs cost nothing extra.
pub fn crop_search(a: &RgbImage, b: &RgbImage, flat: bool) -> (Turn, Verdict) {
    let (wa, wb) = (work_copy(a), work_copy(b));
    let (turn, verdict, cover) = search_once(&wa, &wb, flat, (DETAIL, B_MIN));
    if matches!(verdict, Verdict::Same { .. }) {
        return (turn, verdict);
    }
    let (ma, mb) = (mono(&wa), mono(&wb));
    if ma == mb {
        return (turn, verdict);
    }
    let Some((part, shrunk, big_is_a)) = cover else { return (turn, verdict) };
    // `part` is cut from the larger picture, `shrunk` is the smaller one at its size.
    let part_is_mono = if big_is_a { ma } else { mb };
    let (colour, mono_side) = if part_is_mono { (&shrunk, &part) } else { (&part, &shrunk) };
    let Some(mix) = fit_mix(colour, mono_side) else { return (turn, verdict) };
    let (wa, wb) = if ma { (wa, apply_mix(&wb, &mix)) } else { (apply_mix(&wa, &mix), wb) };
    match search_once(&wa, &wb, flat, (MONO_DETAIL, MONO_B_MIN)) {
        (t, Verdict::Same { corr, shift_pct, .. }, _) => (t, Verdict::Same { colours: true, corr, shift_pct }),
        _ => (turn, verdict),
    }
}

/// Mean spread between the strongest and weakest channel (of 255) under which a picture has no
/// colour (black and white, maybe saved as JPEG again).
const MONO_SPREAD: f32 = 3.0;

/// True when `img` has no colour: black and white (or one tint of grey).
pub fn mono(img: &RgbImage) -> bool {
    let n = img.pixels().len().max(1) as f64;
    let spread: f64 = img.pixels().map(|p| (p.0.iter().max().unwrap() - p.0.iter().min().unwrap()) as f64).sum();
    ((spread / n) as f32) < MONO_SPREAD
}

/// The second search's blocks need this much detail (edge spread, grey levels; the first
/// needs `DETAIL`, 6). Measured (card 204): with the mix fitted, a 50% crop of scene 3 averaged
/// still failed on a block of spread 6.1 (correlation 0.41), one channel only of scene 3 on a
/// block of 11.5 (0.42): a black-and-white copy loses the colour edges, so faint blocks are
/// mostly resampling noise. Copies of other pictures stay Different (the near-miss tests).
const MONO_DETAIL: f32 = 12.0;
/// ... and each of them this much correlation (the first: `B_MIN`, 0.60). Measured: a 50% crop of
/// scene 5 in lightness (max + min) / 2 has whole-frame correlation 0.89 but blocks of 0.50 and
/// 0.56 at spread 12-13 (its edges are fainter and noisier than in colour).
const MONO_B_MIN: f32 = 0.45;

/// What a colour pixel adds to the mix: red, green, blue, the strongest, the weakest, 1. The
/// common black-and-white mixes are all sums of these (luma, average, lightness, one channel).
fn mix_terms(p: [u8; 3]) -> [f64; 6] {
    let [r, g, b] = p.map(|v| v as f64 / 255.0);
    [r, g, b, r.max(g).max(b), r.min(g).min(b), 1.0]
}

/// The mix that best turns `colour` into `mono` (same size, the same place): least squares
/// over every pixel, a little ridge so a picture with few colours still solves. None when it
/// cannot be solved.
fn fit_mix(colour: &RgbImage, mono: &RgbImage) -> Option<[f64; 6]> {
    let mut m = [[0f64; 7]; 6];
    for (c, g) in colour.pixels().zip(mono.pixels()) {
        let f = mix_terms(c.0);
        let y = g.0[1] as f64 / 255.0;
        for i in 0..6 {
            for j in 0..6 {
                m[i][j] += f[i] * f[j];
            }
            m[i][6] += f[i] * y;
        }
    }
    let ridge = 1e-4 * colour.pixels().len().max(1) as f64;
    for (i, row) in m.iter_mut().enumerate() {
        row[i] += ridge;
    }
    // Gauss-Jordan with partial pivoting.
    for col in 0..6 {
        let piv = (col..6).max_by(|&p, &q| m[p][col].abs().total_cmp(&m[q][col].abs()))?;
        if m[piv][col].abs() < 1e-12 {
            return None;
        }
        m.swap(col, piv);
        for row in 0..6 {
            if row != col {
                let k = m[row][col] / m[col][col];
                for j in col..7 {
                    m[row][j] -= k * m[col][j];
                }
            }
        }
    }
    Some(std::array::from_fn(|i| m[i][6] / m[i][i]))
}

/// `img` turned black and white with `mix` (from [`fit_mix`]).
fn apply_mix(img: &RgbImage, mix: &[f64; 6]) -> RgbImage {
    RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let f = mix_terms(img.get_pixel(x, y).0);
        let v = (f.iter().zip(mix).map(|(a, b)| a * b).sum::<f64>() * 255.0).round().clamp(0.0, 255.0) as u8;
        image::Rgb([v, v, v])
    })
}

/// The part of the larger picture the best fit covers, the smaller one at that size, and whether
/// `a` is the larger one: what [`fit_mix`] compares.
type Cover = Option<(RgbImage, RgbImage, bool)>;

/// One crop search on work copies, in our grey mix.
fn search_once(wa: &RgbImage, wb: &RgbImage, flat: bool, (detail, b_min): (f32, f32)) -> (Turn, Verdict, Cover) {
    // The four ways: a is the larger or the crop, the crop mirrored or not.
    let ways: Vec<(&RgbImage, RgbImage, Turn)> = [(true, 0), (true, 2), (false, 0), (false, 2)]
        .into_iter()
        .map(|(a_big, t)| {
            let (big, small) = if a_big { (wa, wb) } else { (wb, wa) };
            (big, super::lookalike::turn_image(small, t), t)
        })
        .collect();
    let greys: Vec<(GrayImage, GrayImage)> = ways.iter().map(|(big, small, _)| (grey(big), grey(small))).collect();
    let pyramids: Vec<Vec<Work>> = greys.iter().map(|(g, _)| LEVELS.iter().map(|&k| edges_at(g, g.dimensions(), k)).collect()).collect();
    let step = (1.0 - CROP_MIN) / (CROP_STEPS - 1) as f32;
    let size = |way: usize, s: f32| crop_size(greys[way].0.dimensions(), greys[way].1.dimensions(), s);
    // Coarse: every way, every scale, every position.
    let mut fits: Vec<Fit> = Vec::with_capacity(4 * CROP_STEPS);
    for way in 0..ways.len() {
        for i in 0..CROP_STEPS {
            let s = 1.0 - step * i as f32;
            let e = edges_at(&greys[way].1, size(way, s), LEVELS[0]);
            let (x, y, corr) = place(&e, &pyramids[way][0], None, 0);
            fits.push(Fit { way, s, x, y, corr });
        }
    }
    fits.sort_by(|p, q| q.corr.total_cmp(&p.corr));
    fits.truncate(KEEP);
    // Finer: position doubled, +-2 around it; scale +- half the last step.
    let mut ds = step / 2.0;
    for li in 1..LEVELS.len() {
        let f = (LEVELS[li - 1] / LEVELS[li]) as i32;
        for fit in fits.iter_mut() {
            let mut best = Fit { x: fit.x * f, y: fit.y * f, corr: f32::MIN, ..*fit };
            for s in [fit.s - ds, fit.s, fit.s + ds] {
                if !(CROP_MIN - ds..=1.0 + 1e-6).contains(&s) {
                    continue;
                }
                let e = edges_at(&greys[fit.way].1, size(fit.way, s), LEVELS[li]);
                let (x, y, corr) = place(&e, &pyramids[fit.way][li], Some((fit.x * f, fit.y * f)), 2);
                if corr > best.corr {
                    best = Fit { s, x, y, corr, ..*fit };
                }
            }
            *fit = best;
        }
        ds /= 2.0;
    }
    let Some(fit) = fits.into_iter().max_by(|p, q| p.corr.total_cmp(&q.corr)) else { return (0, Verdict::Different("edges", 0.0), None) };
    let turn = ways[fit.way].2;
    let (cw, ch) = size(fit.way, fit.s);
    // Colours: the crop against the part of the larger picture it covers.
    let (bigc, smallc) = (ways[fit.way].0, &ways[fit.way].1);
    let (bw, bh) = bigc.dimensions();
    let (px, py) = ((fit.x.max(0) as u32).min(bw - 1), (fit.y.max(0) as u32).min(bh - 1));
    let part = imageops::crop_imm(bigc, px, py, cw.min(bw - px), ch.min(bh - py)).to_image();
    let shrunk = imageops::resize(smallc, part.width(), part.height(), imageops::FilterType::Triangle);
    let big_is_a = fit.way < 2;
    if fit.corr < C_MIN {
        return (turn, Verdict::Different("edges", fit.corr.max(0.0)), Some((part, shrunk, big_is_a)));
    }
    // Block check on the fit: every 8 x 8 block with detail must agree too.
    let small = edges_at(&greys[fit.way].1, (cw, ch), 1);
    let big = &pyramids[fit.way][LEVELS.len() - 1];
    let (x0, y0, x1, y1) = overlap(&small, big, fit.x, fit.y);
    let (mut detailed, mut worst) = (0, 1f32);
    for by in 0..8 {
        for bx in 0..8 {
            let r = (x0 + (x1 - x0) * bx / 8, y0 + (y1 - y0) * by / 8, x0 + (x1 - x0) * (bx + 1) / 8, y0 + (y1 - y0) * (by + 1) / 8);
            let (c, spread) = ncc(&small, big, fit.x, fit.y, r);
            if spread >= detail {
                detailed += 1;
                worst = worst.min(c);
            }
        }
    }
    if worst < b_min {
        return (turn, Verdict::Different("moved", worst), Some((part, shrunk, big_is_a)));
    }
    if flat && (detailed as f32) < FLAT_DETAIL_SHARE * 64.0 {
        return (turn, Verdict::Different("flat", fit.corr), None);
    }
    let (sa, sb) = (colour_stats(&part), colour_stats(&shrunk));
    let colours = (0..3).any(|i| (sa[i] - sb[i]).abs() > COLOUR_DIFF) || (sa[3] - sb[3]).abs() > SAT_DIFF;
    let kept = (cw * ch) as f32 / (bw * bh) as f32;
    (turn, Verdict::Same { colours, corr: fit.corr, shift_pct: ((1.0 - kept) * 100.0).round().max(0.0) as u32 }, None)
}

/// The label of a pair the crop search confirmed: "cropped" when it cut at least
/// [`CROP_LABEL_MIN`] percent ("cropped bw" when one side is also black and white, `bw`, and
/// "cropped colours" when its colours changed otherwise), else as for a same-frame copy
/// ("colours", "turned", ...).
/// "saved" only with evidence of the same framing ([`super::lookalike::same_framing`]); a small
/// cut, zoom or change of shape is "cropped" (card 319 review round 2).
pub fn crop_reason(turn: Turn, colours: bool, bw: bool, crop_pct: u32, dims: (super::lookalike::Dims, super::lookalike::Dims)) -> &'static str {
    let (a, b) = dims;
    match (crop_pct >= CROP_LABEL_MIN, colours, bw) {
        (true, _, true) => "cropped bw",
        (true, true, false) => "cropped colours",
        (true, false, false) => "cropped",
        _ => match super::lookalike::reason(turn, colours, (a.0 * a.1, b.0 * b.1)) {
            "saved" if !super::lookalike::same_framing(a, b, crop_pct) => "cropped",
            r => r,
        },
    }
}

impl Photos {
    /// One step of tier 2 (only called while AI tags are on). True when it searched something.
    pub(super) fn lookalike_ai_step(&self) -> bool {
        let model = self.tags_model();
        self.with_db(|ix| {
            let new = ai_new(ix, model).unwrap_or(0);
            if new == 0 {
                return false;
            }
            // While pictures are still being tagged, wait for a batch: each pass reads all fingerprints.
            let (done, all, _) = tags::progress(ix, model);
            if new < AI_MIN_NEW && done < all {
                return false;
            }
            ai_search(ix, model, AI_BATCH).unwrap_or(0) > 0
        })
    }
}
