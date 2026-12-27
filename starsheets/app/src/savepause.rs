//! Card 667: how long the page waits after a save that failed before it sends it again (files.rs, when it
//! saves by itself). Without a pause it sent the whole file again at once, tens of times a second.

/// After the first failure, in ms; twice as long after each further one in a row, at most [`LONGEST`].
pub(crate) const FIRST: f64 = 2_000.0;
pub(crate) const LONGEST: f64 = 60_000.0;
/// New typing, or asking for a save, shortens the wait to this long after the last failure.
pub(crate) const AFTER_TYPING: f64 = 5_000.0;

#[derive(Debug, Default)]
pub(crate) struct SavePause {
    failures: u32,
    failed_at: f64,
    until: f64,
}

impl SavePause {
    /// A save failed at `now` (ms).
    pub(crate) fn failed(&mut self, now: f64) {
        self.failures = self.failures.saturating_add(1);
        self.failed_at = now;
        self.until = now + (FIRST * 2f64.powi(self.failures.min(16) as i32 - 1)).min(LONGEST);
    }

    /// The file changed, or somebody asked for a save.
    pub(crate) fn typed(&mut self) {
        self.until = self.until.min(self.failed_at + AFTER_TYPING);
    }

    /// It worked, or what stood in its way may be gone (back online, signed in again): no waiting any more.
    pub(crate) fn over(&mut self) {
        *self = SavePause::default();
    }

    /// How long still to wait, in ms (0: send now).
    pub(crate) fn left(&self, now: f64) -> f64 {
        (self.until - now).max(0.0)
    }
}
