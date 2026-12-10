//! Tests for tier 2 of look-alike pictures (lookalike_ai.rs): the crop search on generated
//! pictures (no real photos in this public repository) and the AI-neighbour search on made-up
//! fingerprints.
use std::time::Instant;

use image::{DynamicImage, RgbImage, imageops};

use super::index::Index;
use super::lookalike::*;
use super::lookalike_ai::*;
use super::lookalike_tests::{Rng, jpeg, original, scaled, scene, thumb, warm};
use super::tags;

/// A crop of `img` keeping the share `keep` of each side, its top-left corner at (fx, fy) of
/// what is left over.
fn crop(img: &RgbImage, keep: f32, fx: f32, fy: f32) -> RgbImage {
    let (w, h) = ((img.width() as f32 * keep) as u32, (img.height() as f32 * keep) as u32);
    let (x, y) = (((img.width() - w) as f32 * fx) as u32, ((img.height() - h) as f32 * fy) as u32);
    imageops::crop_imm(img, x, y, w, h).to_image()
}

fn black_and_white(img: &RgbImage) -> RgbImage {
    DynamicImage::ImageLuma8(DynamicImage::ImageRgb8(img.clone()).to_luma8()).to_rgb8()
}

fn search(a: &RgbImage, b: &RgbImage) -> (Turn, Verdict) {
    crop_search(&thumb(a, 1024), &thumb(b, 1024), false)
}

/// Fixture pairs: crops (10, 30, 50% cut, mirrored, made smaller), black and white and a strong
/// filter are found, either way round, with the right label and about the right share cut (crops
/// that are also black and white: [`crop_search_finds_black_and_white_crops`]).
#[test]
fn crop_search_finds_crops_and_strong_filters() {
    let mut times = Vec::new();
    for seed in [3u64, 11] {
        let o = original(seed);
        let half = crop(&o, std::f32::consts::FRAC_1_SQRT_2, 0.5, 0.5);
        // (name, copy, the crop is the second picture, expected % cut (None: not labelled cropped), colours changed)
        let cases: Vec<(&str, RgbImage, Option<u32>, bool)> = vec![
            ("cropped 50%", half.clone(), Some(50), false),
            ("cropped 30% corner", crop(&o, 0.8367, 0.0, 1.0), Some(30), false),
            ("cropped 10%", crop(&o, 0.9487, 0.3, 0.6), Some(10), false),
            ("cropped 50% + half size", scaled(&half, 0.5), Some(50), false),
            ("cropped 50% + mirrored", turn_image(&half, 2), Some(50), false),
            ("cropped 30% + quality 40", jpeg(&crop(&o, 0.8367, 0.7, 0.2), 40), Some(30), false),
            ("black and white", black_and_white(&o), None, true),
            ("strong filter", warm(&warm(&o)), None, true),
        ];
        for (name, copy, cut, colours) in cases {
            for swap in [false, true] {
                let (a, b) = if swap { (&copy, &o) } else { (&o, &copy) };
                let (ta, tb) = (thumb(a, 1024), thumb(b, 1024));
                let start = Instant::now();
                let (t, v) = crop_search(&ta, &tb, false);
                times.push(start.elapsed());
                let Verdict::Same { colours: c, shift_pct, corr } = v else { panic!("scene {seed} {name} (swap {swap}): {v:?}") };
                assert_eq!(c, colours, "scene {seed} {name}: colour label");
                match cut {
                    Some(p) => {
                        assert!(shift_pct.abs_diff(p) <= 6, "scene {seed} {name}: cut {shift_pct}% (want about {p}%), corr {corr}");
                        assert_eq!(crop_reason(t, c, false, shift_pct, ((2, 2), (1, 1))), "cropped");
                    }
                    None => {
                        assert!(shift_pct < CROP_LABEL_MIN, "scene {seed} {name}: cut {shift_pct}%");
                        assert_eq!(crop_reason(t, c, false, shift_pct, ((1, 1), (1, 1))), "colours");
                        assert_eq!(crop_reason(t, c, true, shift_pct, ((1, 1), (1, 1))), "colours");
                    }
                }
            }
        }
    }
    times.sort();
    eprintln!(
        "crop search (decoded 1024 thumbnails, this build): median {:?}, p95 {:?}, max {:?}",
        times[times.len() / 2],
        times[times.len() * 95 / 100],
        times[times.len() - 1]
    );
}

/// Black and white made with other mixes than ours: the plain average, the lightness of the
/// strongest and weakest channel (a common "desaturate"), and ours (luma).
fn average(img: &RgbImage) -> RgbImage {
    RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y).0;
        let v = ((p[0] as u32 + p[1] as u32 + p[2] as u32) / 3) as u8;
        image::Rgb([v, v, v])
    })
}

fn lightness(img: &RgbImage) -> RgbImage {
    RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y).0;
        let v = ((*p.iter().max().unwrap() as u32 + *p.iter().min().unwrap() as u32) / 2) as u8;
        image::Rgb([v, v, v])
    })
}

/// Card 204: a crop that is also black and white joins its original, whatever mix turned it
/// black and white, either way round, labelled "cropped bw" with about the right share cut.
/// Before the fix the average and lightness mixes failed the block check (a crop of scene 5
/// averaged: worst block 0.09, of scene 11 in lightness 0.43).
#[test]
fn crop_search_finds_black_and_white_crops() {
    let (mut times, mut missed) = (Vec::new(), Vec::new());
    type Mix = fn(&RgbImage) -> RgbImage;
    let mixes: [(&str, Mix); 3] = [("luma", black_and_white), ("average", average), ("lightness", lightness)];
    for seed in [3u64, 5, 11, 13] {
        let o = original(seed);
        let half = crop(&o, std::f32::consts::FRAC_1_SQRT_2, 0.5, 0.5);
        let cases: Vec<(&str, RgbImage, u32)> = vec![
            ("cropped 50%", half.clone(), 50),
            ("cropped 30% corner", crop(&o, 0.8367, 0.0, 1.0), 30),
            ("cropped 50% + half size", scaled(&half, 0.5), 50),
            ("cropped 50% + mirrored", turn_image(&half, 2), 50),
            ("cropped 30% + quality 40", crop(&o, 0.8367, 0.7, 0.2), 30),
        ];
        for (name, c, cut) in &cases {
            for (mix, f) in mixes {
                let mut copy = f(c);
                if name.contains("quality") {
                    copy = jpeg(&copy, 40);
                }
                for swap in [false, true] {
                    let (a, b) = if swap { (&copy, &o) } else { (&o, &copy) };
                    let (ta, tb) = (thumb(a, 1024), thumb(b, 1024));
                    let start = Instant::now();
                    let (t, v) = crop_search(&ta, &tb, false);
                    times.push(start.elapsed());
                    let Verdict::Same { colours, shift_pct, .. } = v else {
                        missed.push(format!("scene {seed} {name} {mix} (swap {swap}): {v:?}"));
                        continue;
                    };
                    assert!(colours, "scene {seed} {name} {mix}: colour label");
                    assert!(shift_pct.abs_diff(*cut) <= 6, "scene {seed} {name} {mix}: cut {shift_pct}% (want about {cut}%)");
                    assert!(mono(&tb) != mono(&ta));
                    assert_eq!(crop_reason(t, colours, true, shift_pct, ((2, 2), (1, 1))), "cropped bw");
                }
            }
        }
        for (mix, f) in mixes {
            let v = search(&o, &f(&o)).1;
            assert!(matches!(v, Verdict::Same { colours: true, .. }), "scene {seed} black and white {mix}: {v:?}");
        }
    }
    times.sort();
    eprintln!(
        "crop search, black-and-white crops (decoded 1024 thumbnails, this build): median {:?}, p95 {:?}, max {:?}",
        times[times.len() / 2],
        times[times.len() * 95 / 100],
        times[times.len() - 1]
    );
    assert!(missed.is_empty(), "{} of {} missed:\n{}", missed.len(), times.len(), missed.join("\n"));
}

/// Card 204 near misses: the second search (mix fitted) must not let a black-and-white copy of
/// ANOTHER picture in: another scene, a crop of it, the subject moved, a crop of that.
#[test]
fn black_and_white_near_misses_stay_different() {
    for seed in [5u64, 13] {
        let o = original(seed);
        let moved = scene(seed, 1600, 1200, 0.12);
        let other = original(seed + 100);
        for (name, b) in [
            ("another scene", other.clone()),
            ("a crop of another scene", crop(&other, std::f32::consts::FRAC_1_SQRT_2, 0.5, 0.5)),
            ("subject moved", moved.clone()),
            ("a crop with the subject moved", crop(&moved, 0.8367, 0.5, 0.5)),
        ] {
            for (mix, g) in [("luma", black_and_white(&b)), ("average", average(&b)), ("lightness", lightness(&b))] {
                let v = search(&o, &g).1;
                assert!(matches!(v, Verdict::Different(..)), "scene {seed}: {name} in {mix} accepted: {v:?}");
                let v = search(&g, &o).1;
                assert!(matches!(v, Verdict::Different(..)), "scene {seed}: {name} in {mix} accepted (swapped): {v:?}");
            }
        }
    }
}

#[test]
fn mono_tells_black_and_white_from_colour() {
    let o = original(3);
    assert!(!mono(&o));
    assert!(mono(&black_and_white(&o)));
    assert!(mono(&jpeg(&average(&o), 40)));
}

/// Near misses must NOT match: another scene, the same scene with the subject moved (a burst or
/// "same place, another photo"), a crop of either, and two flat skies.
#[test]
fn crop_search_rejects_look_alike_scenes() {
    for seed in [5u64, 13] {
        let o = original(seed);
        let moved = scene(seed, 1600, 1200, 0.12);
        let other = original(seed + 100);
        for (name, b) in [
            ("another scene", other.clone()),
            ("a crop of another scene", crop(&other, std::f32::consts::FRAC_1_SQRT_2, 0.5, 0.5)),
            ("subject moved", moved.clone()),
            ("a crop with the subject moved", crop(&moved, 0.8367, 0.5, 0.5)),
        ] {
            assert!(matches!(search(&o, &b).1, Verdict::Different(..)), "scene {seed}: {name} accepted");
            assert!(matches!(search(&b, &o).1, Verdict::Different(..)), "scene {seed}: {name} accepted (swapped)");
        }
    }
    let sky = |k: u64| RgbImage::from_fn(1600, 1200, |_, y| image::Rgb([(120 + k + y as u64 / 20) as u8, (160 + y / 24) as u8, (230 - k) as u8]));
    assert!(matches!(crop_search(&thumb(&sky(1), 1024), &thumb(&sky(30), 1024), true).1, Verdict::Different(..)), "two skies accepted");
}

fn unit(v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.into_iter().map(|x| x / n).collect()
}

fn random(r: &mut Rng) -> Vec<f32> {
    unit((0..tags::FINGERPRINT_LEN).map(|_| r.f() - 0.5).collect())
}

/// `v` with noise: cosine about 1 / sqrt(1 + noise^2).
fn near(r: &mut Rng, v: &[f32], noise: f32) -> Vec<f32> {
    let n = random(r);
    unit(v.iter().zip(&n).map(|(a, b)| a + noise * b).collect())
}

fn key(i: usize) -> String {
    format!("{:064x}", i + 1)
}

fn pairs(ix: &Index) -> Vec<(String, String, i64, i64)> {
    let mut s = ix.conn().prepare("SELECT a, b, tier, verdict FROM lookalike_pair ORDER BY a, b").unwrap();
    s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().map(Result::unwrap).collect()
}

fn pair(i: usize, j: usize, tier: i64, verdict: i64) -> (String, String, i64, i64) {
    (key(i.min(j)), key(i.max(j)), tier, verdict)
}

/// Tier 2: neighbours with cosine >= 0.90 become suspects (not a pair tier 1 already has, not a
/// farther one); new fingerprints are searched as they arrive; a model switch searches again
/// and keeps verdicts; deleting fingerprints takes unchecked AI suspects with them.
#[test]
fn ai_neighbours_become_suspects() {
    let dir = std::env::temp_dir().join(format!("lookalike-ai-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let ix = Index::open(&dir.join("index.db")).unwrap();
    let mut r = Rng(42);
    let mut fp: Vec<Vec<f32>> = (0..10).map(|_| random(&mut r)).collect();
    // 10 = close to 0, 11 = close to 1, 12 = close to 2 (tier 1 already has it), 13 = farther from 3.
    for (base, noise) in [(0, 0.3), (1, 0.3), (2, 0.3), (3, 0.75)] {
        let v = near(&mut r, &fp[base], noise);
        fp.push(v);
    }
    let cos = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    assert!(cos(&fp[0], &fp[10]) > 0.93 && cos(&fp[3], &fp[13]) < 0.85, "test fingerprints as meant");
    ix.conn().execute("INSERT INTO lookalike_pair(a, b, turn, tier) VALUES(?1, ?2, 0, ?3)", rusqlite::params![key(2), key(12), TIER_SKETCH]).unwrap();
    for (i, v) in fp.iter().enumerate() {
        tags::keep(&ix, &key(i), "m1", v, &[]).unwrap();
    }
    // Signs: one bit per number.
    let e: Vec<u8> = fp[0].iter().flat_map(|x| x.to_le_bytes()).collect();
    assert_eq!(signs(&e)[0] & 1, u64::from(fp[0][0] >= 0.0));
    assert_eq!(ai_new(&ix, "m1").unwrap(), 14);
    let t = Instant::now();
    assert_eq!(ai_search(&ix, "m1", 100).unwrap(), 14);
    eprintln!("tier 2 search: {:?} for 14 fingerprints (this build)", t.elapsed());
    assert_eq!(ai_search(&ix, "m1", 100).unwrap(), 0, "searched once");
    assert_eq!(pairs(&ix), vec![pair(0, 10, TIER_AI, WAITING), pair(1, 11, TIER_AI, WAITING), pair(2, 12, TIER_SKETCH, WAITING)]);
    // A new fingerprint arrives: only it is searched.
    let v = near(&mut r, &fp[4], 0.3);
    tags::keep(&ix, &key(14), "m1", &v, &[]).unwrap();
    assert_eq!(ai_new(&ix, "m1").unwrap(), 1);
    assert_eq!(ai_search(&ix, "m1", 100).unwrap(), 1);
    assert!(pairs(&ix).contains(&pair(4, 14, TIER_AI, WAITING)));
    // A verdict is kept; switching the model searches the new fingerprints again and keeps it.
    decide(&ix, &key(0), &key(10), SAME, "cropped", 50, 0.9).unwrap();
    for i in [5usize, 6] {
        tags::keep(&ix, &key(i), "m2", &fp[5], &[]).unwrap();
    }
    assert_eq!(ai_new(&ix, "m2").unwrap(), 2);
    assert_eq!(ai_search(&ix, "m2", 100).unwrap(), 2);
    let now = pairs(&ix);
    assert!(now.contains(&pair(5, 6, TIER_AI, WAITING)) && now.contains(&pair(0, 10, TIER_AI, SAME)));
    // Deleting picture 1's fingerprints takes its unchecked suspect; the confirmed pair stays.
    ix.conn().execute("DELETE FROM ai_fingerprints WHERE thumb = ?1", [key(11)]).unwrap();
    ai_forget(&ix).unwrap();
    let now = pairs(&ix);
    assert!(!now.iter().any(|p| p.1 == key(11)) && now.contains(&pair(0, 10, TIER_AI, SAME)));
    // Everything deleted ("Delete all AI tags"): new fingerprints reuse row numbers and are still searched.
    ix.conn().execute("DELETE FROM ai_fingerprints", []).unwrap();
    ai_forget(&ix).unwrap();
    for i in [7usize, 8] {
        tags::keep(&ix, &key(i), "m2", &fp[7], &[]).unwrap();
    }
    assert_eq!(ai_search(&ix, "m2", 100).unwrap(), 2);
    assert!(pairs(&ix).contains(&pair(7, 8, TIER_AI, WAITING)));
    let _ = std::fs::remove_dir_all(&dir);
}
