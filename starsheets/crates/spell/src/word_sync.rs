//! THE book of a person's own words in an app: Sheets with Kanban and Notes, Docs and Slides all use
//! it. It holds the account's list (`/api/words`) and the changes on their way to it; what the app
//! shows and checks with is the two together ([`Book::words`]).
//!
//! One request is out at a time, so changes arrive in order. A read that failed is no list at all:
//! nothing is sent before one has succeeded. Words added while nothing can be sent wait in this
//! browser under the account's id ([`Shelf`]), survive a reload and go up later; an edit or a
//! removal that failed goes back to what the server has. Undo reverses what the server says was
//! really done; when its answer was lost, what it would have done. What failed is tried again by
//! itself, with a growing gap ([`Book::due`]); what is refused for good is given up and said.
//!
//! With nobody signed in, or an account whose id isn't known, there is nothing to keep words under:
//! they are only on the page. The list of the time before accounts ([`OLD_LIST`]) has no owner either:
//! it is never added by itself, a person picks from it ([`old_words`], [`Book::add_old`],
//! [`forget_old`]).

use std::collections::{BTreeSet, VecDeque};

use serde_json::{Map, Value};

use crate::own_words::{Change, Did, Entry, MAX_WORDS, Take, Words, apply, key};
use crate::web::WordsError;

/// The list a browser kept before accounts had one: a word per line, with no name on it.
pub const OLD_LIST: &str = "starsheets_words";
/// Words out of Docs' own preferences, which held a copy of the list without saying whose it was
/// (until card 634), until an account's list was read to compare them with.
pub const COPY: &str = "starbase.words.copy";
/// Undo reaches this many changes back.
const UNDO: usize = 50;

/// One request to the words API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Read,
    /// `who` = the account this page was opened with: the server refuses the change for another.
    Change {
        who: String,
        change: Change,
    },
    /// Keep the damaged file aside and begin with an empty dictionary.
    New {
        who: String,
    },
}

/// What the server answers: the whole list, whose it is, and what a change really did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub who: Option<String>,
    pub words: Words,
    pub did: Did,
}

pub type Answer = Result<List, WordsError>;

/// The browser's own storage (`localStorage`); `set` says whether it was kept.
pub trait Shelf {
    fn get(&self, name: &str) -> Option<String>;
    fn set(&self, name: &str, value: Option<&str>) -> bool;
}

/// No storage: the desktop program, and pages whose browser has none.
pub struct Nowhere;

impl Shelf for Nowhere {
    fn get(&self, _: &str) -> Option<String> {
        None
    }

    fn set(&self, _: &str, _: Option<&str>) -> bool {
        false
    }
}

/// Where the words shown come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kept {
    /// Not asked for yet.
    #[default]
    Unasked,
    Loading,
    /// The account's list.
    Server,
    /// Nobody is signed in (any more).
    SignedOut,
    /// It could not be read: that is not an empty list.
    Unread,
    /// Another account is signed in now than the one this page was opened with.
    SomeoneElse,
}

/// A change on its way.
#[derive(Clone, Debug, Default)]
struct Want {
    id: u64,
    change: Change,
    /// Undo was pressed while it was out: reversed as soon as it is known what it did.
    undone: bool,
    /// It was out and no clear answer came.
    tried: bool,
    /// On the shelf too.
    stored: bool,
    /// The person was told that it waits.
    said: bool,
}

impl Want {
    /// Only words to add: these wait when they can't be sent.
    fn waits(&self) -> bool {
        self.change.remove.is_empty() && !self.undone
    }
}

#[derive(Debug, Default)]
pub struct Book {
    who: Option<String>,
    /// The id of that account: what waits here is kept under it, never under the username.
    account: Option<String>,
    /// The account's list as the server last gave it; signed out: the words themselves.
    base: Words,
    kept: Kept,
    /// There is no account: `base` is all there is.
    local: bool,
    /// That is because nobody was signed in when the page opened: closing it loses the words.
    nobody: bool,
    queue: VecDeque<Want>,
    out: Option<Op>,
    read: bool,
    /// The last try failed: wait until it is [`due`](Self::due), for the next change or a fresh read.
    rest: bool,
    /// How often in a row it failed, and when the last time was seen by [`due`](Self::due).
    fails: u32,
    failed_at: Option<f64>,
    /// The try that failed was a read.
    read_failed: bool,
    /// The account's file is damaged, and a new dictionary was asked for.
    damaged: bool,
    start: bool,
    ids: u64,
    done: VecDeque<(u64, Did)>,
    shown: Words,
    version: u64,
    error: Option<String>,
    news: Option<String>,
    /// What was picked from [`OLD_LIST`], by change: it leaves that list when the account has it.
    picked: Vec<(u64, Vec<String>)>,
}

/// Said once the damaged dictionary was set aside for a new one.
pub const STARTED: &str = "You have a new dictionary. The damaged file is kept on the server, next to it.";

/// Longest wait between two tries, in seconds.
const LONGEST_GAP: f64 = 60.0;

/// Where the words waiting for the account with this id are. No username has a "/" in it.
fn shelf_name(account: &str) -> String {
    format!("starbase.words.id/{account}")
}

/// The words waiting in this browser for `account`. `None` = the list there can't be read: it is
/// left alone, never taken for an empty one.
fn waiting(shelf: &dyn Shelf, account: &str) -> Option<Words> {
    let Some(text) = shelf.get(&shelf_name(account)) else { return Some(Words::new()) };
    let list: Value = serde_json::from_str(&text).ok()?;
    let list: Option<Vec<Entry>> = list.as_array()?.iter().map(Entry::from_json).collect();
    Some(list?.into_iter().map(|e| (e.key(), e)).collect())
}

fn set_waiting(shelf: &dyn Shelf, account: &str, words: &Words) -> bool {
    let text = (!words.is_empty()).then(|| Value::Array(words.values().map(Entry::to_json).collect()).to_string());
    shelf.set(&shelf_name(account), text.as_deref())
}

impl Book {
    /// For a program without an account: the words stay in it.
    pub fn no_account() -> Book {
        Book { local: true, kept: Kept::SignedOut, ..Book::default() }
    }

    /// The words in use here: the account's list with the changes on their way.
    pub fn words(&self) -> &Words {
        &self.shown
    }

    /// [`words`](Self::words) as they were typed, sorted.
    pub fn texts(&self) -> Vec<String> {
        self.shown.values().map(|e| e.text.clone()).collect()
    }

    /// Changes with every change of [`words`](Self::words).
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn kept(&self) -> Kept {
        self.kept
    }

    pub fn who(&self) -> Option<&str> {
        self.who.as_deref()
    }

    /// Words that can't be sent wait in this browser: the account's id is known.
    pub fn keeps(&self) -> bool {
        self.account.is_some()
    }

    /// Why the last request failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Something that didn't reach the account, for the person, once.
    pub fn take_news(&mut self) -> Option<String> {
        self.news.take()
    }

    pub fn out(&self) -> Option<&Op> {
        self.out.as_ref()
    }

    /// The account's file is damaged: only [`start_new`](Self::start_new) helps.
    pub fn damaged(&self) -> bool {
        self.damaged
    }

    /// Begin with an empty dictionary; the server keeps the damaged file aside.
    pub fn start_new(&mut self) {
        self.start = self.damaged;
    }

    /// Something here is nowhere else: closing the page would lose it.
    pub fn unsent(&self) -> bool {
        self.queue.iter().any(|w| !w.stored) || (self.nobody && !self.base.is_empty())
    }

    /// Call often: seconds until what failed is tried again; 0 = now, ask [`next`](Self::next).
    /// `None` = nothing failed. `now` in seconds; `back` = the connection has just come back.
    pub fn due(&mut self, now: f64, back: bool) -> Option<f64> {
        if self.fails == 0 || !self.rest || self.out.is_some() {
            return None;
        }
        let gap = 2f64.powi(self.fails.min(6) as i32).min(LONGEST_GAP);
        let left = *self.failed_at.get_or_insert(now) + gap - now;
        if left > 0.0 && !back {
            return Some(left);
        }
        (self.failed_at, self.rest) = (None, false);
        self.read |= self.read_failed || self.kept != Kept::Server;
        Some(0.0)
    }

    /// Read the account's list (again), and send what could not be sent before.
    pub fn ask_read(&mut self) {
        self.read = true;
        if self.kept == Kept::Unasked {
            self.kept = Kept::Loading;
        }
    }

    /// Whose page this is, and that account's id once the server has said it. The first ones stay.
    pub fn opened_by(&mut self, who: &str, account: Option<&str>, shelf: &dyn Shelf) {
        if who.is_empty() || self.who.as_deref().is_some_and(|w| w != who) {
            return;
        }
        self.who.get_or_insert_with(|| who.to_string());
        let Some(account) = account.filter(|a| !a.is_empty() && self.account.is_none()) else { return };
        self.account = Some(account.to_string());
        // The list was read before the id was known: what waits here is looked at now.
        self.read |= self.kept == Kept::Server;
        for i in 0..self.queue.len() {
            if self.queue[i].waits() {
                let entries = self.queue[i].change.add.clone();
                self.queue[i].stored = self.put(&entries, shelf);
            }
        }
    }

    /// Adds words; those that are there already stay as they are. Gives what [`undo`](Self::undo) takes.
    pub fn add(&mut self, words: &[Entry], shelf: &dyn Shelf) -> Option<u64> {
        let mut new = Words::new();
        for e in words {
            match e.check() {
                Err(why) => self.news = Some(why.into()),
                Ok(()) if self.shown.contains_key(&e.key()) => {}
                Ok(()) => drop(new.entry(e.key()).or_insert_with(|| e.clone())),
            }
        }
        let room = MAX_WORDS.saturating_sub(self.shown.len());
        if new.len() > room {
            self.full(new.len() - room);
        }
        let add: Vec<Entry> = new.into_values().take(room).collect();
        (!add.is_empty()).then(|| self.push(Change { remove: vec![], add }, shelf))
    }

    pub fn remove(&mut self, word: &str, shelf: &dyn Shelf) -> Option<u64> {
        let k = key(word);
        let there = self.shown.get(&k)?.clone();
        // Still waiting to be added: it simply isn't sent.
        let sent = usize::from(matches!(self.out, Some(Op::Change { .. })));
        let mut tried = false;
        for w in self.queue.iter_mut().skip(sent) {
            let n = w.change.add.len();
            w.change.add.retain(|e| e.key() != k);
            tried |= w.tried && w.change.add.len() != n;
        }
        self.unput([k.clone()], shelf);
        self.refresh();
        if !self.shown.contains_key(&k) && !tried {
            self.ids += 1;
            self.keep_did(self.ids, Did { removed: vec![there], ..Did::default() });
            return Some(self.ids);
        }
        Some(self.push(Change { remove: vec![Take::Word(there.text)], add: vec![] }, shelf))
    }

    /// Spells a word differently, in one request: there is no moment without the word. If the new
    /// spelling is a word that is there, the two become one.
    pub fn edit(&mut self, word: &str, text: &str, shelf: &dyn Shelf) -> Option<u64> {
        let there = self.shown.get(&key(word))?.clone();
        let mut new = there.spelt(text);
        if new.text == there.text {
            return None;
        }
        if let Err(why) = new.check() {
            self.news = Some(why.into());
            return None;
        }
        new.extra.entry("added").or_insert(Value::Null);
        Some(self.push(Change { remove: vec![Take::Word(there.text)], add: vec![new] }, shelf))
    }

    /// Reverses what change `id` really did. `false`: it did nothing (or is too long ago).
    pub fn undo(&mut self, id: u64, shelf: &dyn Shelf) -> bool {
        if let Some(at) = self.picked.iter().position(|(i, _)| *i == id) {
            // Back where they were picked from.
            set_old(shelf, &[], &self.picked.remove(at).1);
        }
        if let Some(at) = self.queue.iter().position(|w| w.id == id && !w.undone) {
            if at == 0 && matches!(self.out, Some(Op::Change { .. })) {
                // Nobody knows yet what it did. Words it takes out wait here, should the page close.
                let back: Vec<Entry> = self.queue[0].change.remove.iter().filter_map(|t| self.base.get(&t.key()).cloned()).collect();
                self.put(&back, shelf);
                self.queue[0].undone = true;
            } else if let Some(w) = self.queue.remove(at) {
                self.unput(w.change.add.iter().map(Entry::key), shelf);
                if w.tried {
                    self.push(Did { added: w.change.add, ..Did::default() }.undo(), shelf);
                }
            }
            self.refresh();
            return true;
        }
        let Some(at) = self.done.iter().position(|(i, _)| *i == id) else { return false };
        let change = self.done.remove(at).map(|(_, did)| did.undo()).unwrap_or_default();
        let some = change != Change::default();
        if some {
            self.push(change, shelf);
        } else {
            self.news = Some("That was already changed somewhere else, so there was nothing to undo.".into());
        }
        some
    }

    fn push(&mut self, change: Change, shelf: &dyn Shelf) -> u64 {
        self.ids += 1;
        let id = self.ids;
        if self.local {
            let did = apply(&mut self.base, &change, None);
            self.keep_did(id, did);
        } else {
            let mut w = Want { id, change, ..Want::default() };
            w.stored = w.waits() && self.put(&w.change.add, shelf);
            self.queue.push_back(w);
            self.rest = false;
            // Not readable a moment ago, or signed out: look again before giving up.
            self.read |= self.kept != Kept::Server && self.out != Some(Op::Read);
        }
        self.refresh();
        id
    }

    /// The next request to send, if any.
    pub fn next(&mut self, shelf: &dyn Shelf) -> Option<Op> {
        if self.out.is_some() || self.local {
            return None;
        }
        if let Some(who) = self.who.clone().filter(|_| std::mem::take(&mut self.start)) {
            self.rest = false;
            self.out = Some(Op::New { who });
            return self.out.clone();
        }
        if self.read {
            (self.read, self.rest) = (false, false);
            self.out = Some(Op::Read);
            return self.out.clone();
        }
        if self.kept != Kept::Server || self.rest {
            return None;
        }
        let who = self.who.clone().unwrap_or_default();
        while let Some(w) = self.queue.front_mut() {
            if w.tried
                && w.stored
                && let Some(there) = self.account.as_deref().and_then(|a| waiting(shelf, a))
            {
                // Another tab may have sent it, or taken it back, since.
                w.change.add.retain(|e| there.contains_key(&e.key()));
            }
            if w.change != Change::default() {
                self.out = Some(Op::Change { who, change: w.change.clone() });
                break;
            }
            self.queue.pop_front();
        }
        self.refresh();
        self.out.clone()
    }

    /// The request that was out is answered.
    pub fn answered(&mut self, answer: Answer, shelf: &dyn Shelf) {
        let Some(op) = self.out.take() else { return };
        self.failed_at = None;
        self.damaged = answer.as_ref().is_err_and(|e| e.damaged);
        match &answer {
            Ok(_) => (self.fails, self.read_failed) = (0, false),
            // Signed out is no failure, and trying again doesn't help.
            Err(e) if e.signed_out() || e.other_person() => self.fails = 0,
            Err(_) => (self.fails, self.read_failed) = (self.fails + 1, !matches!(op, Op::Change { .. })),
        }
        let whose = match &answer {
            Ok(l) => l.who.clone(),
            Err(e) => e.who.clone(),
        };
        let other = matches!(&answer, Err(e) if e.other_person());
        if whose.is_some() || other {
            whose.iter().filter(|_| !other).for_each(|w| self.opened_by(w, None, shelf));
            if other || self.who != whose {
                let why = answer.err().filter(|e| e.status == 409 || other).map(|e| e.message);
                let why = why.unwrap_or_else(|| "Someone else is signed in now, so your dictionary was not changed.".into());
                (self.kept, self.fails) = (Kept::SomeoneElse, 0);
                self.stop(&why, false, shelf);
                self.error = Some(why);
                self.refresh();
                return;
            }
        }
        match (op, answer) {
            (Op::Read, Ok(list)) => self.have_read(list, shelf),
            (Op::New { .. }, Ok(list)) => {
                self.have_read(list, shelf);
                self.news = Some(STARTED.into());
            }
            (Op::Read | Op::New { .. }, Err(e)) => self.not_read(&e, shelf),
            (Op::Change { .. }, Ok(list)) => self.changed(list, shelf),
            (Op::Change { .. }, Err(e)) => self.not_changed(&e, shelf),
        }
        self.refresh();
    }

    fn have_read(&mut self, list: List, shelf: &dyn Shelf) {
        (self.base, self.kept, self.rest, self.error) = (list.words, Kept::Server, false, None);
        let there: Vec<String> = self.waits_here(shelf).into_keys().filter(|k| self.base.contains_key(k)).collect();
        self.unput(there, shelf);
        self.take_waiting(shelf);
        self.compare_copy(shelf);
        self.let_go(shelf);
    }

    /// Words of [`COPY`] that are this account's are no news; the others can be picked from.
    fn compare_copy(&self, shelf: &dyn Shelf) {
        let Some(copy) = shelf.get(COPY) else { return };
        let queued: BTreeSet<String> = self.queue.iter().flat_map(|w| w.change.add.iter().map(Entry::key)).collect();
        let mine = |w: &str| self.base.contains_key(&key(w)) || queued.contains(&key(w));
        let others: Vec<String> = copy.lines().filter(|w| !mine(w)).map(str::to_string).collect();
        set_old(shelf, &[], &others);
        shelf.set(COPY, None);
    }

    fn waits_here(&self, shelf: &dyn Shelf) -> Words {
        self.account.as_deref().and_then(|a| waiting(shelf, a)).unwrap_or_default()
    }

    /// Words that waited here since an earlier page join the queue.
    fn take_waiting(&mut self, shelf: &dyn Shelf) {
        let mut wait = self.waits_here(shelf);
        let queued: Vec<String> = self.queue.iter().flat_map(|w| w.change.add.iter().map(Entry::key)).collect();
        wait.retain(|k, e| !self.base.contains_key(k) && !queued.contains(k) && e.check().is_ok());
        if !wait.is_empty() {
            let change = Change { remove: vec![], add: wait.into_values().collect() };
            self.queue.push_back(Want { change, tried: true, stored: true, said: true, ..Want::default() });
        }
    }

    fn not_read(&mut self, e: &WordsError, shelf: &dyn Shelf) {
        if e.signed_out() && self.who.is_none() {
            (self.local, self.nobody, self.kept) = (true, true, Kept::SignedOut);
            for w in std::mem::take(&mut self.queue) {
                apply(&mut self.base, &w.change, None);
            }
            return;
        }
        // Something to check with meanwhile.
        self.take_waiting(shelf);
        self.kept = match self.kept {
            _ if e.signed_out() => Kept::SignedOut,
            Kept::Server => Kept::Server,
            _ => Kept::Unread,
        };
        self.rest = true;
        self.error = Some(e.message.clone());
        self.stop(&e.said(), e.signed_out(), shelf);
    }

    fn changed(&mut self, list: List, shelf: &dyn Shelf) {
        let Some(w) = self.queue.pop_front() else { return };
        (self.base, self.error) = (list.words, None);
        self.unput(w.change.add.iter().map(Entry::key), shelf);
        self.let_go(shelf);
        if list.did.left_out > 0 {
            self.full(list.did.left_out);
        }
        if !w.undone {
            // The server says yes and still has the word: it shows here again, and that is said.
            let stays = |t: &&Take| matches!(t, Take::Word(_)) && !list.did.removed.iter().any(|e| e.key() == t.key());
            let stays = w.change.remove.iter().filter(stays).find_map(|t| self.base.get(&t.key()));
            if let Some(e) = stays.filter(|e| !w.change.add.iter().any(|a| a.key() == e.key())) {
                self.news = Some(format!("\u{201c}{}\u{201d} was not removed from your dictionary: it is still in the list on the server.", e.text));
            }
            self.keep_did(w.id, list.did);
            return;
        }
        self.unput(w.change.remove.iter().map(Take::key), shelf);
        self.first(list.did.undo(), shelf);
    }

    fn not_changed(&mut self, e: &WordsError, shelf: &dyn Shelf) {
        if e.signed_out() {
            self.kept = Kept::SignedOut;
            self.error = Some(e.message.clone());
            return self.stop(&e.said(), true, shelf);
        }
        let refused = e.refused();
        if self.queue.front().is_some_and(Want::waits) && !refused {
            self.queue[0].tried = true;
            (self.rest, self.error) = (true, Some(e.message.clone()));
            return self.stop(&e.said(), false, shelf);
        }
        let Some(mut w) = self.queue.pop_front() else { return };
        if refused && w.waits() && w.change.add.len() > 1 {
            // One of them isn't wanted: each is asked about alone, so the others get in and it is
            // said which one it was.
            let one = |e: &Entry| Want { change: Change { remove: vec![], add: vec![e.clone()] }, ..w.clone() };
            let each: Vec<Want> = w.change.add.iter().map(one).collect();
            return each.into_iter().rev().for_each(|w| self.queue.push_front(w));
        }
        self.unput(w.change.add.iter().map(Entry::key), shelf);
        if !refused {
            // It may have been done all the same: Undo takes back what it would have done.
            let did = apply(&mut self.base.clone(), &w.change, None);
            if w.undone {
                self.unput(w.change.remove.iter().map(Take::key), shelf);
                self.first(did.undo(), shelf);
            } else {
                self.keep_did(w.id, did);
            }
        } else if w.undone {
            self.unput(w.change.remove.iter().map(Take::key), shelf);
        }
        if !w.undone {
            self.news = Some(match (w.change.add.pop(), w.change.remove.pop()) {
                (Some(word), None) => format!("\u{201c}{}\u{201d} was not added to your dictionary. {}", word.text, e.message),
                (None, Some(Take::Word(word))) if refused => format!("\u{201c}{word}\u{201d} was not removed from your dictionary. {}", e.message),
                _ => e.said(),
            });
        }
        if !refused {
            // Back to what the server has, whatever that is.
            self.error = Some(e.message.clone());
            self.read = true;
        }
    }

    /// `change` goes before everything that waits.
    fn first(&mut self, change: Change, shelf: &dyn Shelf) {
        if change == Change::default() {
            return;
        }
        let mut w = Want { change, ..Want::default() };
        w.stored = w.waits() && self.put(&w.change.add, shelf);
        self.queue.push_front(w);
    }

    /// Nothing can be sent now: words to add wait, everything else is given up, and the person is
    /// told once (`quiet` = not about the words that wait).
    fn stop(&mut self, why: &str, quiet: bool, shelf: &dyn Shelf) {
        let (mut say, mut waits, mut gone) = (false, false, Vec::new());
        for mut w in std::mem::take(&mut self.queue) {
            if w.waits() {
                say |= !quiet && !w.said;
                waits |= w.stored;
                w.said |= !quiet;
                self.queue.push_back(w);
            } else if w.undone {
                self.unput(w.change.add.iter().map(Entry::key).chain(w.change.remove.iter().map(Take::key)), shelf);
            } else {
                say = true;
                if w.change.add.is_empty() {
                    gone.extend(w.change.remove.iter().map(Take::key));
                }
            }
        }
        // Taken out again while it was on its way up: then it doesn't wait either.
        self.queue.iter_mut().for_each(|w| w.change.add.retain(|e| !gone.contains(&e.key())));
        self.unput(gone, shelf);
        if say {
            let later = if waits { " Words you add are kept in this browser until then." } else { "" };
            self.news = Some(format!("{why}{later}"));
        }
    }

    fn full(&mut self, left_out: usize) {
        let which = if left_out == 1 { "One word was".to_string() } else { format!("{left_out} words were") };
        self.news = Some(format!("Your dictionary is full ({MAX_WORDS} words). {which} left out. Remove some first."));
    }

    fn keep_did(&mut self, id: u64, did: Did) {
        self.done.push_back((id, did));
        if self.done.len() > UNDO {
            self.done.pop_front();
        }
    }

    fn put(&self, words: &[Entry], shelf: &dyn Shelf) -> bool {
        let Some(who) = self.account.as_deref().filter(|_| !words.is_empty()) else { return false };
        let Some(mut all) = waiting(shelf, who) else { return false };
        all.extend(words.iter().map(|e| (e.key(), e.clone())));
        set_waiting(shelf, who, &all)
    }

    fn unput(&self, keys: impl IntoIterator<Item = String>, shelf: &dyn Shelf) {
        let Some(who) = self.account.as_deref() else { return };
        let Some(mut all) = waiting(shelf, who) else { return };
        let n = all.len();
        keys.into_iter().for_each(|k| drop(all.remove(&k)));
        if all.len() != n {
            set_waiting(shelf, who, &all);
        }
    }

    /// Adds words picked from [`OLD_LIST`]. Each stays in that list until the account has it.
    pub fn add_old(&mut self, words: &[String], shelf: &dyn Shelf) -> Option<u64> {
        let entries: Vec<Entry> = words.iter().map(|w| Entry::new(w)).collect();
        let id = self.add(&entries, shelf);
        self.picked.push((id.unwrap_or_default(), words.to_vec()));
        self.let_go(shelf);
        id
    }

    /// Picked words that the account has now leave the old list.
    fn let_go(&self, shelf: &dyn Shelf) {
        if self.kept == Kept::Server {
            let there: Vec<String> = self.picked.iter().flat_map(|(_, l)| l).filter(|w| self.base.contains_key(&key(w))).cloned().collect();
            set_old(shelf, &there, &[]);
        }
    }

    fn refresh(&mut self) {
        let mut now = self.base.clone();
        for w in self.queue.iter().filter(|w| !w.undone) {
            apply(&mut now, &w.change, None);
        }
        if now != self.shown {
            self.shown = now;
            self.version += 1;
        }
    }
}

/// Takes words without an owner in, to be compared with the next list that is read.
pub fn set_aside(words: &[String], shelf: &dyn Shelf) -> bool {
    let mut all: Vec<String> = shelf.get(COPY).unwrap_or_default().lines().map(str::to_string).collect();
    let mut have: BTreeSet<String> = all.iter().map(|w| key(w)).collect();
    all.extend(words.iter().map(|w| w.trim()).filter(|w| !w.is_empty() && have.insert(key(w))).map(str::to_string));
    all.is_empty() || shelf.set(COPY, Some(&all.join("\n")))
}

/// The words of [`OLD_LIST`], to pick from.
pub fn old_words(shelf: &dyn Shelf) -> Vec<String> {
    shelf.get(OLD_LIST).unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// Takes `words` out of [`OLD_LIST`].
pub fn forget_old(words: &[String], shelf: &dyn Shelf) {
    set_old(shelf, words, &[]);
}

/// Undoes [`forget_old`].
pub fn put_back_old(words: &[String], shelf: &dyn Shelf) {
    set_old(shelf, &[], words);
}

fn set_old(shelf: &dyn Shelf, take: &[String], put: &[String]) {
    let there = old_words(shelf);
    let keys = |l: &[String]| l.iter().map(|w| key(w)).collect::<BTreeSet<_>>();
    let (take, have) = (keys(take), keys(&there));
    let mut new: Vec<String> = there.iter().filter(|w| !take.contains(&key(w))).cloned().collect();
    new.extend(put.iter().filter(|w| !have.contains(&key(w))).cloned());
    if new != there {
        shelf.set(OLD_LIST, (!new.is_empty()).then(|| new.join("\n")).as_deref());
    }
}

/// Request body of a change.
pub fn change_body(who: &str, change: &Change) -> String {
    let mut m = Map::new();
    m.insert("for".into(), who.into());
    m.insert("remove".into(), change.remove.iter().map(Take::to_json).collect());
    m.insert("add".into(), change.add.iter().map(Entry::to_json).collect());
    Value::Object(m).to_string()
}

#[cfg(test)]
#[path = "word_sync_tests.rs"]
mod tests;
