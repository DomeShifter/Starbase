//! Card 303: an open Docs or Slides file follows a change of the signed-in person's role. Both
//! ask `GET api/files/<id>/sharing` again every 10 s while the tab is shown (backing off after
//! failed asks), and at once when a save is refused (403). The timing is here once; no egui.

/// How often an open file asks for its role (ms).
pub const EVERY_MS: f64 = 10_000.0;
/// Failed asks wait 20, 40, 80, then 160 s (no burst of asks while the server is away).
const MAX_DOUBLINGS: u32 = 4;

/// The first wait until the server told a role for the first time (ms): so long the page takes a viewer for an
/// editor. Then 8, 16 and 32 s: a network's sign-in page can stand before the server for hours.
const SOON_MS: f64 = 4_000.0;

/// The line shown once a file went read-only with typing on screen that the server never kept.
pub const NOT_SAVED: &str = "Your latest changes were not saved: you can no longer edit this file. They stay on screen until you leave.";

/// When to ask the server for the role next.
#[derive(Debug, Clone)]
pub struct RoleWatch {
    /// When the next ask is due (ms); none until the first answer (the file's open asks itself).
    next: f64,
    fails: u32,
    asking: bool,
    /// A save was refused while an ask was on its way: ask again as soon as it is back.
    again: bool,
    answers: u32,
    /// The server has told a role.
    told: bool,
}

impl Default for RoleWatch {
    fn default() -> Self {
        Self { next: f64::INFINITY, fails: 0, asking: false, again: false, answers: 0, told: false }
    }
}

impl RoleWatch {
    /// An ask starts now (the file's open, or [`Self::due`]).
    pub fn begin(&mut self) {
        self.asking = true;
    }

    /// Whether to ask now: due, none on its way, and the tab is shown. Starts the ask.
    pub fn due(&mut self, now: f64, hidden: bool) -> bool {
        let go = !hidden && !self.asking && now >= self.next;
        if go {
            self.begin();
        }
        go
    }

    /// A save was refused (403): the role may have changed, so ask at once.
    pub fn now(&mut self) {
        if self.asking {
            self.again = true;
        }
        self.next = 0.0;
    }

    /// The answer came (`ok`: the server answered, even with "no access"). Returns whether this
    /// was the first answer (the one at open, which may do more than a repeat ask).
    pub fn answered(&mut self, now: f64, ok: bool) -> bool {
        self.asking = false;
        self.fails = if ok { 0 } else { (self.fails + 1).min(MAX_DOUBLINGS) };
        self.told |= ok;
        let wait = if self.told { EVERY_MS * f64::from(1u32 << self.fails) } else { SOON_MS * f64::from(1u32 << (self.fails.max(1) - 1)) };
        self.next = if std::mem::take(&mut self.again) { now } else { now + wait };
        self.answers += 1;
        self.answers == 1
    }

    /// How long until the next ask (ms), so the page wakes for it.
    pub fn wait(&self, now: f64) -> Option<f64> {
        self.next.is_finite().then(|| (self.next - now).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_every_ten_seconds_after_the_open_and_not_while_hidden() {
        let mut w = RoleWatch::default();
        assert!(!w.due(0.0, false), "nothing before the open's own ask is answered");
        w.begin();
        assert!(w.answered(1_000.0, true), "the open's answer is the first");
        assert!(!w.due(10_999.0, false));
        assert!(!w.due(11_000.0, true), "a hidden tab doesn't ask");
        assert!(w.due(11_000.0, false));
        assert!(!w.due(30_000.0, false), "one ask at a time");
        assert!(!w.answered(31_000.0, true));
        assert_eq!(w.wait(31_000.0), Some(EVERY_MS));
    }

    #[test]
    fn a_refused_save_asks_at_once_even_while_an_ask_is_on_its_way() {
        let mut w = RoleWatch::default();
        w.begin();
        w.answered(0.0, true);
        w.now();
        assert!(w.due(1.0, false), "a 403 doesn't wait the 10 s");
        w.now();
        w.answered(2.0, true);
        assert!(w.due(2.0, false), "the answer on its way may predate the change: ask again");
    }

    #[test]
    fn failed_asks_back_off_and_a_good_answer_resets() {
        let mut w = RoleWatch::default();
        w.begin();
        w.answered(0.0, true);
        let mut t = 0.0;
        let mut waits = vec![];
        for _ in 0..6 {
            t += 1_000_000.0;
            assert!(w.due(t, false));
            w.answered(t, false);
            waits.push(w.wait(t).unwrap());
        }
        assert_eq!(waits, [20_000.0, 40_000.0, 80_000.0, 160_000.0, 160_000.0, 160_000.0]);
        t += 1_000_000.0;
        assert!(w.due(t, false));
        w.answered(t, true);
        assert_eq!(w.wait(t), Some(EVERY_MS));
    }

    /// Card 349: until the server told a role, a viewer's page takes typing. A sign-in page answered first:
    /// asked again after 4, 8, 16, then every 32 seconds. Once told, failed asks wait longer and longer again.
    #[test]
    fn s349h_asks_soon_until_a_role_was_told() {
        let mut w = RoleWatch::default();
        w.begin();
        w.answered(0.0, false);
        let mut now = 0.0;
        for (n, wait) in (1..).zip([4_000.0, 8_000.0, 16_000.0, 32_000.0, 32_000.0, 32_000.0]) {
            now += wait;
            assert!(!w.due(now - 1.0, false), "ask {n}: not all the time");
            assert!(w.due(now, false), "ask {n}");
            w.answered(now, n == 6);
        }
        let told = now;
        assert_eq!(w.wait(told), Some(EVERY_MS));
        assert!(w.due(told + EVERY_MS, false));
        w.answered(told + EVERY_MS, false);
        assert_eq!(w.wait(told + EVERY_MS), Some(2.0 * EVERY_MS), "a failed ask later on");
    }
}
