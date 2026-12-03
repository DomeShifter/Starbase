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
pub fn crop_search(a: &RgbImage, b: &RgbImage, flat: bool) -> (Turn, Verdict) {
    let (wa, wb) = (work_copy(a), work_copy(b));
    // The four ways: a is the larger or the crop, the crop mirrored or not.
    let ways: Vec<(&RgbImage, RgbImage, Turn)> = [(true, 0), (true, 2), (false, 0), (false, 2)]
        .into_iter()
        .map(|(a_big, t)| {
            let (big, small) = if a_big { (&wa, &wb) } else { (&wb, &wa) };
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
    let Some(fit) = fits.into_iter().max_by(|p, q| p.corr.total_cmp(&q.corr)) else { return (0, Verdict::Different("edges", 0.0)) };
    let turn = ways[fit.way].2;
    if fit.corr < C_MIN {
        return (turn, Verdict::Different("edges", fit.corr.max(0.0)));
    }
    // Block check on the fit: every 8 x 8 block with detail must agree too.
    let (cw, ch) = size(fit.way, fit.s);
    let small = edges_at(&greys[fit.way].1, (cw, ch), 1);
    let big = &pyramids[fit.way][LEVELS.len() - 1];
    let (x0, y0, x1, y1) = overlap(&small, big, fit.x, fit.y);
    let (mut detailed, mut worst) = (0, 1f32);
    for by in 0..8 {
        for bx in 0..8 {
            let r = (x0 + (x1 - x0) * bx / 8, y0 + (y1 - y0) * by / 8, x0 + (x1 - x0) * (bx + 1) / 8, y0 + (y1 - y0) * (by + 1) / 8);
            let (c, spread) = ncc(&small, big, fit.x, fit.y, r);
            if spread >= DETAIL {
                detailed += 1;
                worst = worst.min(c);
            }
        }
    }
    if worst < B_MIN {
        return (turn, Verdict::Different("moved", worst));
    }
    if flat && (detailed as f32) < FLAT_DETAIL_SHARE * 64.0 {
        return (turn, Verdict::Different("flat", fit.corr));
    }
    // Colours: the crop against the part of the larger picture it covers.
    let (bigc, smallc) = (ways[fit.way].0, &ways[fit.way].1);
    let (bw, bh) = bigc.dimensions();
    let (px, py) = ((fit.x.max(0) as u32).min(bw - 1), (fit.y.max(0) as u32).min(bh - 1));
    let part = imageops::crop_imm(bigc, px, py, cw.min(bw - px), ch.min(bh - py)).to_image();
    let shrunk = imageops::resize(smallc, part.width(), part.height(), imageops::FilterType::Triangle);
    let (sa, sb) = (colour_stats(&part), colour_stats(&shrunk));
    let colours = (0..3).any(|i| (sa[i] - sb[i]).abs() > COLOUR_DIFF) || (sa[3] - sb[3]).abs() > SAT_DIFF;
    let kept = (cw * ch) as f32 / (bw * bh) as f32;
    (turn, Verdict::Same { colours, corr: fit.corr, shift_pct: ((1.0 - kept) * 100.0).round().max(0.0) as u32 })
}

/// The label of a pair the crop search confirmed: "cropped" when it cut at least
/// [`CROP_LABEL_MIN`] percent, else as for a same-frame copy ("colours", "turned", ...).
pub fn crop_reason(turn: Turn, colours: bool, crop_pct: u32, pixels: (u64, u64)) -> &'static str {
    if crop_pct >= CROP_LABEL_MIN { "cropped" } else { super::lookalike::reason(turn, colours, pixels) }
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
