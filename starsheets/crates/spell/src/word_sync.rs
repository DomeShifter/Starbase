//! The plain bookkeeping that keeps an app's copy of the person's own words and the account's list
//! (`/api/words`) the same: Docs (its words.rs) and Sheets with Kanban (its spelling.rs).
//!
//! One request is out at a time, so a word removed and put back can't arrive the wrong way round.
//! Every answer holds the whole list: what changed on the server since the last answer (another tab
//! or app) is taken over, what changed here since then is kept and sent. A read that failed is no
//! list at all: nothing is changed and nothing is sent before one has succeeded.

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
}

impl<E> Default for Sync<E> {
    fn default() -> Self {
        Self { server: BTreeSet::new(), loaded: false, out: None, rest: None }
    }
}

impl<E: Ord + Clone> Sync<E> {
    /// The request that is out.
    pub fn out(&self) -> Option<&Op<E>> {
        self.out.as_ref()
    }

    /// The next request to send, if any. `read` = a fresh read is wanted; `generation` and `mine`
    /// are the app's own list (looked at only when it changed). `None` with `read` = ask again later.
    pub fn next(&mut self, read: bool, generation: u64, mine: impl FnOnce() -> BTreeSet<E>) -> Option<Op<E>> {
        if self.out.is_some() {
            return None;
        }
        if read {
            self.rest = None;
            self.out = Some(Op::Read);
        } else if self.loaded && self.rest != Some(generation) {
            let mine = mine();
            let add: Vec<E> = mine.difference(&self.server).cloned().collect();
            self.out = match (self.server.difference(&mine).next(), add.len()) {
                (Some(w), _) => Some(Op::Remove(w.clone())),
                (None, 0) => None,
                (None, 1) => add.into_iter().next().map(Op::Add),
                (None, _) => Some(Op::Import(add)),
            };
            if self.out.is_none() {
                self.rest = Some(generation);
            }
        }
        self.out.clone()
    }

    /// The request that was out is answered. Gives what changes here; `generation` = of `mine`.
    pub fn answered(&mut self, answer: &Result<Vec<E>, WordsError>, generation: u64, mine: &BTreeSet<E>) -> Change<E> {
        let Some(op) = self.out.take() else { return Change::default() };
        match answer {
            Ok(list) => {
                // What was asked for is done; only what changed here after it still counts as ours.
                match op {
                    Op::Read => {}
                    Op::Add(w) => drop(self.server.insert(w)),
                    Op::Import(l) => self.server.extend(l),
                    Op::Remove(w) => drop(self.server.remove(&w)),
                }
                let theirs: BTreeSet<E> = list.iter().cloned().collect();
                let add = theirs.iter().filter(|w| !mine.contains(*w) && !self.server.contains(*w)).cloned().collect();
                let remove = mine.iter().filter(|w| !theirs.contains(*w) && self.server.contains(*w)).cloned().collect();
                (self.server, self.loaded, self.rest) = (theirs, true, None);
                Change { add, remove }
            }
            // The server says no to the words themselves (too long, the dictionary is full): not kept here either.
            Err(e) if e.status == 400 => match op {
                Op::Read => Change::default(),
                Op::Add(w) => Change { add: vec![], remove: vec![w] },
                Op::Import(l) => Change { add: vec![], remove: l },
                Op::Remove(w) => Change { add: vec![w], remove: vec![] },
            },
            // Unknown: keep everything, wait for the next change or a fresh read.
            Err(_) => {
                self.rest = Some(generation);
                Change::default()
            }
        }
    }
}

#[cfg(test)]
#[path = "word_sync_tests.rs"]
mod tests;
