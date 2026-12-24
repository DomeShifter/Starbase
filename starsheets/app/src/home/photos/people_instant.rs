//! Card 257: People changes show at once (names, merges, removed faces); the server's answer
//! reconciles, and a refused change is undone with a message.

use serde_json::{Value as Json, json};

use super::super::albums::Card;

/// The People cards as they were before the first change still waiting for its answer.
#[derive(Clone, Debug, Default)]
pub struct Snap {
    pub named: Vec<Card>,
    pub groups: Vec<Card>,
    pub open: Option<Card>,
}

/// What a finished call means for the screen.
#[derive(Debug, PartialEq)]
pub enum Settled {
    /// Other calls are still out: leave the screen alone until the last one answers.
    Wait,
    /// The last call answered: read the server's state; `Some(message)` if any was refused
    /// (the screen first goes back to `Snap`).
    Done(Option<String>),
}

#[derive(Default)]
pub struct Instant {
    pending: u32,
    /// Bumped by every change: a People read started before the latest change is stale.
    era: u32,
    snap: Option<Snap>,
    failed: Option<String>,
    /// Test hook: how many changes were shown before their answer, and refused ones.
    pub shown: u32,
    pub undone: u32,
    pub last_failed: String,
    /// Test hook: People reads dropped because a change came after they were sent.
    pub stale: u32,
}

impl Instant {
    pub fn busy(&self) -> bool {
        self.pending > 0
    }

    /// A change goes out (its optimistic result is applied right after). The first one in a run
    /// keeps the screen as it was.
    pub fn begin(&mut self, snap: impl FnOnce() -> Snap) {
        if self.pending == 0 {
            self.snap = Some(snap());
            self.failed = None;
        }
        self.pending += 1;
        self.era += 1;
        self.shown += 1;
    }

    /// Tag for a People read going out now.
    pub fn era(&self) -> u32 {
        self.era
    }

    /// Pictures were binned or put back (card 607): a People read still out is from before that.
    pub fn outdate(&mut self) {
        self.era += 1;
    }

    /// Whether a People read sent at `sent` must be dropped: a change is still out, or one came
    /// after it was sent (its answer would put back the screen from before that change).
    pub fn is_stale(&mut self, sent: u32) -> bool {
        let stale = self.pending > 0 || sent < self.era;
        if stale {
            self.stale += 1;
        }
        stale
    }

    /// A call answered (`err`: why it was refused). Replies may come in any order.
    pub fn settle(&mut self, err: Option<String>) -> Settled {
        self.pending = self.pending.saturating_sub(1);
        if self.failed.is_none() {
            self.failed = err;
        }
        if self.pending > 0 {
            return Settled::Wait;
        }
        self.snap = None;
        Settled::Done(self.failed.take())
    }

    /// Settle and hand back the snapshot to restore (if refused) together with the message.
    pub fn answer(&mut self, err: Option<String>) -> Option<(Settled, Option<Snap>)> {
        let snap = self.snap.clone();
        let s = self.settle(err);
        match s {
            Settled::Wait => None,
            Settled::Done(Some(m)) => {
                self.undone += 1;
                self.last_failed = m.clone();
                Some((Settled::Done(Some(m)), snap))
            }
            d @ Settled::Done(None) => Some((d, None)),
        }
    }

    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
    pub fn test_state(&self) -> Json {
        json!({"pending": self.pending, "shown": self.shown, "undone": self.undone, "last_failed": self.last_failed, "stale": self.stale})
    }
}

/// `ids` joined into `into` on the lists: they leave, `into` takes their pictures.
pub fn merge_cards(named: &mut Vec<Card>, groups: &mut Vec<Card>, ids: &[String], into: &str) {
    let moved: u64 = named.iter().chain(groups.iter()).filter(|c| ids.contains(&c.id) && c.id != into).map(|c| c.count).sum();
    named.retain(|c| c.id == into || !ids.contains(&c.id));
    groups.retain(|c| c.id == into || !ids.contains(&c.id));
    for c in named.iter_mut().chain(groups.iter_mut()).filter(|c| c.id == into) {
        c.count += moved;
    }
}

/// "Couldn't merge: <reason>. Nothing changed."
pub fn failed_words(what: &str, reason: &str) -> String {
    format!("Couldn't {what}: {}. Nothing changed.", reason.trim().trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, name: &str, count: u64) -> Card {
        Card { id: id.into(), name: name.into(), count, ..Default::default() }
    }

    #[test]
    fn merge_sums_counts_and_drops_the_moved() {
        let (mut n, mut g) = (vec![card("p1", "Sam", 10)], vec![card("g1", "", 4), card("g2", "", 3)]);
        merge_cards(&mut n, &mut g, &["g1".into(), "g2".into()], "p1");
        assert_eq!((n.len(), n[0].count, g.len()), (1, 17, 0));
    }

    #[test]
    fn merging_into_itself_changes_nothing() {
        let (mut n, mut g) = (vec![card("p1", "Sam", 10)], vec![]);
        merge_cards(&mut n, &mut g, &["p1".into()], "p1");
        assert_eq!(n[0].count, 10);
    }

    #[test]
    fn failure_undoes_with_the_screen_from_before() {
        let mut i = Instant::default();
        i.begin(|| Snap { named: vec![card("p1", "Sam", 10)], ..Default::default() });
        let (s, snap) = i.answer(Some("Face recognition is busy".into())).unwrap();
        assert_eq!(s, Settled::Done(Some("Face recognition is busy".into())));
        assert_eq!(snap.unwrap().named[0].count, 10);
        assert!(!i.busy());
    }

    #[test]
    fn two_quick_changes_wait_for_the_last_answer_in_any_order() {
        let mut i = Instant::default();
        i.begin(Snap::default);
        i.begin(|| panic!("the first snapshot is kept"));
        assert!(i.answer(None).is_none());
        assert!(i.busy());
        let (s, snap) = i.answer(None).unwrap();
        assert_eq!((s, snap.is_none()), (Settled::Done(None), true));
    }

    #[test]
    fn the_first_refusal_wins_even_if_it_answers_first() {
        let mut i = Instant::default();
        i.begin(Snap::default);
        i.begin(Snap::default);
        assert!(i.answer(Some("no".into())).is_none());
        let (s, snap) = i.answer(None).unwrap();
        assert_eq!(s, Settled::Done(Some("no".into())));
        assert!(snap.is_some());
    }

    #[test]
    fn an_answer_with_nothing_out_just_reads_the_server() {
        let mut i = Instant::default();
        assert_eq!(i.answer(None).unwrap().0, Settled::Done(None));
    }

    #[test]
    fn a_read_sent_before_a_change_is_dropped_even_after_it_settles() {
        let mut i = Instant::default();
        let old = i.era();
        i.begin(Snap::default);
        assert!(i.is_stale(old), "busy");
        i.answer(None).unwrap();
        assert!(i.is_stale(old), "answered after the change settled: still the old list");
        assert!(!i.is_stale(i.era()), "the read sent after the answer counts");
        assert_eq!(i.stale, 2);
    }

    #[test]
    fn words_say_what_failed_and_that_nothing_changed() {
        assert_eq!(failed_words("merge", "That person is gone."), "Couldn't merge: That person is gone. Nothing changed.");
    }
}
