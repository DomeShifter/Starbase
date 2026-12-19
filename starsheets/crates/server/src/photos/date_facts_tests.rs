//! Card 390 S3a: each picture's DATE fact (what `real_taken` worked out from the picture's own
//! bytes) is kept in the photos index, so a Look-alikes build after a restart or a deploy reads
//! no picture it read before. Counted by reads, never by time.

use super::lookalike_fill_date_tests::{A, B, OLD_EXIF, taken, two};
use super::lookalike_giver_tests::fresh;
use super::*;
use crate::Shared;

/// How often each of a.jpg and b.jpg was read for its date.
fn reads(app: &Shared) -> (usize, usize) {
    (super::real_taken::reads(&app.store.root, A), super::real_taken::reads(&app.store.root, B))
}

/// A restart: nothing held in memory stays (the dates, the kept Look-alikes answer).
fn restart(app: &Shared) {
    super::real_taken::restart();
    super::library::drop_kept(&service(&app.store).unwrap());
}

/// Both copies record a real taken date, so both are read for it.
pub(super) async fn dated(what: &str) -> Shared {
    two(what, taken(&jpeg(&halves(80, 60)), OLD_EXIF), taken(&jpeg(&halves(72, 54)), OLD_EXIF)).await
}

/// The goal of the slice: after a restart the second build reads no picture (the live log's
/// `E_misses=0`). Positive control: the first build read both.
#[tokio::test]
async fn after_a_restart_the_second_build_reads_no_picture() {
    let app = dated("lk-facts-restart").await;
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    let first = reads(&app);
    assert!(first.0 >= 1 && first.1 >= 1, "setup: the first build read both pictures: {first:?} {g}");
    restart(&app);
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), first, "the second build after a restart read a picture again: {g}");
}
