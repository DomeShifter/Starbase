//! THE book of a person's own words in an app: Sheets with Kanban and Notes, Docs and Slides all use
//! it. It holds the account's list (`/api/words`) and the changes on their way to it; what the app
//! shows and checks with is the two together ([`Book::words`]).
//!
//! One request is out at a time, so changes arrive in order. A read that failed is no list at all:
//! nothing is sent before one has succeeded. Words added while nothing can be sent wait in this
//! browser under the account's name ([`Shelf`]), survive a reload and go up later; an edit or a
//! removal that failed goes back to what the server has. Undo reverses what the server says was
//! really done; when its answer was lost, what it would have done. What failed is tried again by
//! itself, with a growing gap ([`Book::due`]).

use std::collections::{BTreeSet, VecDeque};

use serde_json::{Map, Value};

use crate::own_words::{Change, Did, Entry, MAX_WORDS, Take, Words, apply, key};
use crate::web::WordsError;

/// The list of a browser where nobody is signed in: one word per line, with no name on it.
pub const OLD_LIST: &str = "starsheets_words";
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
    /// The words of the old list with no name on it.
    old: bool,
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
    /// The account's list as the server last gave it; signed out: the words themselves.
    base: Words,
    kept: Kept,
    /// Nobody was signed in when the page opened: `base` is all there is.
    local: bool,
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
    /// This app keeps the words of a signed-out browser in [`OLD_LIST`].
    keeps_old: bool,
    moved: bool,
}

/// Longest wait between two tries, in seconds.
const LONGEST_GAP: f64 = 60.0;

fn shelf_name(who: &str) -> String {
    format!("starbase.words.{who}")
}

/// The words waiting in this browser for `who`.
fn waiting(shelf: &dyn Shelf, who: &str) -> Words {
    let list = shelf.get(&shelf_name(who)).and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let list: Vec<Entry> = list.as_ref().and_then(Value::as_array).map(|a| a.iter().filter_map(Entry::from_json).collect()).unwrap_or_default();
    list.into_iter().filter(|e| e.check().is_ok()).map(|e| (e.key(), e)).collect()
}

fn set_waiting(shelf: &dyn Shelf, who: &str, words: &Words) -> bool {
    let text = (!words.is_empty()).then(|| Value::Array(words.values().map(Entry::to_json).collect()).to_string());
    shelf.set(&shelf_name(who), text.as_deref())
}

impl Book {
    /// `keeps_old`: this app keeps the words of a signed-out browser, and moves them to the account.
    pub fn new(keeps_old: bool) -> Book {
        Book { keeps_old, ..Book::default() }
    }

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

    /// Why the last request failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The old list with no name on it went to the account.
    pub fn moved(&self) -> bool {
        self.moved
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
        self.queue.iter().any(|w| !w.stored && !w.old)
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

    /// Whose page this is, when the app knows it from elsewhere. The first name stays.
    pub fn opened_by(&mut self, who: &str, shelf: &dyn Shelf) {
        if self.who.is_some() || who.is_empty() {
            return;
        }
        self.who = Some(who.to_string());
        for i in 0..self.queue.len() {
            if self.queue[i].waits() && !self.queue[i].old {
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
        if !self.local {
            // Nor does it come back from the list of the time before signing in.
            self.set_old(std::slice::from_ref(&there.text), &[], shelf);
        }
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
            let before = texts(&self.base);
            let did = apply(&mut self.base, &change, None);
            self.keep_did(id, did);
            self.set_old(&before, &texts(&self.base), shelf);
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
        if self.out.is_some() {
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
            if w.tried && w.stored {
                // Another tab may have sent it, or taken it back, since.
                let there = waiting(shelf, &who);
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
            Err(e) if e.signed_out() => self.fails = 0,
            Err(_) => (self.fails, self.read_failed) = (self.fails + 1, !matches!(op, Op::Change { .. })),
        }
        let whose = match &answer {
            Ok(l) => l.who.clone(),
            Err(e) => e.who.clone(),
        };
        if let Some(whose) = whose {
            self.opened_by(&whose, shelf);
            if self.who.as_ref() != Some(&whose) {
                let why = answer.err().filter(|e| e.status == 409).map(|e| e.message);
                let why = why.unwrap_or_else(|| "Someone else is signed in now, so your dictionary was not changed.".into());
                (self.kept, self.fails) = (Kept::SomeoneElse, 0);
                self.stop(&why, false, shelf);
                self.error = Some(why);
                self.refresh();
                return;
            }
        }
        match (op, answer) {
            (Op::Read | Op::New { .. }, Ok(list)) => self.have_read(list, shelf),
            (Op::Read | Op::New { .. }, Err(e)) => self.not_read(&e, shelf),
            (Op::Change { .. }, Ok(list)) => self.changed(list, shelf),
            (Op::Change { .. }, Err(e)) => self.not_changed(&e, shelf),
        }
        self.refresh();
    }

    fn have_read(&mut self, list: List, shelf: &dyn Shelf) {
        // One time: the words of this browser while nobody was signed in go to the account.
        let old: Vec<Entry> = if self.local { std::mem::take(&mut self.base).into_values().collect() } else { self.old_list(shelf) };
        (self.base, self.kept, self.local, self.rest, self.error) = (list.words, Kept::Server, false, false, None);
        let queued: Vec<String> = self.queue.iter().flat_map(|w| w.change.add.iter().map(Entry::key)).collect();
        let new = |e: &Entry, base: &Words| !base.contains_key(&e.key()) && !queued.contains(&e.key());
        if old.iter().all(|e| self.base.contains_key(&e.key())) {
            if !old.is_empty() {
                self.old_moved(shelf);
            }
        } else {
            let add: Vec<Entry> = old.into_iter().filter(|e| new(e, &self.base)).collect();
            if !add.is_empty() {
                self.queue.push_back(Want { change: Change { remove: vec![], add }, old: true, ..Want::default() });
            }
        }
        // Words that waited here since an earlier page.
        let mut wait = waiting(shelf, self.who.as_deref().unwrap_or_default());
        let there: Vec<String> = wait.keys().filter(|k| self.base.contains_key(*k)).cloned().collect();
        wait.retain(|_, e| new(e, &self.base));
        self.unput(there, shelf);
        if !wait.is_empty() {
            let change = Change { remove: vec![], add: wait.into_values().collect() };
            self.queue.push_back(Want { change, tried: true, stored: true, said: true, ..Want::default() });
        }
    }

    fn not_read(&mut self, e: &WordsError, shelf: &dyn Shelf) {
        if e.signed_out() && self.who.is_none() {
            if !self.local {
                self.base = self.old_list(shelf).into_iter().map(|e| (e.key(), e)).collect();
            }
            (self.local, self.kept) = (true, Kept::SignedOut);
            let before = texts(&self.base);
            for w in std::mem::take(&mut self.queue) {
                apply(&mut self.base, &w.change, None);
            }
            self.set_old(&before, &texts(&self.base), shelf);
            return;
        }
        if self.kept != Kept::Server && self.base.is_empty() {
            // Something to check with meanwhile; it goes up once the account's list is there.
            self.base = self.old_list(shelf).into_iter().map(|e| (e.key(), e)).collect();
        }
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
        if w.old && list.did.left_out == 0 {
            self.old_moved(shelf);
        } else if list.did.left_out > 0 && !w.old {
            self.full(list.did.left_out);
        }
        if !w.undone {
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
        let refused = e.status == 400;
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
            self.news = Some(match (w.change.add.pop(), w.change.remove.is_empty()) {
                (Some(word), true) => format!("\u{201c}{}\u{201d} was not added to your dictionary. {}", word.text, e.message),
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
        let Some(who) = self.who.as_deref().filter(|_| !words.is_empty()) else { return false };
        let mut all = waiting(shelf, who);
        all.extend(words.iter().map(|e| (e.key(), e.clone())));
        set_waiting(shelf, who, &all)
    }

    fn unput(&self, keys: impl IntoIterator<Item = String>, shelf: &dyn Shelf) {
        let Some(who) = self.who.as_deref() else { return };
        let mut all = waiting(shelf, who);
        let n = all.len();
        keys.into_iter().for_each(|k| drop(all.remove(&k)));
        if all.len() != n {
            set_waiting(shelf, who, &all);
        }
    }

    fn old_list(&self, shelf: &dyn Shelf) -> Vec<Entry> {
        self.old_lines(shelf).iter().map(|l| Entry::new(l)).filter(|e| e.check().is_ok()).collect()
    }

    fn old_lines(&self, shelf: &dyn Shelf) -> Vec<String> {
        let text = if self.keeps_old { shelf.get(OLD_LIST).unwrap_or_default() } else { String::new() };
        text.lines().map(str::to_string).collect()
    }

    /// Changes that list as this page changed `before` into `now` ([`keep_here`]).
    fn set_old(&self, before: &[String], now: &[String], shelf: &dyn Shelf) {
        let there = self.old_lines(shelf);
        let new = keep_here(&there, before, now);
        if self.keeps_old && new != there {
            shelf.set(OLD_LIST, (!new.is_empty()).then(|| new.join("\n")).as_deref());
        }
    }

    /// Lets go of what the account has now. Another tab may have kept a word there since: that one
    /// goes up next.
    fn old_moved(&mut self, shelf: &dyn Shelf) {
        if self.keeps_old {
            self.set_old(&texts(&self.base), &[], shelf);
            self.moved = true;
            self.read |= self.old_list(shelf).iter().any(|e| !self.base.contains_key(&e.key()));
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

fn texts(words: &Words) -> Vec<String> {
    words.values().map(|e| e.text.clone()).collect()
}

/// The words a browser without the account's list keeps in its own storage: `there` = what the
/// storage holds now (another tab may have written it), changed as this page changed `before` into `now`.
pub fn keep_here(there: &[String], before: &[String], now: &[String]) -> Vec<String> {
    let keys = |l: &[String]| l.iter().map(|w| key(w)).collect::<BTreeSet<_>>();
    let (before, after) = (keys(before), keys(now));
    let mut all: Vec<String> = there.iter().filter(|w| !before.contains(&key(w)) && !after.contains(&key(w))).chain(now).cloned().collect();
    all.sort_by_key(|w| key(w));
    all.dedup();
    all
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
