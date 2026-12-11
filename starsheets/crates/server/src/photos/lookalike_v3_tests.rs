//! Card 319 v3 S3: the Look-alikes answer's versions, version best copies and default Keep/Bin
//! (spec v3 rules 2-4 and 6), through the real route; the old fields stay as they were.

use super::best_copy::{V3In, v3_columns};
use starbase_design::lookalike_rule::{Bucket, Details, Hard, Why};
use starbase_design::lookalike_versions::Pair;

fn col(key: &str, pos: usize, hard: Option<Hard>) -> V3In {
    V3In { key: key.into(), pos, moment: false, alone: false, hard, details: Details::default() }
}

/// S2 data review (must): another person's copy ranked first never becomes the version best
/// over my copies, so one of mine is kept by default (else every copy of mine defaults to Bin
/// and Keep refuses).
#[test]
fn a_hard_copy_ranked_first_never_takes_my_keep() {
    let cols = [col("ben/a.jpg", 0, Some(Hard::NotMine)), col("me/b.jpg", 1, None), col("me/c.jpg", 2, None)];
    let edges = [(0, 1, Pair::Saved), (0, 2, Pair::Saved), (1, 2, Pair::Saved)];
    let out = v3_columns(&cols, &edges);
    assert_eq!((out[1].bucket, out[1].why), (Bucket::Keep, Why::Best), "my best copy is kept: {out:?}");
    assert_eq!(out[2].bucket, Bucket::Bin, "{out:?}");
    assert_eq!(out[2].best, 1, "{out:?}");
    assert_eq!(out[0].bucket, Bucket::Hard, "{out:?}");
    // Still reading (mine) is Hard too: the next copy of mine is the best.
    let cols = [col("me/a.jpg", 0, Some(Hard::Reading)), col("me/b.jpg", 1, None)];
    let out = v3_columns(&cols, &[(0, 1, Pair::Saved)]);
    assert_eq!((out[1].bucket, out[1].why), (Bucket::Keep, Why::Best), "{out:?}");
}
