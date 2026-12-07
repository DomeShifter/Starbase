//! When a document's Drive preview picture is sent (card 266), the same for StarDocs and Slides.
//!
//! Typing is throttled: a picture is sent at most every [`THUMB_MS`]. But a picture still waiting
//! when the document is left (tab closed, back to Drive) is sent at once, so Drive never keeps
//! the generic icon after a quick edit. No browser here, so it is unit-tested natively.

/// Fewest milliseconds between two pictures while the document stays open.
pub const THUMB_MS: f64 = 30_000.0;

/// The timing of the preview pictures of one open document.
#[derive(Clone, Debug, Default)]
pub struct ThumbPlan {
    /// When the next picture is due (set by a save), if one is waiting.
    due: Option<f64>,
    /// When the last one was sent (ms).
    last: f64,
}

impl ThumbPlan {
    /// A save went through: a new picture is waiting, due [`THUMB_MS`] after the last one.
    pub fn after_save(&mut self, now: f64) {
        self.due = Some((self.last + THUMB_MS).max(now));
    }

    /// The file has no picture at all: one is due now.
    pub fn ask_now(&mut self, now: f64) {
        self.due = Some(now);
    }

    /// A picture is waiting to be sent.
    pub fn pending(&self) -> bool {
        self.due.is_some()
    }

    /// Whether the waiting picture's time has come.
    pub fn is_due(&self, now: f64) -> bool {
        self.due.is_some_and(|d| d <= now)
    }

    /// True once if the waiting picture should be sent now: its time has come, or the document is
    /// being left (`leaving`: the throttle no longer applies). Marks it sent.
    pub fn take(&mut self, now: f64, leaving: bool) -> bool {
        if self.due.is_some() && (leaving || self.is_due(now)) {
            self.due = None;
            self.last = now;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_with_a_waiting_picture_sends_it_once() {
        let mut p = ThumbPlan { last: 1_000.0, ..Default::default() };
        p.after_save(5_000.0); // quick edit: due at 31 000
        assert!(!p.take(6_000.0, false), "typing keeps the throttle");
        assert!(p.take(6_000.0, true), "leaving sends it");
        assert!(!p.take(6_500.0, true), "and only once");
    }

    #[test]
    fn nothing_waiting_sends_nothing() {
        let mut p = ThumbPlan::default();
        assert!(!p.take(1.0, true));
        assert!(!p.pending());
    }

    #[test]
    fn throttle_is_unchanged_while_open() {
        let mut p = ThumbPlan::default();
        p.after_save(100_000.0);
        assert!(p.take(100_000.0, false), "first one goes at once");
        p.after_save(110_000.0);
        assert!(!p.take(129_999.0, false));
        assert!(p.take(130_000.0, false), "30 s after the last");
        p.ask_now(131_000.0);
        assert!(p.is_due(131_000.0));
    }
}
