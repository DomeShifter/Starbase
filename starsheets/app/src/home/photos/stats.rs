//! Test-only measuring counters for the Photos grid (card 312, slice S0). GPU-independent: they
//! count what the client does (uploads per frame, request gaps), never how long drawing takes.
//! The product behaves exactly the same with or without them; only `home:photos` in the test
//! hook (`textures.*`, `requests.*`) reads them.
use std::sync::atomic::{AtomicU64, Ordering};

/// Most grid textures one frame may upload before it counts as "over budget".
pub const UPLOADS_PER_FRAME: usize = 4;
/// Most texture bytes one frame may upload before it counts as "over budget".
pub const BYTES_PER_FRAME: usize = 1 << 20;
const GAPS_KEPT: usize = 20_000;

/// When the oldest reply nobody has taken yet arrived (ms since the epoch, 0 = none).
static PENDING_REPLY_MS: AtomicU64 = AtomicU64::new(0);

#[cfg(target_arch = "wasm32")]
pub fn now_ms() -> f64 {
    js_sys::Date::now()
}
#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// A picture's reply arrived (called from the callback, any thread).
pub fn reply_arrived() {
    let _ = PENDING_REPLY_MS.compare_exchange(0, now_ms() as u64, Ordering::Relaxed, Ordering::Relaxed);
}

#[derive(Default)]
pub struct Stats {
    onscreen: usize,
    drawing: usize,
    uploads: usize,
    upload_bytes: usize,
    pub max_uploads_frame: usize,
    pub frames_over_budget: usize,
    pub underfilled_frames: usize,
    /// A wanted picture had to wait because AT_ONCE were already in flight (this frame / last).
    blocked: bool,
    blocked_last: bool,
    /// When the reply that freed a slot arrived, while wanted pictures waited.
    reply_ms: Option<f64>,
    gaps: Vec<f64>,
}

impl Stats {
    /// Start of a frame, before the inbox is read. `in_flight`: asked and not yet answered
    /// (replies waiting in the inbox do not count).
    pub fn begin(&mut self, in_flight: usize, at_once: usize, took_reply: bool) {
        if self.uploads > UPLOADS_PER_FRAME || self.upload_bytes > BYTES_PER_FRAME {
            self.frames_over_budget += 1;
        }
        self.max_uploads_frame = self.max_uploads_frame.max(self.uploads);
        self.uploads = 0;
        self.upload_bytes = 0;
        self.onscreen = self.drawing;
        self.drawing = 0;
        if self.blocked && in_flight < at_once {
            self.underfilled_frames += 1;
        }
        self.blocked_last = self.blocked;
        self.blocked = false;
        let pending = PENDING_REPLY_MS.swap(0, Ordering::Relaxed);
        if took_reply && pending > 0 && self.blocked_last {
            self.reply_ms = Some(pending as f64);
        }
    }
    pub fn uploaded(&mut self, bytes: usize) {
        self.uploads += 1;
        self.upload_bytes += bytes;
    }
    pub fn blocked(&mut self) {
        self.blocked = true;
    }
    /// A request went out: the gap since the reply that freed its slot.
    pub fn sent(&mut self, now: f64) {
        let t = self.reply_ms.take();
        if let (Some(t), true) = (t, self.gaps.len() < GAPS_KEPT) {
            self.gaps.push((now - t).max(0.0));
        }
    }
    pub fn drew_small(&mut self) {
        self.drawing += 1;
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn onscreen(&self) -> usize {
        self.onscreen
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn gap_max(&self) -> f64 {
        self.gaps.iter().copied().fold(0.0, f64::max)
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn gap_p95(&self) -> f64 {
        if self.gaps.is_empty() {
            return 0.0;
        }
        let mut g = self.gaps.clone();
        g.sort_by(|a, b| a.total_cmp(b));
        g[((g.len() as f64 * 0.95).ceil() as usize).clamp(1, g.len()) - 1]
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    /// The test call `home:photos:reset_stats`.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_textures_in_one_frame_is_one_frame_over_budget() {
        let mut s = Stats::default();
        s.begin(0, 6, false);
        for _ in 0..30 {
            s.uploaded(14_000);
        }
        s.begin(0, 6, false); // the next frame closes the one that uploaded
        assert_eq!(s.max_uploads_frame, 30);
        assert_eq!(s.frames_over_budget, 1);
        s.uploaded(14_000);
        s.begin(0, 6, false);
        assert_eq!((s.max_uploads_frame, s.frames_over_budget), (30, 1), "a one-texture frame is within budget");
    }

    #[test]
    fn on_screen_counts_what_the_last_frame_drew() {
        let mut s = Stats::default();
        s.begin(0, 6, false);
        for _ in 0..7 {
            s.drew_small();
        }
        assert_eq!(s.onscreen(), 0, "this frame is not finished");
        s.begin(0, 6, false);
        assert_eq!(s.onscreen(), 7);
    }

    #[test]
    fn a_frame_that_found_a_free_slot_while_pictures_waited_is_underfilled() {
        let mut s = Stats::default();
        s.begin(6, 6, false);
        s.blocked();
        s.begin(6, 6, false);
        assert_eq!(s.underfilled_frames, 0, "full pipe");
        s.blocked();
        s.begin(3, 6, false);
        assert_eq!(s.underfilled_frames, 1);
        s.begin(3, 6, false); // nothing waited this time
        assert_eq!(s.underfilled_frames, 1);
    }

    #[test]
    fn gap_p95_and_max_are_read_from_the_recorded_gaps() {
        let mut s = Stats::default();
        for i in 1..=100 {
            s.reply_ms = Some(1000.0);
            s.sent(1000.0 + i as f64);
        }
        assert_eq!(s.gap_max(), 100.0);
        assert_eq!(s.gap_p95(), 95.0);
        s.sent(5000.0); // no reply waiting: not a gap
        assert_eq!(s.gap_max(), 100.0);
        s.reset();
        assert_eq!(s.gap_p95(), 0.0);
    }
}
