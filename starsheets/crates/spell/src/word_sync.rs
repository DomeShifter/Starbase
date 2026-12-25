//! The plain bookkeeping that keeps an app's copy of the person's own words and the account's list
//! (`/api/words`) the same: Docs (its words.rs) and Sheets with Kanban (its spelling.rs).
//!
//! One request is out at a time, so a word removed and put back can't arrive the wrong way round.
//! Every answer holds the whole list: what changed on the server since the last answer (another tab
//! or app) is taken over, what changed here since then is kept and sent. A read that failed is no
//! list at all: nothing is changed and nothing is sent before one has succeeded.
//!
//! When an answer is lost nobody knows whether the server did it: the person's last wish for those
//! words is sent again (adding and removing are safe to repeat). What failed is tried again by
//! itself, with a growing gap ([`Sync::due`]). A change refused for good ([`WordsError::refused`]) is
//! taken back here and said, so it never keeps the others waiting.
//!
//! Words belong to the account the page was loaded for. When it is signed out, or another one
//! answers, everything stays here and only a read is sent until that account answers again.

use std::collections::BTreeSet;

use crate::web::WordsError;

/// One request to the words API: a read, or one change. `E` is what the list holds: today the plain
/// word; an entry with more in it travels whole (and changing one becomes a change of its own here).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op<E = String> {
    Read,
    Add(E),
    Import(Vec<E>),
    Remove(E),
}

/// What an answer changes in the words in use here.
#[derive(Debug, PartialEq, Eq)]
pub struct Change<E = String> {
    pub add: Vec<E>,
    pub remove: Vec<E>,
}

impl<E> Default for Change<E> {
    fn default() -> Self {
        Self { add: Vec::new(), remove: Vec::new() }
    }
}

/// What the server is known to hold and which request is out.
#[derive(Debug)]
pub struct Sync<E = String> {
    server: BTreeSet<E>,
    /// A read has succeeded: `server` means something.
    loaded: bool,
    out: Option<Op<E>>,
    /// The list at this generation is the server's, or could not be sent: nothing to do until it changes.
    rest: Option<u64>,
    /// The generation the request that is out was made from.
    sent: u64,
    /// Words of requests whose answer was lost: the server may hold them or not.
    unsure: BTreeSet<E>,
    /// Words the server left out of a list: sent one by one, so it says why.
    alone: BTreeSet<E>,
    /// Words the server still had after it answered their removal: not asked for again until they
    /// are here again.
    stuck: BTreeSet<E>,
    /// How often in a row it failed, and when the last time was seen by [`due`](Self::due).
    fails: u32,
    failed_at: Option<f64>,
    /// A read that failed is wanted again.
    again: bool,
    /// The request that is (or was last) out is a new try by itself.
    auto: bool,
    /// The page's account is signed out, or another one answered: no change is sent before a read succeeds.
    stopped: bool,
    /// Words were made here while nobody was signed in ([`nobody`](Self::nobody)).
    ownerless: bool,
}

/// Longest wait between two tries, in seconds.
const LONGEST_GAP: f64 = 60.0;

impl<E> Default for Sync<E> {
    fn default() -> Self {
        Self {
            server: BTreeSet::new(),
            loaded: false,
            out: None,
            rest: None,
            sent: 0,
            unsure: BTreeSet::new(),
            alone: BTreeSet::new(),
            stuck: BTreeSet::new(),
            fails: 0,
            failed_at: None,
            again: false,
            auto: false,
            stopped: false,
            ownerless: false,
        }
    }
}

impl<E: Ord + Clone> Sync<E> {
    /// The request that is out.
    pub fn out(&self) -> Option<&Op<E>> {
        self.out.as_ref()
    }

    /// Whether the request that is out, or was answered last, was a new try by itself: the person
    /// was told the first time.
    pub fn auto(&self) -> bool {
        self.auto
    }

    /// A read that failed is wanted again.
    pub fn wants_read(&self) -> bool {
        self.again
    }

    /// Something here has not reached the account (closing the page would lose it).
    pub fn unsent(&self, mine: &BTreeSet<E>) -> bool {
        matches!(self.out, Some(Op::Add(_) | Op::Import(_) | Op::Remove(_)))
            || !self.unsure.is_empty()
            || ((self.loaded || self.fails > 0 || self.stopped) && *mine != self.server)
    }

    /// Nobody is signed in on this page: its words belong to no account, so nothing is sent until it is loaded again.
    pub fn nobody(&mut self) {
        self.ownerless = true;
    }

    pub fn has_nobody(&self) -> bool {
        self.ownerless
    }

    /// The account is known to have `w`.
    pub fn has(&self, w: &E) -> bool {
        self.server.contains(w) && !self.unsure.contains(w)
    }

    /// A word was taken away here that the account may still have.
    pub fn removal_waits(&self, mine: &BTreeSet<E>) -> bool {
        self.server.iter().chain(&self.unsure).any(|w| !mine.contains(w))
    }

    /// Call often: seconds until what failed is tried again; 0 = now, ask [`next`](Self::next).
    /// `None` = nothing failed. `now` in seconds; `back` = the connection has just come back.
    pub fn due(&mut self, now: f64, back: bool) -> Option<f64> {
        if self.fails == 0 || self.out.is_some() || self.again {
            return None;
        }
        let gap = 2f64.powi(self.fails.min(6) as i32).min(LONGEST_GAP);
        let left = *self.failed_at.get_or_insert(now) + gap - now;
        if left > 0.0 && !back {
            return Some(left);
        }
        (self.failed_at, self.rest, self.auto) = (None, None, true);
        self.again = !self.loaded;
        Some(0.0)
    }

    /// The next request to send, if any. `read` = a fresh read is wanted; `generation` and `mine`
    /// are the app's own list (looked at only when it changed). `None` with `read` = ask again later.
    pub fn next(&mut self, read: bool, generation: u64, mine: impl FnOnce() -> BTreeSet<E>) -> Option<Op<E>> {
        if self.out.is_some() || self.ownerless {
            return None;
        }
        // Tried again by itself only when nothing else asked for it.
        let auto = std::mem::take(&mut self.auto) && !read && (self.again || self.sent == generation);
        if read || self.again {
            (self.rest, self.again) = (None, false);
            self.out = Some(Op::Read);
        } else if self.stopped && self.loaded && self.rest != Some(generation) {
            // Something changed here: see whose sign-in it is now.
            self.out = Some(Op::Read);
        } else if self.loaded && self.rest != Some(generation) {
            let mine = mine();
            self.stuck.retain(|w| !mine.contains(w));
            let gone = self.server.iter().chain(&self.unsure).find(|w| !mine.contains(*w) && !self.stuck.contains(*w)).cloned();
            let mut add: Vec<E> = mine.iter().filter(|w| !self.server.contains(*w) || self.unsure.contains(*w)).cloned().collect();
            if let Some(w) = add.iter().find(|w| self.alone.contains(*w)).cloned() {
                add = vec![w];
            }
            self.out = match (gone, add.len()) {
                (Some(w), _) => Some(Op::Remove(w)),
                (None, 0) => None,
                (None, 1) => add.into_iter().next().map(Op::Add),
                (None, _) => Some(Op::Import(add)),
            };
            if self.out.is_none() {
                (self.rest, self.fails) = (Some(generation), 0);
            }
        }
        if self.out.is_some() {
            (self.sent, self.auto) = (generation, auto);
        }
        self.out.clone()
    }

    /// The request that was out is answered. Gives what changes here; `generation` = of `mine`.
    pub fn answered(&mut self, answer: &Result<Vec<E>, WordsError>, _generation: u64, mine: &BTreeSet<E>) -> Change<E> {
        let Some(op) = self.out.take() else { return Change::default() };
        self.failed_at = None;
        let asked: BTreeSet<E> = match &op {
            Op::Read => BTreeSet::new(),
            Op::Add(w) | Op::Remove(w) => BTreeSet::from([w.clone()]),
            Op::Import(l) => l.iter().cloned().collect(),
        };
        match answer {
            Ok(list) => {
                let theirs: BTreeSet<E> = list.iter().cloned().collect();
                // What was asked for is done; only what changed here after it still counts as ours.
                let (mut rest, mut back) = (None, None);
                match &op {
                    Op::Read => {}
                    Op::Add(w) => {
                        self.server.insert(w.clone());
                        self.alone.remove(w);
                        rest = (!theirs.contains(w)).then_some(self.sent);
                    }
                    Op::Import(l) => {
                        self.server.extend(l.iter().cloned());
                        self.alone.extend(l.iter().filter(|w| !theirs.contains(*w)).cloned());
                    }
                    Op::Remove(w) => {
                        self.server.remove(w);
                        // Still there: it shows here again, and the changes after it go on.
                        if theirs.contains(w) {
                            self.stuck.insert(w.clone());
                            back = (!mine.contains(w)).then(|| w.clone());
                        }
                    }
                }
                // A word just asked about, or one nobody is sure of, is as the person wants it here:
                // the next request makes the server agree.
                let ours = |w: &E| asked.contains(w) || self.unsure.contains(w);
                let add = theirs.iter().filter(|w| !mine.contains(*w) && !self.server.contains(*w) && !ours(w)).cloned().chain(back).collect();
                let remove = mine.iter().filter(|w| !theirs.contains(*w) && self.server.contains(*w) && !ours(w)).cloned().collect();
                (self.server, self.loaded, self.rest, self.fails) = (theirs, true, rest, 0);
                self.unsure.clear();
                self.stopped = false;
                Change { add, remove }
            }
            // The server says no for good (too long, the dictionary is full): taken back here too.
            Err(e) if e.refused() && op != Op::Read => {
                self.fails = 0;
                self.unsure.retain(|w| !asked.contains(w));
                self.alone.retain(|w| !asked.contains(w));
                match op {
                    Op::Read => Change::default(),
                    Op::Add(w) => Change { add: vec![], remove: vec![w] },
                    // Which of them it was is found by asking about each alone.
                    Op::Import(l) => {
                        self.alone.extend(l);
                        Change::default()
                    }
                    Op::Remove(w) => Change { add: vec![w], remove: vec![] },
                }
            }
            // Unknown: keep everything; a change made meanwhile goes now, the rest when it is due.
            Err(e) => {
                self.rest = Some(self.sent);
                if e.signed_out() || e.other_person() {
                    (self.fails, self.stopped) = (0, true);
                } else {
                    self.fails += 1;
                    self.unsure.extend(asked);
                }
                Change::default()
            }
        }
    }
}

/// What the person is told when `op` failed, if anything: which word, and why. `auto` = it was a new
/// try by itself, so they were told before (not that somebody else is signed in now). Being signed out is no fault.
pub fn said(op: &Op, e: &WordsError, auto: bool) -> Option<String> {
    let no = |w: &str, what: &str| Some(format!("\u{201c}{w}\u{201d} was not {what} your dictionary. {}", e.message));
    match op {
        Op::Read => None,
        Op::Add(w) if e.refused() => no(w, "added to"),
        Op::Remove(w) if e.refused() => no(w, "removed from"),
        // Asked about one by one next.
        Op::Import(_) if e.refused() => None,
        _ => ((!auto || e.other_person()) && !e.signed_out()).then(|| e.said()),
    }
}

/// What the person is told when `op` was answered but the word it removes is still in `list`.
pub fn still_there(op: &Op, list: &[String]) -> Option<String> {
    let Op::Remove(w) = op else { return None };
    list.contains(w).then(|| format!("\u{201c}{w}\u{201d} was not removed from your dictionary: it is still in the list on the server."))
}

/// Where a browser keeps the words of the account with the id `account` that are not on the server
/// yet: a list for that account alone, read, sent and taken away only for it. By id, never by username.
pub fn kept_key(account: &str) -> String {
    format!("starbase.words.id/{account}")
}

/// The stored text of such a list; `None` = it can't be read, so it is left alone.
pub fn read_kept(text: Option<&str>) -> Option<Vec<String>> {
    text.map_or(Some(Vec::new()), |t| serde_json::from_str(t).ok())
}

/// What to store for `words`; `None` = nothing.
pub fn write_kept(words: &[String]) -> Option<String> {
    (!words.is_empty()).then(|| serde_json::json!(words).to_string())
}

#[cfg(test)]
#[path = "word_sync_tests.rs"]
mod tests;
