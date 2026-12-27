//! Card 667: the pause after a save that failed.

use crate::savepause::{AFTER_TYPING, FIRST, LONGEST, SavePause};

/// The tries a page makes in `ms` when every save fails at once, asked every 16 ms (each frame).
fn tries(ms: f64, mut each: impl FnMut(&mut SavePause, f64)) -> Vec<f64> {
    let (mut p, mut at, mut now) = (SavePause::default(), Vec::new(), 1_000.0);
    while now < 1_000.0 + ms {
        each(&mut p, now);
        if p.left(now) <= 0.0 {
            at.push(now);
            p.failed(now);
        }
        now += 16.0;
    }
    at
}

fn gaps(at: &[f64]) -> Vec<f64> {
    at.windows(2).map(|w| ((w[1] - w[0]) / 1000.0).round()).collect()
}

#[test]
fn a_refused_save_waits_longer_each_time_up_to_a_minute() {
    let at = tries(300_000.0, |_, _| {});
    assert_eq!(gaps(&at), [2.0, 4.0, 8.0, 16.0, 32.0, 60.0, 60.0, 60.0]);
    let mut p = SavePause::default();
    for _ in 0..100 {
        p.failed(0.0);
    }
    assert_eq!(p.left(0.0), LONGEST, "no overflow after many failures");
}

#[test]
fn typing_all_the_time_sends_at_most_once_per_few_seconds() {
    let at = tries(60_000.0, |p, _| p.typed());
    assert_eq!(gaps(&at)[..4], [2.0, 4.0, 5.0, 5.0], "never longer than a short wait, never sooner than its own");
    assert!(gaps(&at)[2..].iter().all(|g| *g == AFTER_TYPING / 1000.0), "{:?}", gaps(&at));
}

#[test]
fn typing_long_after_the_last_try_sends_at_once() {
    let mut p = SavePause::default();
    for _ in 0..8 {
        p.failed(0.0);
    }
    assert_eq!(p.left(30_000.0), 30_000.0);
    p.typed();
    assert_eq!(p.left(30_000.0), 0.0);
    p.failed(30_000.0);
    assert_eq!(p.left(30_000.0), LONGEST, "one more failure: as long as before");
}

#[test]
fn a_save_that_worked_starts_again_from_the_shortest() {
    let mut p = SavePause::default();
    assert_eq!(p.left(0.0), 0.0, "nothing failed: no waiting");
    for _ in 0..4 {
        p.failed(10.0);
    }
    p.over();
    assert_eq!(p.left(10.0), 0.0);
    p.typed();
    assert_eq!(p.left(10.0), 0.0);
    p.failed(10.0);
    assert_eq!(p.left(10.0), FIRST);
}
