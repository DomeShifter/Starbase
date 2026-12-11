//! Tests for look-alike pictures (lookalike.rs), on generated pictures only (no real photos in
//! this public repository): scenes of shapes on a gradient with a fine texture, their smaller,
//! re-saved, turned, mirrored and recoloured copies, and near misses (a moved subject, another
//! scene, flat pictures).
#![allow(clippy::needless_range_loop)]
use std::time::Instant;

use image::{DynamicImage, GrayImage, ImageEncoder, Rgb, RgbImage, imageops};

use super::index::Index;
use super::lookalike::*;

pub(super) struct Rng(pub(super) u64);
impl Rng {
    pub(super) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub(super) fn f(&mut self) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0
    }
}

/// A scene: a gradient, 24 coloured ellipses and boxes, a dark round subject, a fine texture.
/// `moved` shifts the subject by that share of the width (a burst frame, the subject moved).
pub(super) fn scene(seed: u64, w: u32, h: u32, moved: f32) -> RgbImage {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let (c0, c1) = ([r.f() * 255.0, r.f() * 255.0, r.f() * 255.0], [r.f() * 255.0, r.f() * 255.0, r.f() * 255.0]);
    let angle = r.f() * std::f32::consts::TAU;
    let mut shapes = Vec::new();
    for _ in 0..24 {
        let (cx, cy) = (r.f(), r.f());
        let (rx, ry) = (0.03 + r.f() * 0.25, 0.03 + r.f() * 0.25);
        shapes.push((cx, cy, rx, ry, r.next().is_multiple_of(2), [r.f() * 255.0, r.f() * 255.0, r.f() * 255.0]));
    }
    // The subject, drawn last (on top): a dark round shape `moved` moves sideways.
    let (sx, sy) = (0.2 + r.f() * 0.4 + moved, 0.3 + r.f() * 0.4);
    shapes.push((sx, sy, 0.12, 0.16, true, [20.0, 25.0, 35.0]));
    let mut img = RgbImage::new(w, h);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
        let t = ((u - 0.5) * angle.cos() + (v - 0.5) * angle.sin() + 0.5).clamp(0.0, 1.0);
        let mut c = [0f32; 3];
        for k in 0..3 {
            c[k] = c0[k] * (1.0 - t) + c1[k] * t;
        }
        for &(cx, cy, rx, ry, round, col) in &shapes {
            let (dx, dy) = ((u - cx) / rx, (v - cy) / ry);
            if (round && dx * dx + dy * dy < 1.0) || (!round && dx.abs() < 1.0 && dy.abs() < 1.0) {
                c = col;
            }
        }
        let tex = (((x / 3) * 7 + (y / 3) * 13) % 11) as f32 - 5.0;
        *p = Rgb(c.map(|v| (v + tex).clamp(0.0, 255.0) as u8));
    }
    img
}

/// A flat picture: a soft sky gradient (G4 near miss).
fn sky(seed: u64, w: u32, h: u32) -> RgbImage {
    let k = (seed % 40) as f32;
    RgbImage::from_fn(w, h, |_, y| {
        let t = y as f32 / h as f32;
        Rgb([(120.0 + k + 60.0 * t) as u8, (160.0 + 50.0 * t) as u8, (230.0 - k * 0.5) as u8])
    })
}

pub(super) fn jpeg(img: &RgbImage, q: u8) -> RgbImage {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q)
        .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgb8)
        .unwrap();
    image::load_from_memory(&out).unwrap().to_rgb8()
}

pub(super) fn scaled(img: &RgbImage, s: f32) -> RgbImage {
    imageops::resize(img, (img.width() as f32 * s) as u32, (img.height() as f32 * s) as u32, imageops::FilterType::Lanczos3)
}

/// What Photos keeps: a thumbnail at most `size` pixels on the longest side, saved as JPEG.
pub(super) fn thumb(img: &RgbImage, size: u32) -> RgbImage {
    let s = (size as f32 / img.width().max(img.height()) as f32).min(1.0);
    let t = imageops::resize(
        img,
        ((img.width() as f32 * s).round() as u32).max(1),
        ((img.height() as f32 * s).round() as u32).max(1),
        imageops::FilterType::Triangle,
    );
    jpeg(&t, 85)
}

pub(super) fn sk(img: &RgbImage) -> Sketch {
    sketch(&DynamicImage::ImageRgb8(thumb(img, 256)).to_luma8())
}

fn bits(a: &Sketch, b: &Sketch) -> u32 {
    (a.phash ^ b.phash).count_ones()
}

pub(super) fn warm(img: &RgbImage) -> RgbImage {
    RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let [r, g, b] = img.get_pixel(x, y).0;
        Rgb([(r as f32 * 1.18).min(255.0) as u8, (g as f32 * 1.04).min(255.0) as u8, (b as f32 * 0.8) as u8])
    })
}

pub(super) fn original(seed: u64) -> RgbImage {
    scene(seed, 1600, 1200, 0.0)
}

#[test]
fn smaller_and_resaved_copies_hash_close_unrelated_far() {
    for seed in 1..=4 {
        let o = original(seed);
        let s = sk(&o);
        assert!(!s.is_flat(), "scene {seed} counted as flat ({})", s.flat);
        let half = bits(&s, &sk(&scaled(&o, 0.5)));
        let quarter = bits(&s, &sk(&scaled(&o, 0.25)));
        let q = bits(&sk(&jpeg(&o, 95)), &sk(&jpeg(&o, 40)));
        assert!(half <= 4 && quarter <= 4 && q <= 4, "scene {seed}: half {half}, quarter {quarter}, q95/q40 {q} bits");
    }
    // Generated scenes share more than photos do (a gradient, the same kinds of shapes), so
    // the spec's 20 bits for unrelated photos is checked on the photo fixtures of the bench;
    // here: never within twice the search limit, and about half the bits apart on average.
    let sketches: Vec<Sketch> = (1..=8).map(|s| sk(&original(s))).collect();
    let mut all = Vec::new();
    for i in 0..sketches.len() {
        for j in i + 1..sketches.len() {
            let d = bits(&sketches[i], &sketches[j]);
            assert!(d >= 2 * NEAR_BITS, "unrelated scenes {} and {} only {d} bits apart", i + 1, j + 1);
            all.push(d);
        }
    }
    let mean = all.iter().sum::<u32>() as f32 / all.len() as f32;
    eprintln!("unrelated scenes: {mean:.1} bits apart on average, at least {}", all.iter().min().unwrap_or(&0));
    assert!(mean >= 24.0, "unrelated scenes only {mean:.1} bits apart on average");
}

#[test]
fn turned_and_mirrored_copies_are_found_from_the_stored_hash() {
    let o = original(7);
    let s = sk(&o);
    for t in 1..8u8 {
        let turned = sk(&turn_image(&o, t));
        let d = (turn_bits(t, s.phash) ^ turned.phash).count_ones();
        assert!(d <= 4, "turn {t}: {d} bits");
        assert!(suspect(&s, &turned, t), "turn {t} not a suspect");
        // The pair can be stored either way round.
        assert!(suspect(&turned, &s, inverse(t)), "inverse of turn {t}");
    }
}

#[test]
fn turns_compose_like_the_pictures() {
    let p = 0x0123_4567_89AB_CDEEu64; // DC bit 0
    let mut seen = std::collections::HashSet::new();
    for t in 0..8u8 {
        assert_eq!(turn_bits(inverse(t), turn_bits(t, p)), p, "turn {t}");
        seen.insert(turn_bits(t, p));
    }
    assert_eq!(seen.len(), 8, "the 8 turns differ");
}

/// Property test: the 9-part search returns exactly what an all-pairs loop does.
#[test]
fn band_search_matches_brute_force() {
    let mut r = Rng(0xDEAD_BEEF);
    let mut hashes: Vec<u64> = (0..5000).map(|_| r.next() & !1).collect();
    // Plant near ones: copies with 1..=10 bits changed.
    for i in 0..500 {
        let mut h = hashes[i * 7];
        for _ in 0..(1 + r.next() % 10) {
            h ^= 1 << (1 + r.next() % 63);
        }
        hashes.push(h);
    }
    let bands = Bands::new(hashes.clone());
    let t = Instant::now();
    let mut found = 0;
    for q in hashes.iter().step_by(3) {
        for turn in [0u8, 3] {
            let q = turn_bits(turn, *q);
            let want: Vec<usize> = hashes.iter().enumerate().filter(|(_, h)| (**h ^ q).count_ones() <= NEAR_BITS).map(|(i, _)| i).collect();
            let got = bands.near(q, NEAR_BITS);
            assert_eq!(got, want);
            found += got.len();
        }
    }
    let queries = hashes.len().div_ceil(3);
    assert!(found > queries + 200, "the planted copies were compared ({found} for {queries} queries)");
    eprintln!("band search: {} queries in {:?}", hashes.len() / 3 * 2, t.elapsed());
}

fn check(a: &RgbImage, b: &RgbImage, t: Turn) -> Verdict {
    let (sa, sb) = (sk(a), sk(b));
    same_frame(&thumb(a, 1024), &thumb(b, 1024), t, sa.is_flat() || sb.is_flat())
}

#[test]
fn close_check_confirms_copies_and_labels_them() {
    let mut times = Vec::new();
    for seed in [3u64, 11, 19] {
        let o = original(seed);
        let cases: Vec<(&str, RgbImage, Turn, bool)> = vec![
            ("half size", scaled(&o, 0.5), 0, false),
            ("quarter size", scaled(&o, 0.25), 0, false),
            ("quality 40", jpeg(&o, 40), 0, false),
            ("turned 90", turn_image(&o, 3), 3, false),
            ("turned 180", turn_image(&o, 6), 6, false),
            ("mirrored", turn_image(&o, 2), 2, false),
            ("warm filter", warm(&o), 0, true),
        ];
        for (name, copy, t, colours) in cases {
            let (ta, tb) = (thumb(&o, 1024), thumb(&copy, 1024));
            let start = Instant::now();
            let v = same_frame(&ta, &tb, t, false);
            times.push(start.elapsed());
            match v {
                Verdict::Same { colours: c, .. } => assert_eq!(c, colours, "scene {seed} {name}: colour label"),
                other => panic!("scene {seed} {name}: {other:?}"),
            }
        }
        // Labels from the verdict and the pixel counts.
        assert_eq!(reason(0, false, (1600 * 1200, 800 * 600)), "smaller");
        assert_eq!(reason(0, false, (1600 * 1200, 1600 * 1200)), "saved");
        assert_eq!(reason(3, false, (1, 1)), "turned");
        assert_eq!(reason(0, true, (1, 1)), "colours");
    }
    times.sort();
    eprintln!("same-frame check (decoded 1024 thumbnails, this build): median {:?}, max {:?}", times[times.len() / 2], times[times.len() - 1]);
}

#[test]
fn near_misses_are_rejected() {
    for seed in [5u64, 13] {
        let o = original(seed);
        let moved = scene(seed, 1600, 1200, 0.12);
        assert!(matches!(check(&o, &moved, 0), Verdict::Different(..)), "scene {seed}: moved subject accepted");
        let other = original(seed + 100);
        assert!(matches!(check(&o, &other, 0), Verdict::Different(..)), "scene {seed}: another scene accepted");
    }
    // Flat pictures: two skies are never copies of each other.
    let (a, b) = (sky(1, 1600, 1200), sky(9, 1600, 1200));
    assert!(sk(&a).is_flat() && sk(&b).is_flat());
    assert!(matches!(check(&a, &b, 0), Verdict::Different(..)), "two skies accepted");
    // G3: camera shots a second apart are a burst; a copy that lost its sub-seconds is not.
    assert!(different_shots(Some("2024-07-14T19:05:33"), Some("2024-07-14T19:05:34")));
    // What follows second 19 is the time zone, never sub-seconds (card 320).
    assert!(!different_shots(Some("2024-07-14T19:05:33+01:00"), Some("2024-07-14T19:05:33+02:00")));
    assert!(!different_shots(Some("2024-07-14T19:05:33"), None));
}

pub(super) fn save_jpeg(img: &RgbImage, f: &std::path::Path) {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgb8)
        .unwrap();
    std::fs::write(f, out).unwrap();
}

pub(super) fn add_photo(ix: &Index, n: usize, thumb: &str) {
    ix.conn()
        .execute(
            "INSERT INTO photos(path, folder, name, size, mtime_ns, media, hash, state, thumb, width, height) VALUES(?1, 'f', ?1, 1, 1, 'image/jpeg', ?2, 1, ?2, 1600, 1200)",
            rusqlite::params![format!("f/{n}.jpg"), thumb],
        )
        .unwrap();
}

/// The back-fill writes each sketch as it goes: stopped half way (the index closed), it carries
/// on after a restart without doing any twice; then the search finds the copies, a version bump
/// hashes again, and the sweep forgets pictures that went.
#[test]
fn backfill_resumes_after_a_restart_and_sweep_forgets() {
    let dir = std::env::temp_dir().join(format!("lookalike-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("index.db");
    let mut keys = Vec::new();
    for i in 0..12u64 {
        let key = format!("{:064x}", i + 1);
        // Pictures 0..6 are scenes; 6..12 their half-size copies.
        let img = if i < 6 { original(i + 1) } else { scaled(&original(i - 5), 0.5) };
        save_jpeg(&thumb(&img, 256), &dir.join(format!("{key}.jpg")));
        keys.push(key);
    }
    let path_of = |k: &str| Some(dir.join(format!("{k}.jpg")));
    {
        let ix = Index::open(&db).unwrap();
        for (n, k) in keys.iter().enumerate() {
            add_photo(&ix, n, k);
        }
        assert_eq!(backfill(&ix, &path_of, 5).unwrap(), 5);
    } // stopped
    let ix = Index::open(&db).unwrap();
    assert_eq!(counts(&ix).unwrap()[0], 5);
    let t = Instant::now();
    assert_eq!(backfill(&ix, &path_of, 100).unwrap(), 7);
    let per = t.elapsed() / 7;
    assert_eq!(backfill(&ix, &path_of, 100).unwrap(), 0, "nothing done twice");
    assert_eq!(counts(&ix).unwrap()[0], 12);
    eprintln!("back-fill: {per:?} per picture (read + decode + sketch, this build)");
    assert_eq!(search(&ix).unwrap(), 12);
    assert_eq!(search(&ix).unwrap(), 0, "searched once");
    let pairs = pending(&ix, 100).unwrap();
    let mut got: Vec<(String, String)> = pairs.iter().map(|p| (p.a.clone(), p.b.clone())).collect();
    got.sort();
    let want: Vec<(String, String)> = (0..6).map(|i| (keys[i].clone(), keys[i + 6].clone())).collect();
    assert_eq!(got, want, "each scene pairs with its own copy only");
    // A newer hash version hashes again.
    ix.conn().execute("UPDATE lookalike_hash SET version = 0 WHERE thumb = ?1", [&keys[0]]).unwrap();
    assert_eq!(todo(&ix, 100).unwrap(), vec![keys[0].clone()]);
    backfill(&ix, &path_of, 100).unwrap();
    // A verdict is kept; a picture that went takes its sketch and pairs with it.
    decide(&ix, &keys[1], &keys[7], SAME, "smaller", 0, 0.95).unwrap();
    assert_eq!(pending(&ix, 100).unwrap().len(), 5);
    ix.conn().execute("DELETE FROM photos WHERE thumb = ?1", [&keys[0]]).unwrap();
    sweep(&ix).unwrap();
    assert_eq!(counts(&ix).unwrap()[0], 11);
    assert_eq!(pending(&ix, 100).unwrap().len(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_thumbnail_is_marked_and_skipped() {
    let dir = std::env::temp_dir().join(format!("lookalike-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let ix = Index::open(&dir.join("index.db")).unwrap();
    add_photo(&ix, 0, &format!("{:064x}", 99));
    assert_eq!(backfill(&ix, &|_| None, 10).unwrap(), 1);
    assert_eq!(backfill(&ix, &|_| None, 10).unwrap(), 0, "not retried in a loop");
    assert_eq!(search(&ix).unwrap(), 0, "an unreadable thumbnail is never a suspect");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn grey_sketch_of_a_tiny_picture_does_not_panic() {
    let s = sketch(&GrayImage::new(1, 1));
    assert!(s.is_flat());
}

/// A library like the 18k bench's: `groups` generated scenes, each saved `per` times with
/// different EXIF (so different files, the same sketch give or take a bit or two).
pub(super) fn bench_like(groups: u64, per: u64) -> (std::path::PathBuf, Index) {
    let dir = std::env::temp_dir().join(format!("lookalike-bench-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let ix = Index::open(&dir.join("index.db")).unwrap();
    let mut r = Rng(7);
    for g in 0..groups {
        let base = r.next() & !1;
        let dhash = r.next();
        for i in 0..per {
            let noise = if i % 3 == 0 { 0 } else { 1u64 << (1 + r.next() % 63) };
            let s = Sketch { phash: base ^ noise, dhash, w: 160, h: 120, flat: 400 };
            put(&ix, &format!("{g:02}{i:062x}"), Some(&s)).unwrap();
        }
    }
    (dir, ix)
}

fn pair_count(ix: &Index) -> i64 {
    ix.conn().query_row("SELECT COUNT(*) FROM lookalike_pair", [], |r| r.get(0)).unwrap()
}

fn pairs(ix: &Index) -> Vec<(String, String, i64, i64)> {
    let mut s = ix.conn().prepare("SELECT a, b, turn, tier FROM lookalike_pair ORDER BY a, b").unwrap();
    s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

/// Card 206: small steps find exactly the pairs of one search of everything, every sketch is
/// searched once, and a step stops at its pair budget.
#[test]
fn search_in_small_steps_finds_the_same_pairs() {
    let (d1, whole) = bench_like(4, 30);
    let (d2, steps) = bench_like(4, 30);
    assert_eq!(search_step(&whole, usize::MAX, usize::MAX).unwrap(), 120);
    let mut n = 0;
    let mut count = 0;
    loop {
        match search_step(&steps, 7, 50).unwrap() {
            0 => break,
            k => {
                assert!(k <= 7);
                // Each sketch has ~29 look-alikes: the budget of 50 ends a step after 2 or 3.
                assert!(k < 7, "the pair budget ends a step early");
                n += k;
                count += 1;
            }
        }
    }
    assert_eq!(n, 120, "every sketch searched once");
    assert!(count > 120 / 7);
    let found = pairs(&whole);
    // Card 207: every third copy is identical (10 per scene): one of them searches, the other 9
    // link to it alone.
    let same = found.iter().filter(|p| p.3 == TIER_IDENTICAL).count();
    assert!(same >= 4 * 9, "{same}");
    assert!(found.len() < 4 * 30 * 29 / 2 - 4 * 30, "{}", found.len());
    assert_eq!(pairs(&steps), found);
    assert_eq!(search(&steps).unwrap(), 0, "nothing left");
    let _ = std::fs::remove_dir_all(d1);
    let _ = std::fs::remove_dir_all(d2);
}

/// Card 206: a sketch made again while a step compared (the index let go) stays new.
#[test]
fn a_sketch_made_again_during_a_step_is_searched_again() {
    let (dir, ix) = bench_like(1, 3);
    let all = search_load(&ix).unwrap();
    let (pairs, done) = search_pairs(&all, usize::MAX, usize::MAX);
    assert_eq!(done.len(), 3);
    let again = Sketch { phash: !done[0].1.phash & !1, ..done[0].1 };
    put(&ix, &done[0].0, Some(&again)).unwrap();
    search_save(&ix, &pairs, &done).unwrap();
    let left: Vec<String> = search_load(&ix).unwrap().into_iter().filter(|r| r.2).map(|r| r.0).collect();
    assert_eq!(left, vec![done[0].0.clone()]);
    assert_eq!(search(&ix).unwrap(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

/// Measurement (card 206): `LOOKALIKE_BENCH=groups,per cargo test --release -- --ignored search_cost`.
/// Prints the longest step (the index is held that long) and the totals.
#[test]
#[ignore]
fn search_cost_on_a_bench_like_library() {
    let spec = std::env::var("LOOKALIKE_BENCH").unwrap_or_else(|_| "6,300".into());
    let (g, p) = spec.split_once(',').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).unwrap();
    let (dir, ix) = bench_like(g, p);
    let t = Instant::now();
    let (mut steps, mut longest, mut n, mut holds) = (0, std::time::Duration::ZERO, 0, Vec::new());
    loop {
        // Held: the read and the save (the worker compares with the index let go).
        let s = Instant::now();
        let all = search_load(&ix).unwrap();
        let held = s.elapsed();
        let (pairs, done) = search_pairs(&all, SEARCH_BATCH, SEARCH_PAIRS);
        let s = Instant::now();
        search_save(&ix, &pairs, &done).unwrap();
        let (read, save) = (held, s.elapsed());
        holds.push(read + save);
        if read + save > longest {
            longest = read + save;
            eprintln!("BENCH step {steps}: read {read:?}, save {save:?}");
        }
        if done.is_empty() {
            break;
        }
        n += done.len();
        steps += 1;
    }
    eprintln!(
        "BENCH steps: {} sketches, {n} searched in {steps} steps, {} pairs, {:?} in all, longest hold of the index {longest:?}, median {:?}",
        g * p,
        pair_count(&ix),
        t.elapsed(),
        {
            holds.sort();
            holds[holds.len() / 2]
        }
    );
    let _ = std::fs::remove_dir_all(dir);
}

// ---- Card 320: burst frames are "Taken a moment apart", never "Saved again" ----

fn shot(taken: Option<&str>, camera: bool, subsec: Option<&str>, scan: Option<&str>) -> Shot {
    Shot { taken: taken.map(str::to_string), camera, subsec: subsec.map(str::to_string), scan: scan.map(str::to_string) }
}

#[test]
fn burst_frames_in_one_second_are_a_moment_apart() {
    let t = Some("2019-12-02T13:06:45");
    let a = shot(t, true, Some("0480"), Some("aa"));
    let b = shot(t, true, Some("0920"), Some("bb"));
    assert_eq!(gate(&a, &b), Gate::Moment, "other sub-seconds, other picture data: a moment apart");
    // Without the picture hash (not a JPEG) the sub-seconds alone decide.
    assert_eq!(gate(&shot(t, true, Some("970"), None), &shot(t, true, Some("873"), None)), Gate::Moment);
    // Different seconds with camera details stay a burst (not look-alikes at all).
    assert_eq!(gate(&a, &shot(Some("2019-12-02T13:06:46"), true, Some("0480"), Some("cc"))), Gate::Burst);
}

#[test]
fn sub_seconds_compare_as_a_fraction() {
    assert!(same_fraction("0480", "048"));
    assert!(same_fraction("5", "50"));
    assert!(!same_fraction("0480", "0920"));
    let t = Some("2019-12-02T13:06:45");
    assert_eq!(gate(&shot(t, true, Some("0480"), Some("aa")), &shot(t, true, Some("048"), Some("bb"))), Gate::Check, "an editor's re-save");
    // One without sub-seconds (an editor dropped them): not a different shot.
    assert_eq!(gate(&shot(t, true, Some("0480"), Some("aa")), &shot(t, true, None, Some("bb"))), Gate::Check);
    // Time zones alone never make a burst.
    assert_eq!(
        gate(&shot(Some("2019-12-02T13:06:45+01:00"), true, None, None), &shot(Some("2019-12-02T13:06:45+02:00"), true, None, None)),
        Gate::Check
    );
}

#[test]
fn identical_picture_data_is_always_saved_again() {
    // Rewritten dates and sub-seconds, no camera details: the same picture data is a re-save.
    let a = shot(Some("2010-05-01T10:00:00"), false, Some("1"), Some("same"));
    let b = shot(Some("2015-01-01T09:00:00"), false, Some("2"), Some("same"));
    assert_eq!(gate(&a, &b), Gate::Check);
    // ... and with camera details in different seconds too.
    assert_eq!(gate(&shot(a.taken.as_deref(), true, None, Some("same")), &shot(b.taken.as_deref(), true, None, Some("same"))), Gate::Check);
    // Other picture data 10 s apart without camera details: a moment apart; unknown data: checked.
    let c = shot(Some("2010-05-01T10:00:10"), false, None, Some("other"));
    assert_eq!(gate(&a, &c), Gate::Moment);
    assert_eq!(gate(&shot(a.taken.as_deref(), false, None, None), &c), Gate::Check);
    // A real file: the picture hash ignores metadata (an APP segment added), and sees a change.
    let img = scene(1, 64, 48, 0.0);
    let mut plain = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut plain, 85).write_image(img.as_raw(), 64, 48, image::ExtendedColorType::Rgb8).unwrap();
    let mut tagged = plain[..2].to_vec();
    tagged.extend_from_slice(&[0xFF, 0xE5, 0x00, 0x08, b'n', b'o', b't', b'e', b'x', b'y']);
    tagged.extend_from_slice(&plain[2..]);
    let (pa, ta) = (super::decode::shot_marks(&plain), super::decode::shot_marks(&tagged));
    assert!(pa.1.is_some());
    assert_eq!(pa.1, ta.1, "metadata does not change the picture hash");
    let mut other = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut other, 60).write_image(img.as_raw(), 64, 48, image::ExtendedColorType::Rgb8).unwrap();
    assert_ne!(super::decode::shot_marks(&other).1, pa.1);
    assert_eq!(super::decode::shot_marks(b"not a jpeg"), (None, None));
}

/// Card 319 review round 2 (James 10 Dec: only true re-saves may be binned): "saved" needs
/// evidence of the same framing. A 2% cut on every side (saved small or scaled back up) and a 4%
/// cut on one side are "cropped"; a uniform resize and a lower-quality re-save stay "saved", and
/// a half-size copy is "smaller" (which stays too).
#[test]
fn saved_needs_the_same_framing() {
    for seed in [3u64, 11, 19] {
        let o = original(seed);
        let (w, h) = o.dimensions();
        let label = |c: &RgbImage| -> &'static str {
            match same_frame(&thumb(&o, 1024), &thumb(c, 1024), 0, false) {
                Verdict::Same { colours, shift_pct, .. } => super::lookalike_ai::crop_reason(
                    0,
                    colours,
                    false,
                    shift_pct,
                    ((u64::from(w), u64::from(h)), (u64::from(c.width()), u64::from(c.height()))),
                ),
                Verdict::Different(..) => "different",
            }
        };
        let (cx, cy) = (w / 50, h / 50);
        let all = imageops::crop_imm(&o, cx, cy, w - 2 * cx, h - 2 * cy).to_image();
        let all_up = imageops::resize(&all, w, h, imageops::FilterType::Lanczos3);
        let one = imageops::crop_imm(&o, 0, 0, w - w / 25, h).to_image();
        assert_ne!(label(&all), "saved", "scene {seed}: 2% off every side");
        assert_ne!(label(&all_up), "saved", "scene {seed}: 2% off every side, scaled back up");
        assert_ne!(label(&one), "saved", "scene {seed}: 4% off one side");
        assert_eq!(label(&scaled(&o, 0.9)), "saved", "scene {seed}: a uniform 90% resize");
        assert_eq!(label(&jpeg(&o, 40)), "saved", "scene {seed}: saved again at quality 40");
        assert_eq!(label(&scaled(&o, 0.5)), "smaller", "scene {seed}: half size");
    }
    assert!(same_framing((1600, 1200), (800, 600), 0) && same_framing((1600, 1200), (1600, 1200), 1));
    assert!(!same_framing((1600, 1200), (1600, 1190), 0), "a shape 0.8% off");
    assert!(!same_framing((0, 0), (1600, 1200), 0) && !same_framing((1600, 1200), (1600, 1200), 2));
}

/// The largest gap between two pictures' channel means (of 255), measured the way the close check
/// does: both 1024 thumbnails brought to the working size.
fn mean_gap(a: &RgbImage, b: &RgbImage) -> f32 {
    let (ta, tb) = (thumb(a, 1024), thumb(b, 1024));
    let (w, h) = (WORK, WORK * ta.height() / ta.width().max(1));
    let tri = imageops::FilterType::Triangle;
    let (sa, sb) = (colour_stats(&imageops::resize(&ta, w, h, tri)), colour_stats(&imageops::resize(&tb, w, h, tri)));
    (0..3).map(|i| (sa[i] - sb[i]).abs()).fold(0.0, f32::max)
}

/// `amount` added to the red channel (of 255).
fn redder(img: &RgbImage, amount: u8) -> RgbImage {
    RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let [r, g, b] = img.get_pixel(x, y).0;
        Rgb([r.saturating_add(amount), g, b])
    })
}

/// Card 319 v3 S1 (M1): JPEG re-saves at quality 60-95 and resizes move a mean by under 3/255
/// and read "saved"; an 8/255 shift reads "colours" (threshold 6/255, was 12).
#[test]
fn resaves_stay_saved_and_a_small_colour_shift_is_colours() {
    let mut worst = 0f32;
    for seed in [3u64, 11, 19] {
        let o = original(seed);
        let (w, h) = o.dimensions();
        let label = |c: &RgbImage| -> &'static str {
            match same_frame(&thumb(&o, 1024), &thumb(c, 1024), 0, false) {
                Verdict::Same { colours, shift_pct, .. } => super::lookalike_ai::crop_reason(
                    0,
                    colours,
                    false,
                    shift_pct,
                    ((u64::from(w), u64::from(h)), (u64::from(c.width()), u64::from(c.height()))),
                ),
                Verdict::Different(..) => "different",
            }
        };
        let mut copies: Vec<(String, RgbImage)> = [60u8, 70, 80, 90, 95].iter().map(|&q| (format!("quality {q}"), jpeg(&o, q))).collect();
        copies.push(("resize 90%".into(), scaled(&o, 0.9)));
        copies.push(("resize 95% + quality 75".into(), jpeg(&scaled(&o, 0.95), 75)));
        for (name, c) in &copies {
            let gap = mean_gap(&o, c);
            worst = worst.max(gap);
            assert!(gap < 3.0, "scene {seed} {name}: mean moved {gap:.2}/255");
            assert_eq!(label(c), "saved", "scene {seed} {name}");
        }
        let shifted = redder(&o, 8);
        assert!(mean_gap(&o, &shifted) > 6.0, "scene {seed}: the shift really moved the mean");
        assert_eq!(label(&shifted), "colours", "scene {seed}: an 8/255 colour shift");
        assert_eq!(label(&jpeg(&shifted, 85)), "colours", "scene {seed}: an 8/255 shift, saved again");
    }
    eprintln!("re-saves and resizes: largest mean move {worst:.2}/255");
}

/// Card 319 v3 S1: a "saved" label judged under the old 12/255 threshold (check version 3) is not
/// final any more: no reader takes it as a same-look pair, and the checker picks it up again.
#[test]
fn a_saved_label_from_the_old_threshold_is_judged_again() {
    const BEFORE_6_255: i64 = 3;
    assert!(CHECK_VERSION > BEFORE_6_255, "the threshold change bumps the check version");
    let dir = std::env::temp_dir().join(format!("lookalike-s1-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let ix = Index::open(&dir.join("index.db")).unwrap();
    let (a, b) = (format!("{:064x}", 1), format!("{:064x}", 2));
    for (n, k) in [&a, &b].iter().enumerate() {
        add_photo(&ix, n, k);
        ix.conn()
            .execute(
                "INSERT INTO lookalike_hash(thumb, phash, dhash, w, h, flat, version) VALUES(?1, 0, 0, 1600, 1200, 0, ?2)",
                rusqlite::params![k, HASH_VERSION],
            )
            .unwrap();
    }
    ix.conn()
        .execute(
            "INSERT INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, ?3, ?4, 'saved', 0)",
            rusqlite::params![a, b, BEFORE_6_255, SAME],
        )
        .unwrap();
    let count =
        |cond: String| -> i64 { ix.conn().query_row(&format!("SELECT COUNT(*) FROM lookalike_pair WHERE {cond}"), [], |r| r.get(0)).unwrap() };
    assert_eq!(count(final_sql(SAME)), 0, "an old 'saved' label never makes a same-look pair");
    assert_eq!(count(not_final_sql()), 1, "it counts as waiting");
    assert_eq!(pending(&ix, 10).unwrap().len(), 1, "the close check judges it again");
    let _ = std::fs::remove_dir_all(&dir);
}
