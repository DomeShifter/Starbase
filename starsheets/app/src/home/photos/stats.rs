//! Test-only measuring counters for the Photos grid (card 312, slice S0). GPU-independent: they
//! count what the client does (uploads per frame, request gaps), never how long drawing takes.
//! The product behaves exactly the same with or without them; only `home:photos` in the test
//! hook (`textures.*`, `requests.*`) reads them.
/// Most grid textures one frame may upload before it counts as "over budget".
pub const UPLOADS_PER_FRAME: usize = 4;
/// Most texture bytes one frame may upload before it counts as "over budget".
pub const BYTES_PER_FRAME: usize = 1 << 20;
const GAPS_KEPT: usize = 20_000;
/// How many "k previews drawn" moments are kept.
const DRAWN_KEPT: usize = 16;

#[cfg(target_arch = "wasm32")]
pub fn now_ms() -> f64 {
    js_sys::Date::now()
}
#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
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
    gaps: Vec<f64>,
    /// `drawn_at[k-1]`: the clock (ms) at which a frame first drew `k` previews at once. Read once
    /// at the end by the speed script, so the measuring adds no work to the first screen.
    drawn_at: Vec<f64>,
}

impl Stats {
    /// Start of a frame, before the inbox is read. `in_flight`: requests sent and not yet
    /// answered; `queued`: requests wanted but not sent (card 312 S2: a finished reply starts the
    /// next one itself, so a frame that finds a free slot AND a waiting request is a stall).
    pub fn begin(&mut self, in_flight: usize, at_once: usize, queued: usize) {
        if self.uploads > UPLOADS_PER_FRAME || self.upload_bytes > BYTES_PER_FRAME {
            self.frames_over_budget += 1;
        }
        self.max_uploads_frame = self.max_uploads_frame.max(self.uploads);
        self.uploads = 0;
        self.upload_bytes = 0;
        self.onscreen = self.drawing;
        self.drawing = 0;
        if queued > 0 && in_flight < at_once {
            self.underfilled_frames += 1;
        }
    }
    pub fn uploaded(&mut self, bytes: usize) {
        self.uploads += 1;
        self.upload_bytes += bytes;
    }
    /// Gaps (ms) between a reply freeing a slot and the next waiting request going out.
    pub fn add_gaps(&mut self, gaps: Vec<f64>) {
        let room = GAPS_KEPT.saturating_sub(self.gaps.len());
        self.gaps.extend(gaps.into_iter().take(room));
    }
    pub fn drew_small(&mut self) {
        self.drawing += 1;
        if self.drawn_at.len() < self.drawing && self.drawing <= DRAWN_KEPT {
            self.drawn_at.push(now_ms());
        }
    }
    /// The clock (ms) of the moment each of the first previews was drawn (see `drawn_at`).
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn drawn_at(&self) -> &[f64] {
        &self.drawn_at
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
        s.begin(0, 6, 0);
        for _ in 0..30 {
            s.uploaded(14_000);
        }
        s.begin(0, 6, 0); // the next frame closes the one that uploaded
        assert_eq!(s.max_uploads_frame, 30);
        assert_eq!(s.frames_over_budget, 1);
        s.uploaded(14_000);
        s.begin(0, 6, 0);
        assert_eq!((s.max_uploads_frame, s.frames_over_budget), (30, 1), "a one-texture frame is within budget");
    }

    #[test]
    fn on_screen_counts_what_the_last_frame_drew() {
        let mut s = Stats::default();
        s.begin(0, 6, 0);
        for _ in 0..7 {
            s.drew_small();
        }
        assert_eq!(s.onscreen(), 0, "this frame is not finished");
        s.begin(0, 6, 0);
        assert_eq!(s.onscreen(), 7);
    }

    #[test]
    fn a_frame_that_found_a_free_slot_while_requests_waited_is_underfilled() {
        let mut s = Stats::default();
        s.begin(12, 12, 5);
        assert_eq!(s.underfilled_frames, 0, "full pipe");
        s.begin(7, 12, 5);
        assert_eq!(s.underfilled_frames, 1, "free slots and waiting requests: a stall");
        s.begin(7, 12, 0); // nothing waited this time
        assert_eq!(s.underfilled_frames, 1);
    }

    #[test]
    fn the_moment_each_preview_is_drawn_is_kept_once_and_reset_clears_it() {
        let mut s = Stats::default();
        s.begin(0, 6, 0);
        for _ in 0..3 {
            s.drew_small();
        }
        assert_eq!(s.drawn_at().len(), 3);
        assert!(s.drawn_at().windows(2).all(|w| w[0] <= w[1]));
        s.begin(0, 6, 0);
        for _ in 0..2 {
            s.drew_small();
        }
        assert_eq!(s.drawn_at().len(), 3, "a frame that draws fewer than before adds nothing");
        s.begin(0, 6, 0);
        for _ in 0..40 {
            s.drew_small();
        }
        assert_eq!(s.drawn_at().len(), DRAWN_KEPT);
        s.reset();
        assert!(s.drawn_at().is_empty());
    }

    #[test]
    fn gap_p95_and_max_are_read_from_the_recorded_gaps() {
        let mut s = Stats::default();
        s.add_gaps((1..=100).map(|i| i as f64).collect());
        assert_eq!(s.gap_max(), 100.0);
        assert_eq!(s.gap_p95(), 95.0);
        s.reset();
        assert_eq!(s.gap_p95(), 0.0);
    }
}
