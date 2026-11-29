//! The account's own spelling words in Docs. WordCraft keeps them in craft-proof's process-wide
//! list (`wordcraft_engine::proof`); on the web nothing saves that list, so here it is loaded from
//! the server's words API at start-up (`GET /api/words`) and every later change, from "Add to
//! Dictionary" in the right-click menu or the Proofing tab, is sent back (`POST`/`DELETE`). The
//! same list is what Sheets uses, so a word added in one app is known in the other.
//!
//! Not signed in (401) or no server: the words stay in memory for this visit only.
//! [`Sync`] is the plain bookkeeping (what the server has, what to send), tested natively; the
//! network side is in `web.rs`.

use std::cell::RefCell;
use std::collections::BTreeSet;

thread_local! {
    /// For the test hook's snapshot (`words`): what the load and the sends have done so far.
    static INFO: RefCell<Info> = RefCell::new(Info::default());
}

/// Shown in the test hook's snapshot.
#[derive(Clone, Debug, Default)]
pub struct Info {
    /// "pending" until the load answered, then "ok", "signed-out" (401) or "offline".
    pub load: String,
    pub sent_add: u32,
    pub sent_remove: u32,
    pub failed: u32,
}

pub fn info() -> Info {
    INFO.with(|i| i.borrow().clone())
}

pub fn update_info(f: impl FnOnce(&mut Info)) {
    INFO.with(|i| f(&mut i.borrow_mut()));
}

/// What the server is known to hold, and the craft-proof list generation last looked at.
#[derive(Debug, Default)]
pub struct Sync {
    server: BTreeSet<String>,
    generation: u64,
    loaded: bool,
}

/// Words to send: add these, remove those.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

impl Sync {
    /// The server's list arrived: remember it as the baseline. The caller adds the words to the
    /// engine first; `generation` is read after that, so the load itself is never sent back.
    pub fn loaded(&mut self, words: impl IntoIterator<Item = String>, generation: u64) {
        self.server = words.into_iter().map(|w| w.to_lowercase()).collect();
        self.generation = generation;
        self.loaded = true;
    }

    /// Looks at the engine's list when its generation moved. Nothing before the load finished.
    pub fn plan(&mut self, generation: u64, current: impl FnOnce() -> Vec<String>) -> Plan {
        if !self.loaded || generation == self.generation {
            return Plan::default();
        }
        self.generation = generation;
        let now: BTreeSet<String> = current().into_iter().map(|w| w.to_lowercase()).collect();
        let plan = Plan { add: now.difference(&self.server).cloned().collect(), remove: self.server.difference(&now).cloned().collect() };
        self.server = now;
        plan
    }

    /// A send failed (offline, 5xx): forget that the server has/lacks the word, so the next change
    /// of the list tries it again (not every frame: that would hammer a server that is down).
    pub fn failed(&mut self, word: &str) {
        if !self.server.remove(word) {
            self.server.insert(word.to_string());
        }
    }

    /// Words the server holds as far as known (test hook).
    pub fn server_words(&self) -> usize {
        self.server.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_first_load_is_not_sent_back() {
        let mut s = Sync::default();
        assert_eq!(s.plan(1, || w(&["kanban"])), Plan::default(), "nothing before the load");
        s.loaded(w(&["Kanban", "zed"]), 5);
        assert_eq!(s.plan(5, || w(&["kanban", "zed"])), Plan::default());
    }

    #[test]
    fn added_and_removed_words_are_sent_once() {
        let mut s = Sync::default();
        s.loaded(w(&["kanban", "zed"]), 5);
        let p = s.plan(6, || w(&["kanban", "wrld"]));
        assert_eq!(p, Plan { add: w(&["wrld"]), remove: w(&["zed"]) });
        assert_eq!(s.plan(6, || w(&["kanban", "wrld"])), Plan::default(), "same generation: nothing");
        assert_eq!(s.plan(7, || w(&["kanban", "wrld"])), Plan::default(), "moved but no change");
    }

    #[test]
    fn a_failed_send_is_tried_again_on_the_next_change() {
        let mut s = Sync::default();
        s.loaded(w(&[]), 1);
        assert_eq!(s.plan(2, || w(&["wrld"])).add, w(&["wrld"]));
        s.failed("wrld");
        assert_eq!(s.plan(2, || w(&["wrld"])), Plan::default(), "not again in the same generation");
        assert_eq!(s.plan(3, || w(&["wrld"])).add, w(&["wrld"]));
    }
}
