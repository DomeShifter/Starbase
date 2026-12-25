//! The account's own spelling words in Docs. WordCraft keeps them in craft-proof's process-wide
//! list (`wordcraft_engine::proof`); on the web nothing saves that list, so here it is read from
//! the server's words API at start-up (`GET /api/words`), again when the page gets the focus back
//! or Settings opens, and every change ("Add to Dictionary" in the right-click menu, the Proofing
//! tab, Settings › Spelling) is sent (`POST`/`DELETE`). It is the list Sheets, Slides and Kanban use.
//!
//! [`Sync`] is the plain bookkeeping, tested natively; the network side is in `web.rs`. One request
//! is out at a time, so a word removed and put back can't arrive the wrong way round. Every answer
//! holds the whole list: what changed on the server since the last answer (another tab or app) is
//! taken over, what changed here since then is kept and sent. A read that failed is no list at all:
//! nothing is changed and nothing is sent before one has succeeded.

use std::cell::RefCell;
use std::collections::BTreeSet;

use starbase_spell::web::WordsError;
use wordcraft_engine::proof;

thread_local! {
    /// What the page has done so far: for Settings and for the test hook's snapshot (`words`).
    static INFO: RefCell<Info> = RefCell::new(Info::default());
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    /// "pending" until the first read answered, then "ok", "signed-out" (401) or "offline".
    pub load: String,
    pub sent_add: u32,
    pub sent_remove: u32,
    pub failed: u32,
    /// Why the last request failed, in words.
    pub error: Option<String>,
    /// Someone asked for a fresh read ([`ask_read`]).
    pub read_asked: bool,
}

pub fn info() -> Info {
    INFO.with(|i| i.borrow().clone())
}

pub fn update_info(f: impl FnOnce(&mut Info)) {
    INFO.with(|i| f(&mut i.borrow_mut()));
}

/// Read the account's list again (and send what could not be sent before).
pub fn ask_read() {
    update_info(|i| i.read_asked = true);
}

/// The words in use here, lower case and sorted.
pub fn mine() -> BTreeSet<String> {
    proof::user_dictionary().into_iter().map(|w| w.to_lowercase()).collect()
}

/// Takes `word` out of WordCraft's list, however it was written there.
pub fn forget(word: &str) {
    for w in proof::user_dictionary().iter().filter(|w| w.to_lowercase() == word) {
        proof::remove_word(w);
    }
}

/// One request to the words API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Read,
    Add(String),
    Import(Vec<String>),
    Remove(String),
}

/// What an answer changes in the words in use here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

impl Change {
    pub fn apply(&self) {
        self.add.iter().for_each(|w| proof::add_word(w));
        self.remove.iter().for_each(|w| forget(w));
    }
}

/// What the server is known to hold and which request is out.
#[derive(Debug, Default)]
pub struct Sync {
    server: BTreeSet<String>,
    /// A read has succeeded: `server` means something.
    loaded: bool,
    out: Option<Op>,
    /// The list at this generation is the server's, or could not be sent: nothing to do until it changes.
    rest: Option<u64>,
}

impl Sync {
    /// The next request to send, if any. `read` = a fresh read is wanted; `generation` and `mine`
    /// are WordCraft's list (looked at only when it changed). `None` with `read` = ask again later.
    pub fn next(&mut self, read: bool, generation: u64, mine: impl FnOnce() -> BTreeSet<String>) -> Option<Op> {
        if self.out.is_some() {
            return None;
        }
        if read {
            self.rest = None;
            self.out = Some(Op::Read);
        } else if self.loaded && self.rest != Some(generation) {
            let mine = mine();
            let add: Vec<String> = mine.difference(&self.server).cloned().collect();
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
    pub fn answered(&mut self, answer: &Result<Vec<String>, WordsError>, generation: u64, mine: &BTreeSet<String>) -> Change {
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
                let theirs: BTreeSet<String> = list.iter().map(|w| w.to_lowercase()).collect();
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

/// One round of the bookkeeping, the same in the browser and in the tests: takes the answer that
/// came in, if any, and gives the request to send now.
pub fn step(sync: &mut Sync, answer: Option<Result<Vec<String>, WordsError>>) -> Option<Op> {
    if let Some(answer) = answer {
        let op = sync.out.clone();
        sync.answered(&answer, proof::dictionary_generation(), &mine()).apply();
        update_info(|i| {
            i.error = answer.as_ref().err().map(|e| e.message.clone());
            match (&answer, op) {
                (Ok(_), op) => {
                    i.load = "ok".into();
                    match op {
                        Some(Op::Add(_)) => i.sent_add += 1,
                        Some(Op::Import(l)) => i.sent_add += l.len() as u32,
                        Some(Op::Remove(_)) => i.sent_remove += 1,
                        _ => {}
                    }
                }
                (Err(e), Some(Op::Read)) if i.load != "ok" => i.load = if e.signed_out() { "signed-out" } else { "offline" }.into(),
                (Err(_), _) => i.failed += 1,
            }
        });
    }
    let read = info().read_asked;
    let op = sync.next(read, proof::dictionary_generation(), mine);
    if op == Some(Op::Read) {
        update_info(|i| i.read_asked = false);
    }
    op
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
