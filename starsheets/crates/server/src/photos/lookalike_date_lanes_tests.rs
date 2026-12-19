//! Card 390 S1: the pictures' dates of a Look-alikes build are read 8 at a time, never more than
//! one long (up to 32 MB) read at once, and the answer is the one a read-one-by-one build gives.
//! The build's `lookalikes stages` line counts what was read.

use super::lookalike_date_read_tests::{png, raw, row_for, saved_tiff};
use super::lookalike_fill_date_tests::{OLD_EXIF, SAVED, SAVED_EXIF, two};
use super::lookalike_giver_tests::OLD;
use super::real_taken::{hook, saved_only_all_lanes};
use super::*;
use crate::Shared;
use std::collections::HashMap;

/// A little more than the first part a date read takes (256 KB).
const PAD: usize = 300 << 10;

/// The files of one set: `kind` 0 a real date at the start of a RAW (not read on), 1 a PNG with
/// only a saved date past its first part (a long read, answer `Some(true)`), 2 no date in the
/// index (not read), 3 a row whose file is gone (unreadable: not known).
fn kind_of(i: usize) -> usize {
    [0, 1, 0, 2, 1, 3, 0, 1][i % 8]
}

/// Writes `n` files under `tag` and gives their rows, in order.
pub(super) fn set(app: &Shared, tag: &str, n: usize) -> Vec<super::index::Row> {
    (0..n)
        .map(|i| {
            let path = format!("ada/T/{tag}{i}.{}", if kind_of(i) == 1 { "png" } else { "dng" });
            let (bytes, taken) = match kind_of(i) {
                1 => (png(&saved_tiff(SAVED_EXIF), PAD), SAVED),
                _ => (raw(OLD_EXIF, 4096), OLD),
            };
            std::fs::write(app.store.full(&path), bytes).unwrap();
            let mut r = row_for(app, &path, taken);
            match kind_of(i) {
                2 => r.meta.taken = None,
                3 => std::fs::remove_file(app.store.full(&path)).unwrap(),
                _ => {}
            }
            r
        })
        .collect()
}

fn answers(all: &HashMap<String, Option<bool>>, rows: &[super::index::Row]) -> Vec<Option<bool>> {
    rows.iter().map(|r| super::real_taken::of(all, &r.path)).collect()
}

async fn app(what: &str) -> Shared {
    two(what, jpeg(&halves(80, 60)), jpeg(&halves(72, 54))).await
}

/// The same files read in 1 lane and in 8 give the same answer for every row, also when the
/// reads end in the opposite order (the first rows wait longest): results go by row, not by
/// the order the reads end in. Mixed: a real date, a saved date (long read), no date, a file
/// that is gone (never `Some(false)`).
#[tokio::test]
async fn parallel_date_reads_give_the_same_answers_as_one_by_one() {
    let app = app("lk-lanes-same").await;
    let (one, many) = (set(&app, "o", 24), set(&app, "m", 24));
    for (i, r) in many.iter().enumerate() {
        hook::pause(&app.store.root, &r.path, 5 * (24 - i as u64));
    }
    let (a, sa) = saved_only_all_lanes(&app, one.clone(), 1).await;
    let (b, sb) = saved_only_all_lanes(&app, many.clone(), 8).await;
    let (a, b) = (answers(&a, &one), answers(&b, &many));
    assert_eq!(a, b, "8 lanes gave other answers than 1");
    let want: Vec<Option<bool>> =
        (0..24).map(|i| [Some(false), Some(true), Some(false), Some(false), Some(true), None, Some(false), Some(true)][i % 8]).collect();
    assert_eq!(a, want, "setup: the answers the files give");
    assert_eq!((sa.line().contains("E_lanes=1"), sb.line().contains("E_lanes=8")), (true, true), "{} / {}", sa.line(), sb.line());
}

/// A file that cannot be read is not known (`None`), in a lane as in a single run: never "has a
/// real date", and the rows next to it keep their own answers.
#[tokio::test]
async fn an_unreadable_file_is_still_not_known_in_parallel() {
    let app = app("lk-lanes-gone").await;
    let rows = set(&app, "g", 8);
    let (all, s) = saved_only_all_lanes(&app, rows.clone(), 8).await;
    assert_eq!(super::real_taken::of(&all, &rows[5].path), None, "the file that is gone");
    assert_eq!(super::real_taken::of(&all, &rows[0].path), Some(false), "its neighbour");
    assert!(s.line().contains(" E_fail=1 "), "{}", s.line());
}

/// 12 pictures whose date needs the long read: never two long reads at once, while the reads of
/// their first parts overlap (mutant: drop the long-read lock).
#[tokio::test]
async fn long_date_reads_go_one_at_a_time() {
    let app = app("lk-lanes-long").await;
    let rows: Vec<_> = (0..12)
        .map(|i| {
            let path = format!("ada/T/l{i}.png");
            std::fs::write(app.store.full(&path), png(&saved_tiff(SAVED_EXIF), PAD)).unwrap();
            hook::pause(&app.store.root, &path, 40);
            row_for(&app, &path, SAVED)
        })
        .collect();
    let (all, s) = saved_only_all_lanes(&app, rows.clone(), 8).await;
    assert_eq!(answers(&all, &rows), vec![Some(true); 12], "setup");
    assert_eq!(hook::most_at_once(&app.store.root, true), 1, "long reads at once: {}", s.line());
    assert!(s.line().contains(" E_long=12 "), "{}", s.line());
    assert!(hook::most_at_once(&app.store.root, false) > 1, "the reads do not overlap: {}", s.line());
}

/// Two people's builds at once together never run more than 8 reads (mutant: a cap per build).
#[tokio::test]
async fn date_reads_never_exceed_eight_lanes_across_two_builds() {
    let app = app("lk-lanes-cap").await;
    let sets = [set(&app, "x", 40), set(&app, "y", 40)];
    for r in sets.iter().flatten() {
        hook::pause(&app.store.root, &r.path, 20);
    }
    let [x, y] = sets;
    let _ = tokio::join!(saved_only_all_lanes(&app, x, 8), saved_only_all_lanes(&app, y, 8));
    let most = hook::most_at_once(&app.store.root, false);
    assert!((2..=8).contains(&most), "reads at once: {most}");
}

/// The stage line counts what was read, checked against a known set (8 files: 3 real dates, 3 long
/// reads, 1 without a date, 1 gone), and again on a second run when 7 answers come from memory.
#[tokio::test]
async fn the_stage_line_counts_what_it_read() {
    let app = app("lk-lanes-line").await;
    let rows = set(&app, "c", 8);
    let (_, s) = saved_only_all_lanes(&app, rows.clone(), 8).await;
    let line = format!("{} ", s.line());
    for f in ["E_files=8", "E_hits=0", "E_misses=7", "E_long=3", "E_fail=1", "E_lanes=8"] {
        assert!(line.contains(&format!("{f} ")), "{f} missing: {line}");
    }
    // The 3 real-date files are read whole once; each long picture: its first part, then all of it.
    let size = |idx: &[usize]| idx.iter().map(|&i| rows[i].size).sum::<u64>();
    let want = size(&[0, 2, 6]) + size(&[1, 4, 7]) + 3 * (256 << 10);
    assert!(line.contains(&format!("E_bytes={want} ")), "bytes {want}: {line}");
    let (_, s) = saved_only_all_lanes(&app, rows, 8).await;
    let line = format!("{} ", s.line());
    for f in ["E_files=8", "E_hits=6", "E_misses=1", "E_long=0", "E_fail=1"] {
        assert!(line.contains(&format!("{f} ")), "second run, {f} missing: {line}");
    }
}
