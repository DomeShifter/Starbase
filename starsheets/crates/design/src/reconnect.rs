//! Loads that recover by themselves after a short outage (card 289): an open page whose server
//! restarted (an update) or briefly couldn't be reached asks again with a short back-off, shows one
//! quiet "Reconnecting…" bar while it waits, and gets what failed once the server answers. Plus
//! [`VersionWatch`]: the page notices the server now runs a newer build and offers a reload.
//!
//! Only loads (reads) go through this. Saves keep their own loop ([`crate::save::SaveLoop`]).

use std::collections::VecDeque;

/// The bar while loads wait for the server.
pub const RECONNECTING: &str = "Reconnecting…";
/// The bar once the server runs a newer Starbase than the page.
pub const UPDATED: &str = "Starbase was updated";
/// Its button.
pub const RELOAD: &str = "Reload";
/// The longest wait between two tries, in seconds.
pub const LOAD_RETRY_MAX: f64 = 15.0;
/// How often an open page asks the server which build it runs, in seconds.
pub const VERSION_EVERY: f64 = 300.0;

/// How long to wait after `failures` failed tries in a row: 1, 2, 4, 8 s, then 15 s each time.
pub fn load_retry_secs(failures: u32) -> f64 {
    if failures == 0 {
        return 0.0;
    }
    2f64.powi(failures.saturating_sub(1).min(10) as i32).min(LOAD_RETRY_MAX)
}

/// A wait of `secs`, made up to half shorter by `r` (0 to 1).
pub fn spread_by(secs: f64, r: f64) -> f64 {
    secs * (1.0 - r.clamp(0.0, 1.0) / 2.0)
}

/// [`spread_by`] with the browser's own random number: a hundred pages that lost the same server don't all ask at the
/// same moment. Outside a browser the whole wait, so tests can count on it.
pub fn spread(secs: f64) -> f64 {
    #[cfg(target_arch = "wasm32")]
    let secs = spread_by(secs, js_sys::Math::random());
    secs
}

/// What `ask` gets, asked again with [`load_retry_secs`] in between until there is an answer: for what a page asks
/// once, when it opens.
#[cfg(target_arch = "wasm32")]
pub async fn until_answered<T, F: Future<Output = Option<T>>>(ask: impl Fn() -> F) -> T {
    until_answered_with(ask, pause).await
}

/// Waits `secs` seconds, also in a tab that is not on screen.
#[cfg(target_arch = "wasm32")]
pub async fn pause(secs: f64) {
    let pause = js_sys::Promise::new(&mut |done, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&done, (secs * 1000.0) as i32);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(pause).await;
}

/// [`until_answered`] with the waiting given, so that tests can run it.
pub async fn until_answered_with<T, F, P>(ask: impl Fn() -> F, pause: impl Fn(f64) -> P) -> T
where
    F: Future<Output = Option<T>>,
    P: Future<Output = ()>,
{
    let mut failures = 0;
    loop {
        if let Some(answer) = ask().await {
            return answer;
        }
        failures += 1;
        pause(spread(load_retry_secs(failures))).await;
    }
}

/// Whether an answer means "the server can't be reached right now" (worth asking again): no
/// answer at all, or the proxy's "the server behind me is down" (502, 503, 504).
pub fn retryable(answer: &Result<u16, String>) -> bool {
    matches!(answer, Err(_) | Ok(502..=504))
}

/// The loads waiting for the server. One of them (the probe) is tried after each back-off; the
/// first load that gets an answer brings all the others back ([`Reconnect::answered`]), so a page
/// with a hundred thumbnails asks once per wait, not a hundred times.
#[derive(Debug)]
pub struct Reconnect<T> {
    waiting: VecDeque<T>,
    failures: u32,
    next_at: f64,
    probing: bool,
}

impl<T> Default for Reconnect<T> {
    fn default() -> Self {
        Reconnect { waiting: VecDeque::new(), failures: 0, next_at: 0.0, probing: false }
    }
}

impl<T> Reconnect<T> {
    /// A load failed at `now` (seconds); `probe` = it was the one [`Reconnect::due`] handed out.
    /// Returns how long until the next try.
    pub fn failed(&mut self, item: T, now: f64, probe: bool) -> f64 {
        if probe {
            self.probing = false;
            self.waiting.push_front(item);
        } else {
            self.waiting.push_back(item);
        }
        if probe || self.failures == 0 {
            self.failures += 1;
            self.next_at = now + spread(load_retry_secs(self.failures));
        }
        (self.next_at - now).max(0.0)
    }

    /// The load to try again now, if its wait is over (one at a time).
    pub fn due(&mut self, now: f64) -> Option<T> {
        if self.probing || now < self.next_at {
            return None;
        }
        let item = self.waiting.pop_front()?;
        self.probing = true;
        Some(item)
    }

    /// A load got an answer: the server is back. Returns the loads to send again and whether the
    /// page was reconnecting (then the caller also checks the server's version).
    pub fn answered(&mut self) -> (Vec<T>, bool) {
        let was = self.failures > 0 || !self.waiting.is_empty();
        self.failures = 0;
        self.probing = false;
        (self.waiting.drain(..).collect(), was)
    }

    /// Whether loads are waiting for the server (the "Reconnecting…" bar shows).
    pub fn reconnecting(&self) -> bool {
        self.probing || !self.waiting.is_empty()
    }

    /// Seconds until the next try, while waiting.
    pub fn wait_left(&self, now: f64) -> Option<f64> {
        (!self.waiting.is_empty() && !self.probing).then(|| (self.next_at - now).max(0.0))
    }
}

/// Which build the page came with (the first `build.json` it read) and whether the server has
/// since moved on to another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionWatch {
    first: Option<String>,
    newer: bool,
    dismissed: bool,
}

impl VersionWatch {
    /// The server's `build.json` was read: its `commit` (empty when it had none).
    pub fn seen(&mut self, commit: &str) {
        if commit.is_empty() {
            return;
        }
        match &self.first {
            None => self.first = Some(commit.to_string()),
            Some(f) if f != commit => self.newer = true,
            Some(_) => {}
        }
    }

    /// Whether to offer "Starbase was updated: Reload".
    pub fn offer(&self) -> bool {
        self.newer && !self.dismissed
    }

    /// The × on the bar: not offered again on this page.
    pub fn dismiss(&mut self) {
        self.dismissed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_off_is_1_2_4_8_then_15_seconds() {
        let waits: Vec<f64> = (1..=7).map(load_retry_secs).collect();
        assert_eq!(waits, [1.0, 2.0, 4.0, 8.0, 15.0, 15.0, 15.0]);
        assert_eq!(load_retry_secs(u32::MAX), LOAD_RETRY_MAX, "no overflow");
        assert_eq!(load_retry_secs(0), 0.0);
    }

    #[test]
    fn the_random_part_makes_a_wait_at_most_half_shorter() {
        assert_eq!([0.0, 0.5, 1.0].map(|r| spread_by(8.0, r)), [8.0, 6.0, 4.0]);
        assert_eq!(spread_by(8.0, 7.0), 4.0, "never less than half");
    }

    #[test]
    fn only_unreachable_answers_are_retried() {
        assert!(retryable(&Err("the file server can't be reached".into())));
        for s in [502, 503, 504] {
            assert!(retryable(&Ok(s)), "{s}");
        }
        for s in [200, 401, 403, 404, 500] {
            assert!(!retryable(&Ok(s)), "{s}");
        }
    }

    #[test]
    fn many_failed_loads_wait_together_and_one_probe_goes_at_a_time() {
        let mut r = Reconnect::default();
        assert_eq!(r.failed("list", 0.0, false), 1.0);
        assert_eq!(r.failed("thumb", 0.1, false), 0.9, "a second failure doesn't restart the wait");
        assert!(r.reconnecting());
        assert_eq!(r.due(0.5), None, "not before the wait is over");
        assert_eq!(r.due(1.0), Some("list"));
        assert_eq!(r.due(1.0), None, "one probe at a time");
        assert_eq!(r.failed("list", 1.2, true), 2.0, "the probe failed: wait twice as long");
        assert_eq!(r.wait_left(2.2), Some(1.0));
        assert_eq!(r.due(3.2), Some("list"), "the probe goes first again");
        let (back, was) = r.answered();
        assert_eq!(back, ["thumb"]);
        assert!(was);
        assert!(!r.reconnecting());
        assert_eq!(r.failed("x", 10.0, false), 1.0, "after a success the wait starts again from 1 s");
    }

    #[test]
    fn a_new_build_on_the_server_is_offered_once_until_dismissed() {
        let mut v = VersionWatch::default();
        v.seen("aaa");
        v.seen("");
        v.seen("aaa");
        assert!(!v.offer());
        v.seen("bbb");
        assert!(v.offer());
        v.dismiss();
        assert!(!v.offer());
    }
}
