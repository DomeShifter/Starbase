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
    /// The waiting one replaces a missing or older picture of a document nobody has changed: it can
    /// wait until nobody is busy with the page ([`ThumbPlan::waits_for_quiet`]).
    repair: bool,
    /// When somebody last typed, clicked or scrolled (ms).
    busy: f64,
}

/// The server's mark for how the pictures are drawn, in their address tag; see [`etag`].
pub const DRAW_TAG: &str = "d2";
/// How long nobody has typed or scrolled before an unchanged document's picture is drawn.
pub const QUIET_MS: f64 = 3_000.0;

/// The tag of the preview picture of `version`: the light one, or the one for dark mode. Any other
/// tag is an older picture, or the light one in the place of a dark one that is missing.
pub fn etag(version: &str, dark: bool) -> String {
    format!("\"{DRAW_TAG}/{version}{}\"", if dark { "/dark" } else { "" })
}

impl ThumbPlan {
    /// A save went through: a new picture is waiting, due [`THUMB_MS`] after the last one.
    pub fn after_save(&mut self, now: f64) {
        self.due = Some((self.last + THUMB_MS).max(now));
        self.repair = false;
    }

    /// The file has no picture at all: one is due now.
    pub fn ask_now(&mut self, now: f64) {
        self.due = Some(now);
    }

    /// The document was opened and a picture of it is missing or older: drawn once it is quiet. A
    /// picture already waiting after a save does the same work.
    pub fn repair(&mut self, now: f64) {
        if self.due.is_none() {
            (self.due, self.repair) = (Some(now), true);
        }
    }

    /// Somebody typed, clicked or scrolled.
    pub fn busy(&mut self, now: f64) {
        self.busy = now;
    }

    /// Milliseconds until nobody has been busy for [`QUIET_MS`].
    pub fn quiet_in(&self, now: f64) -> f64 {
        (self.busy + QUIET_MS - now).max(0.0)
    }

    /// Whether the waiting picture must wait for a quiet moment.
    pub fn waits_for_quiet(&self) -> bool {
        self.repair && self.due.is_some()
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
            self.repair = false;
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
    fn a_repair_waits_for_quiet_and_a_save_does_not() {
        let mut p = ThumbPlan::default();
        p.busy(10_000.0);
        p.repair(10_500.0);
        assert!(p.waits_for_quiet() && p.quiet_in(10_500.0) == 2_500.0 && p.quiet_in(13_000.0) == 0.0);
        p.after_save(11_000.0);
        assert!(!p.waits_for_quiet(), "a save's picture goes as before");
        p.repair(11_500.0);
        assert!(!p.waits_for_quiet(), "and does the repair's work too");
        assert!(p.take(11_500.0 + THUMB_MS, false));
        p.repair(60_000.0);
        assert!(p.take(60_000.0, false) && !p.waits_for_quiet(), "sent once");
    }

    #[test]
    fn only_the_right_look_of_this_version_has_the_tag() {
        assert_eq!(etag("a-1", false), "\"d2/a-1\"");
        assert_eq!(etag("a-1", true), "\"d2/a-1/dark\"");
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
