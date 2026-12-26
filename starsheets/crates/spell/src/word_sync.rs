//! THE book of a person's own words in an app: Sheets with Kanban and Notes, Docs and Slides all use
//! it. It holds the account's list (`/api/words`) and, for every word that should be different there, the
//! person's LAST wish ([`Wish`]); what the app shows and checks with is the two together ([`Book::words`]).
//!
//! A wish is sent, again and again, until the server has answered it, and only a refusal for good ends
//! it otherwise (that is said). A later wish for the same word takes its place, also while a request is
//! out. One request is out at a time, one for each thing the person did. A read that failed is no list at
//! all: nothing is sent before one has succeeded. Words to add also wait in this browser under the
//! account's id ([`Shelf`]) and survive a reload; for anything else closing the page asks first
//! ([`Book::unsent`]). Undo wishes back what was there, as far as this page really changed it. What
//! failed is tried again by itself, with a growing gap ([`Book::due`]).
//!
//! With nobody signed in, or an account whose id isn't known, there is nothing to keep words under:
//! they are only on the page. Lists of older versions ([`OLD_LIST`], [`UNOWNED`]) have no owner either:
//! they are never added by themselves, a person picks from them ([`old_words`], [`Book::add_old`],
//! [`forget_old`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::{Map, Value};

use crate::own_words::{Change, Did, Entry, MAX_WORDS, Take, Words, apply, key};
use crate::web::WordsError;

/// The list a browser kept before accounts had one: a word per line, with no name on it.
pub const OLD_LIST: &str = "starsheets_words";
/// More words without an owner, a word per line: [`COPY`] once compared, and what was picked or forgotten
/// and put back. Not in [`OLD_LIST`]: a list belongs to the account that made it.
pub const UNOWNED: &str = "starbase.words.unowned";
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
    /// A new dictionary was made ([`Op::New`]); `false` = the one there can be read, so it stayed.
    pub made: bool,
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

/// How one word should be on the account.
#[derive(Clone, Debug, Default)]
struct Wish {
    /// `None` = not there.
    want: Option<Entry>,
    /// What may be taken out for it: any spelling, or only what this page knew or sent.
    takes: Vec<Take>,
    /// What the person did: its words go in one request, so an edit is never half done.
    by: u64,
    /// Refused together with others: asked about by itself.
    alone: bool,
    /// It was sent, and no list came since: the account may have it or not, whatever `base` says.
    sent: bool,
    /// Its answer was lost, or it is from an earlier page: another tab may have sent it since.
    tried: bool,
    /// Its word waits in this browser too, where another tab may take it up.
    stored: bool,
    /// The person was told that it waits.
    said: bool,
    /// The list here is no reason to leave it unsent: another device may have removed the word since (a newer
    /// list tells), or another tab may be sending it (only the answer to this tells).
    ask: bool,
}

impl Wish {
    fn change(&self) -> Change {
        let same = |t: &Take| matches!((t, &self.want), (Take::Like(e), Some(w)) if e.text == w.text);
        let any = self.takes.iter().find(|t| matches!(t, Take::Word(_)));
        let remove = any.map_or_else(|| self.takes.iter().filter(|t| !same(t)).cloned().collect(), |t| vec![t.clone()]);
        Change { remove, add: self.want.clone().into_iter().collect() }
    }

    /// Closing the page loses nothing: all of it is kept in this browser.
    fn safe(&self) -> bool {
        self.stored && self.takes.iter().all(|t| matches!((t, &self.want), (Take::Like(e), Some(w)) if e.text == w.text))
    }

    /// It may be on the account now: whatever is wished later may take it out, as this page's own.
    fn own(&mut self) {
        if let Some(own) = self.want.as_ref().map(|e| Take::Like(Entry::new(&e.text))).filter(|t| !self.takes.contains(t)) {
            self.takes.push(own);
        }
    }

    /// Whether the account would change by it. `there` = the word on the account; `known` = its list was read.
    fn matters(&self, there: Option<&Entry>, known: bool) -> bool {
        let remove = self.change().remove;
        match there {
            _ if !known => self.want.is_some() || !remove.is_empty(),
            None => self.want.is_some(),
            Some(there) => self.want.as_ref().is_none_or(|w| w.text != there.text) && remove.iter().any(|t| t.fits(there)),
        }
    }
}

/// The changes of several wishes in one.
fn together<'a>(wishes: impl IntoIterator<Item = &'a Wish>) -> Change {
    let mut all = Change::default();
    for c in wishes.into_iter().map(Wish::change) {
        all.remove.extend(c.remove);
        all.add.extend(c.add);
    }
    all
}

/// Something the person did, for Undo.
#[derive(Clone, Debug)]
struct Act {
    id: u64,
    did: Did,
    /// Words it took out that were only wished: the server may never have had them.
    waited: BTreeSet<String>,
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
    /// `base` is the account's list. Not before the first read, nor when a request that was refused may have
    /// been done by an earlier try.
    known: bool,
    /// By word.
    wishes: BTreeMap<String, Wish>,
    /// What waited in this browser when [`hold_shelf`](Self::hold_shelf) looked last; `None` = look again.
    held: Option<Option<String>>,
    out: Option<Op>,
    /// The change that is out: [`Wish::by`], and its words, each with what [`Wish::sent`] was before.
    sending: (u64, Vec<(String, bool)>),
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
    done: VecDeque<Act>,
    shown: Words,
    version: u64,
    error: Option<String>,
    news: Option<String>,
    /// What [`stop`](Self::stop) said last: that changes wait.
    waits: String,
    /// Words refused for good, until the others that wait have had their answer: said together, with
    /// the last reason.
    refused: Vec<String>,
    refused_why: String,
    /// What was picked from [`old_words`], by change: it leaves those when the account has it.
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
    #[cfg(test)]
    tests::PARSED.set(tests::PARSED.get() + 1);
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

    /// [`take_news`](Self::take_news) for a window that always shows [`error`](Self::error) and that changes
    /// wait: only what it doesn't show already.
    pub fn take_other_news(&mut self) -> Option<String> {
        self.news.take().filter(|n| self.error.is_none() || *n != self.waits)
    }

    pub fn out(&self) -> Option<&Op> {
        self.out.as_ref()
    }

    /// Some change is still on its way to the account.
    pub fn pending(&self) -> bool {
        !self.wishes.is_empty()
    }

    /// The word was added here just now: the day it gets isn't known yet, and that is not an old word
    /// without one.
    pub fn is_new(&self, key: &str) -> bool {
        self.wishes.get(key).and_then(|w| w.want.as_ref()).is_some_and(|e| !e.extra.contains_key("added"))
    }

    /// The account's file is damaged: only [`start_new`](Self::start_new) helps.
    pub fn damaged(&self) -> bool {
        self.damaged
    }

    /// Begin with an empty dictionary; the server keeps the damaged file aside.
    pub fn start_new(&mut self) {
        self.start = self.damaged;
    }

    /// Something here is nowhere else, or wasn't said yet: closing the page would lose it.
    pub fn unsent(&self) -> bool {
        // On its way is a removal of a word that is wished again: it may arrive after the page that adds it.
        let wished = |t: &Take| self.wishes.get(&t.key()).is_some_and(|w| w.want.is_some());
        let crossing = matches!(&self.out, Some(Op::Change { change, .. }) if change.remove.iter().any(wished));
        crossing || !self.refused.is_empty() || self.wishes.values().any(|w| !w.safe()) || (self.nobody && !self.base.is_empty())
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
        let wished: Vec<String> = self.wishes.keys().cloned().collect();
        self.shelve(&wished, shelf);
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
        (!add.is_empty()).then(|| self.act(&Change { remove: vec![], add }, shelf))
    }

    pub fn remove(&mut self, word: &str, shelf: &dyn Shelf) -> Option<u64> {
        self.remove_all(&[word.to_string()], shelf)
    }

    /// Removes several words in one change, so one [`undo`](Self::undo) brings all of them back.
    pub fn remove_all(&mut self, words: &[String], shelf: &dyn Shelf) -> Option<u64> {
        let there = words.iter().filter_map(|w| self.shown.get(&key(w)));
        let remove: Vec<Take> = there.map(|e| Take::Word(e.text.clone())).collect();
        (!remove.is_empty()).then(|| self.act(&Change { remove, add: vec![] }, shelf))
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
        let before = self.wishes.get(&there.key()).map(|w| w.by);
        let id = self.act(&Change { remove: vec![Take::Word(there.text)], add: vec![new] }, shelf);
        // An edit of an edit: the first word goes when the last one comes.
        self.wishes.values_mut().filter(|w| Some(w.by) == before && w.want.is_none()).for_each(|w| w.by = id);
        Some(id)
    }

    /// Reverses what change `id` really did. `false`: it did nothing (or is too long ago).
    pub fn undo(&mut self, id: u64, shelf: &dyn Shelf) -> bool {
        if let Some(at) = self.picked.iter().position(|(i, _)| *i == id) {
            // Back among the words to pick from.
            set_old(shelf, &[], &self.picked.remove(at).1);
        }
        let Some(at) = self.done.iter().position(|a| a.id == id) else { return false };
        let change = self.done.remove(at).map(|a| a.did.undo()).unwrap_or_default();
        let some = change != Change::default();
        if some {
            self.wish(&change, shelf);
        } else {
            self.news = Some("That was already changed somewhere else, so there was nothing to undo.".into());
        }
        some
    }

    /// Something the person does, that can be undone.
    fn act(&mut self, change: &Change, shelf: &dyn Shelf) -> u64 {
        let act = self.wish(change, shelf);
        let id = act.id;
        self.done.push_back(act);
        if self.done.len() > UNDO {
            self.done.pop_front();
        }
        id
    }

    /// From now on the words of `change` should be as it says.
    fn wish(&mut self, change: &Change, shelf: &dyn Shelf) -> Act {
        self.hold_shelf(shelf);
        self.ids += 1;
        let id = self.ids;
        let mut shown = self.shown.clone();
        let mut did = apply(if self.local { &mut self.base } else { &mut shown }, change, None);
        let (removed, added) = (by_key(&did.removed), by_key(&did.added));
        let waits = |k: &String| self.wishes.get(k).is_some_and(|w| w.want.is_some());
        let waited = removed.keys().filter(|k| waits(k)).cloned().collect();
        if self.local && did.left_out > 0 {
            // The server says it for an account.
            self.full(did.left_out);
        }
        if !self.local {
            for t in change.remove.iter().filter(|t| removed.contains_key(&t.key())) {
                self.set(t.key(), None, Some(t), id);
            }
            for e in &change.add {
                let k = e.key();
                // It shows already: then it stays as it is, but is asked for: another device may have removed it.
                let there = self.shown.get(&k).filter(|_| !added.contains_key(&k)).cloned();
                if there.is_some() && self.known && self.wishes.get(&k).is_some_and(|w| !w.tried) {
                    continue; // on its way already, and not given up when another tab takes it back
                }
                self.set(k.clone(), Some(there.unwrap_or_else(|| e.clone())), change.remove.iter().find(|t| t.key() == k), id);
            }
            let new: Vec<String> = self.wishes.iter().filter(|(_, w)| w.by == id).map(|(k, _)| k.clone()).collect();
            self.shelve(&new, shelf);
            self.rest = false;
            // Not readable a moment ago, or signed out: look again before giving up.
            self.read |= self.kept != Kept::Server && self.out != Some(Op::Read);
            self.tidy(shelf);
        }
        self.refresh();
        // The day it gets is not known before the server says it.
        did.added.iter_mut().for_each(|e| e.extra.clear());
        Act { id, did, waited }
    }

    /// The last wish for one word, in place of the one before.
    fn set(&mut self, k: String, want: Option<Entry>, take: Option<&Take>, by: u64) {
        let old = self.wishes.remove(&k).unwrap_or_default();
        // Seen on the account, but another device may have removed it since.
        let there = |w: &Entry| self.base.get(&k).is_some_and(|b| b.text == w.text);
        let ask = want.as_ref().map_or(old.ask, there);
        let mut takes = old.takes;
        // Any spelling only when that is asked for now, or as long as nobody knows which one is there.
        takes.retain(|t| !self.known || matches!(t, Take::Like(_)));
        let any = take.filter(|t| matches!(t, Take::Word(_))).cloned();
        for t in self.base.get(&k).cloned().map(Take::Like).into_iter().chain(any) {
            if !takes.contains(&t) {
                takes.push(t);
            }
        }
        self.wishes.insert(k, Wish { want, takes, by, ask, sent: old.sent, ..Wish::default() });
    }

    /// Keeps these wishes in this browser too. Only what is just to be added can be kept there.
    fn shelve(&mut self, keys: &[String], shelf: &dyn Shelf) {
        self.held = None;
        let add: Vec<Entry> = keys.iter().filter_map(|k| self.wishes.get(k)?.want.clone()).collect();
        let put = self.put(&add, shelf);
        let waited = self.waits_here(shelf);
        self.unput(keys.iter().filter(|k| self.wishes.get(*k).is_some_and(|w| w.want.is_none())).cloned(), shelf);
        for k in keys {
            if let Some(w) = self.wishes.get_mut(k) {
                w.stored = put && w.want.is_some();
                // Taken off the shelf, where another tab may have found it: it may be sending it.
                w.ask |= w.want.is_none() && !w.takes.is_empty() && waited.contains_key(k);
            }
        }
    }

    /// The wishes for these words are over.
    fn end(&mut self, keys: &[String], shelf: &dyn Shelf) {
        let added = |k: &&String| self.wishes.remove(*k).is_some_and(|w| w.want.is_some());
        let added: Vec<String> = keys.iter().filter(added).cloned().collect();
        self.unput(added, shelf);
    }

    /// Wishes the account fulfils already are over.
    fn tidy(&mut self, shelf: &dyn Shelf) {
        let over = |(k, w): &(&String, &Wish)| !w.sent && !w.ask && !w.matters(self.base.get(*k), self.known);
        let over: Vec<String> = self.wishes.iter().filter(over).map(|(k, _)| k.clone()).collect();
        // Nothing was to be taken out for it: it was there all along, and Undo leaves it.
        let theirs = |k: &String| self.wishes.get(k).filter(|w| w.want.is_some() && w.takes.is_empty()).map(|w| (w.by, k.clone()));
        let theirs: BTreeSet<(u64, String)> = over.iter().filter_map(theirs).collect();
        for a in self.done.iter_mut().filter(|a| theirs.iter().any(|(by, _)| *by == a.id)) {
            a.did.added.retain(|e| !theirs.contains(&(a.id, e.key())));
        }
        self.end(&over, shelf);
    }

    /// The next request to send, if any.
    pub fn next(&mut self, shelf: &dyn Shelf) -> Option<Op> {
        self.hold_shelf(shelf);
        if self.out.is_some() || self.local {
            return None;
        }
        if let Some(who) = self.who.clone().filter(|_| std::mem::take(&mut self.start)) {
            self.rest = false;
            self.out = Some(Op::New { who });
            return self.out.clone();
        }
        // The list says which of the two it was.
        self.read |= self.kept == Kept::Server && !self.rest && !self.left_shelf(shelf).is_empty();
        if self.read {
            (self.read, self.rest) = (false, false);
            self.out = Some(Op::Read);
            return self.out.clone();
        }
        if self.kept != Kept::Server || self.rest {
            return None;
        }
        let Some(by) = self.wishes.values().map(|w| w.by).min() else {
            self.say_refused();
            return None;
        };
        let one = self.wishes.iter().find(|(_, w)| w.by == by && w.alone).map(|(k, _)| k.clone());
        let mut sending = Vec::new();
        for (k, w) in self.wishes.iter_mut().filter(|(k, w)| w.by == by && one.as_ref().is_none_or(|o| o == *k)) {
            sending.push((k.clone(), std::mem::replace(&mut w.sent, true) || w.ask));
            w.own();
        }
        let change = together(sending.iter().filter_map(|(k, _)| self.wishes.get(k)));
        self.sending = (by, sending);
        self.out = Some(Op::Change { who: self.who.clone().unwrap_or_default(), change });
        self.out.clone()
    }

    /// Another tab takes a word off the shelf when it has sent it, or saw it on the account. While this
    /// page has still to send it, it stays there; and the account may have it already.
    fn hold_shelf(&mut self, shelf: &dyn Shelf) {
        if !self.wishes.values().any(|w| w.stored && !w.tried) {
            return;
        }
        let Some(account) = self.account.as_deref() else { return };
        // It is asked in every frame, and reading out thousands of words takes long.
        let text = shelf.get(&shelf_name(account));
        if self.held.as_ref() == Some(&text) {
            return;
        }
        let there = waiting(shelf, account);
        self.held = Some(text);
        let Some(there) = there else { return };
        let gone = |(k, w): &(&String, &Wish)| !w.tried && w.stored && !there.contains_key(*k);
        let gone: Vec<String> = self.wishes.iter().filter(gone).map(|(k, _)| k.clone()).collect();
        if gone.is_empty() {
            return;
        }
        self.sending.1.iter_mut().filter(|(k, _)| gone.contains(k)).for_each(|(_, before)| *before = true);
        for k in &gone {
            if let Some(w) = self.wishes.get_mut(k) {
                w.sent = true;
                w.own();
            }
        }
        self.shelve(&gone, shelf);
    }

    /// Words that waited on the shelf and are gone from it: another tab has sent them, or taken them back.
    fn left_shelf(&self, shelf: &dyn Shelf) -> Vec<String> {
        let Some(there) = self.account.as_deref().and_then(|a| waiting(shelf, a)) else { return vec![] };
        let gone = |(k, w): &(&String, &Wish)| w.tried && w.safe() && !there.contains_key(*k);
        self.wishes.iter().filter(gone).map(|(k, _)| k.clone()).collect()
    }

    /// The request that was out is answered.
    pub fn answered(&mut self, answer: Answer, shelf: &dyn Shelf) {
        let Some(op) = self.out.take() else { return };
        self.failed_at = None;
        self.hold_shelf(shelf);
        let sending = std::mem::take(&mut self.sending);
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
                self.say_refused();
                self.refresh();
                return;
            }
        }
        match (op, answer) {
            (Op::Read, Ok(list)) => self.have_read(list, shelf),
            (Op::New { .. }, Ok(list)) => {
                let made = list.made;
                self.have_read(list, shelf);
                if made {
                    self.news = Some(STARTED.into());
                }
            }
            (Op::Read | Op::New { .. }, Err(e)) => self.not_read(&e, shelf),
            (Op::Change { .. }, Ok(list)) => self.changed(sending, list, shelf),
            (Op::Change { change, .. }, Err(e)) => self.not_changed(sending, change, &e, shelf),
        }
        if self.rest || self.kept != Kept::Server || self.wishes.values().all(|w| w.want.is_none()) {
            self.say_refused();
        }
        self.refresh();
    }

    /// Tells the person about all words that were refused, before anything else there is to say.
    fn say_refused(&mut self) {
        let words = std::mem::take(&mut self.refused);
        if !words.is_empty() {
            let what = if let [word] = words.as_slice() { format!("\u{201c}{word}\u{201d} was") } else { format!("{} words were", words.len()) };
            let more = self.news.take().map(|n| format!(" {n}")).unwrap_or_default();
            self.news = Some(format!("{what} not added to your dictionary. {}{more}", self.refused_why));
        }
    }

    fn have_read(&mut self, list: List, shelf: &dyn Shelf) {
        (self.kept, self.rest) = (Kept::Server, false);
        self.have_list(list.words);
        for k in self.left_shelf(shelf) {
            self.wishes.remove(&k);
        }
        let there: Vec<String> = self.waits_here(shelf).into_keys().filter(|k| self.base.contains_key(k)).collect();
        self.unput(there, shelf);
        self.take_waiting(shelf);
        self.compare_copy(shelf);
        self.let_go(shelf);
        self.tidy(shelf);
    }

    /// The account's list as it is now, with everything that was sent done or not.
    fn have_list(&mut self, words: Words) {
        (self.base, self.known, self.error) = (words, true, None);
        // Not what another tab may be sending just now.
        for (k, w) in &mut self.wishes {
            w.sent = w.tried && !self.base.contains_key(k);
            w.ask &= w.want.is_none();
        }
    }

    /// Words of [`COPY`] that are this account's are no news; the others can be picked from.
    fn compare_copy(&self, shelf: &dyn Shelf) {
        let Some(copy) = shelf.get(COPY) else { return };
        let mine = |w: &str| self.base.contains_key(&key(w)) || self.wishes.get(&key(w)).is_some_and(|w| w.want.is_some());
        let others: Vec<String> = copy.lines().filter(|w| !mine(w)).map(str::to_string).collect();
        if set_old(shelf, &[], &others) {
            shelf.set(COPY, None);
        }
    }

    fn waits_here(&self, shelf: &dyn Shelf) -> Words {
        self.account.as_deref().and_then(|a| waiting(shelf, a)).unwrap_or_default()
    }

    /// Words that waited here since an earlier page, or were put there by another tab.
    fn take_waiting(&mut self, shelf: &dyn Shelf) {
        self.ids += 1;
        for (k, e) in self.waits_here(shelf) {
            if !self.base.contains_key(&k) && !self.wishes.contains_key(&k) && e.check().is_ok() {
                let takes = vec![Take::Like(e.clone())];
                let w = Wish { want: Some(e), takes, by: self.ids, sent: true, tried: true, stored: true, said: true, alone: false, ask: false };
                self.wishes.insert(k, w);
            }
        }
    }

    fn not_read(&mut self, e: &WordsError, shelf: &dyn Shelf) {
        if e.signed_out() && self.who.is_none() {
            (self.local, self.nobody, self.kept) = (true, true, Kept::SignedOut);
            apply(&mut self.base, &together(std::mem::take(&mut self.wishes).values()), None);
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

    fn changed(&mut self, (by, sent): (u64, Vec<(String, bool)>), list: List, shelf: &dyn Shelf) {
        self.have_list(list.words);
        let did = list.did;
        let (removed, added) = (by_key(&did.removed), by_key(&did.added));
        // Sent for the first time: this is what it did. After a lost answer it says only what was left to do.
        let first = sent.iter().all(|(_, before)| !before);
        let any = |w: &Wish| w.takes.iter().any(|t| matches!(t, Take::Word(_)));
        let mut over = Vec::new();
        for (k, _) in &sent {
            let Some(w) = self.wishes.get(k) else { continue };
            if w.by == by {
                // The server says yes and still has the word: it shows here again, and that is said.
                let stays = self.base.get(k).filter(|_| w.want.is_none() && any(w) && !removed.contains_key(k));
                if let Some(e) = stays {
                    self.news =
                        Some(format!("\u{201c}{}\u{201d} was not removed from your dictionary: it is still in the list on the server.", e.text));
                }
                over.push(k.clone());
            } else if first && w.want.is_none() && !any(w) && !removed.contains_key(k) && !added.contains_key(k) {
                // Added and undone meanwhile, and it was there already: somebody else's.
                over.push(k.clone());
            }
        }
        self.end(&over, shelf);
        if let Some(a) = self.done.iter_mut().find(|a| a.id == by && first) {
            let asked: BTreeSet<&String> = sent.iter().map(|(k, _)| k).collect();
            // What only waited here comes back as it was here, whatever spelling the server had.
            let really = |e: &Entry, did: &Words, own: bool| {
                let there = did.get(&e.key()).filter(|t| !own || t.text == e.text).cloned();
                there.or_else(|| (own || !asked.contains(&e.key())).then(|| e.clone()))
            };
            a.did.removed = a.did.removed.iter().filter_map(|e| really(e, &removed, a.waited.contains(&e.key()))).collect();
            a.did.added = a.did.added.iter().filter_map(|e| really(e, &added, false)).collect();
        }
        self.let_go(shelf);
        self.tidy(shelf);
        if did.left_out > 0 {
            self.full(did.left_out);
        }
    }

    fn not_changed(&mut self, (by, sent): (u64, Vec<(String, bool)>), change: Change, e: &WordsError, shelf: &dyn Shelf) {
        let refused = e.refused();
        for (k, before) in &sent {
            if let Some(w) = self.wishes.get_mut(k) {
                // "No" and "who are you" are clear answers: it wasn't done this time.
                w.sent = *before || !(refused || e.signed_out());
                w.tried |= w.sent && w.by == by;
            }
        }
        if e.signed_out() {
            (self.kept, self.error) = (Kept::SignedOut, Some(e.message.clone()));
            return self.stop(&e.said(), true, shelf);
        }
        if !refused {
            (self.rest, self.error) = (true, Some(e.message.clone()));
            return self.stop(&e.said(), false, shelf);
        }
        self.not_wanted(by, &sent, change, e, shelf);
        self.tidy(shelf);
    }

    /// Refused for good: given up and said, so that it never holds up the others.
    fn not_wanted(&mut self, by: u64, sent: &[(String, bool)], mut change: Change, e: &WordsError, shelf: &dyn Shelf) {
        let mine = |k: &String| self.wishes.get(k).filter(|w| w.by == by);
        if sent.len() > 1 && sent.iter().filter_map(|(k, _)| mine(k)).all(|w| w.want.is_some()) {
            // One of them isn't wanted: each is asked about alone, so the others get in and it is
            // said which one it was.
            return self.wishes.values_mut().filter(|w| w.by == by).for_each(|w| w.alone = true);
        }
        if !sent.iter().all(|(k, _)| mine(k).is_some()) {
            return; // something else is wished meanwhile: what is left of this is asked by itself
        }
        let over: Vec<String> = sent.iter().map(|(k, _)| k.clone()).collect();
        self.end(&over, shelf);
        // An earlier try may have been done all the same: see what is there.
        if sent.iter().any(|(_, before)| *before) {
            (self.read, self.known) = (true, false);
        }
        let new = change.add.pop();
        let old = change.remove.iter().map(text).find(|t| new.as_ref().is_some_and(|n| n.text != *t));
        let what = match (old.or(change.remove.first().map(text)), new) {
            (Some(old), Some(new)) if old != new.text => format!("\u{201c}{old}\u{201d} was not changed to \u{201c}{}\u{201d}.", new.text),
            (_, Some(new)) => {
                self.refused.push(new.text);
                self.refused_why = e.message.clone();
                String::new()
            }
            (Some(old), None) if change.remove.len() == 1 => format!("\u{201c}{old}\u{201d} was not removed from your dictionary."),
            _ => format!("{} words were not removed from your dictionary.", change.remove.len()),
        };
        if !what.is_empty() {
            self.news = Some(format!("{what} {}", e.message));
        }
        let Some(a) = self.done.iter_mut().find(|a| a.id == by) else { return };
        let asked = |e: &Entry| over.contains(&e.key());
        // Not taken out, so a word that waited waits again.
        let add = a.did.removed.iter().filter(|e| asked(e) && a.waited.contains(&e.key())).cloned().collect();
        a.did.removed.retain(|e| !asked(e));
        a.did.added.retain(|e| !asked(e));
        self.done.retain(|a| a.id != by || a.did != Did::default());
        self.refresh();
        self.wish(&Change { remove: vec![], add }, shelf);
    }

    /// Nothing can be sent now: every wish waits, and the person is told once (`quiet` = not about
    /// words to add).
    fn stop(&mut self, why: &str, quiet: bool, shelf: &dyn Shelf) {
        self.tidy(shelf);
        let mut say = false;
        for w in self.wishes.values_mut().filter(|w| !quiet || w.want.is_none()) {
            say |= !std::mem::replace(&mut w.said, true);
        }
        if say {
            let has = |safe: bool, says| if self.wishes.values().any(|w| w.safe() == safe) { says } else { "" };
            let (kept, open) = (
                has(true, " Words you add are kept in this browser until then."),
                has(false, " Keep this page open, so that your change can still be sent."),
            );
            self.waits = format!("{why}{kept}{open}");
            self.news = Some(self.waits.clone());
        }
    }

    fn full(&mut self, left_out: usize) {
        let which = if left_out == 1 { "One word was".to_string() } else { format!("{left_out} words were") };
        self.news = Some(format!("Your dictionary is full ({MAX_WORDS} words). {which} left out. Remove some first."));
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

    /// Adds words picked from [`old_words`]. Each stays in that list until the account has it.
    pub fn add_old(&mut self, words: &[String], shelf: &dyn Shelf) -> Option<u64> {
        let entries: Vec<Entry> = words.iter().map(|w| Entry::new(w)).collect();
        let id = self.add(&entries, shelf);
        self.picked.push((id.unwrap_or_default(), words.to_vec()));
        self.let_go(shelf);
        id
    }

    /// Picked words that the account has now leave the old lists.
    fn let_go(&self, shelf: &dyn Shelf) {
        if self.kept == Kept::Server {
            let there: Vec<String> = self.picked.iter().flat_map(|(_, l)| l).filter(|w| self.base.contains_key(&key(w))).cloned().collect();
            set_old(shelf, &there, &[]);
        }
    }

    fn refresh(&mut self) {
        let mut now = self.base.clone();
        apply(&mut now, &together(self.wishes.values()), None);
        if now != self.shown {
            self.shown = now;
            self.version += 1;
        }
    }
}

fn by_key(words: &[Entry]) -> Words {
    words.iter().map(|e| (e.key(), e.clone())).collect()
}

fn text(take: &Take) -> &str {
    match take {
        Take::Word(w) => w,
        Take::Like(e) => &e.text,
    }
}

/// Writes a list and looks whether it is there: only then may the words be taken out elsewhere.
fn set_list(shelf: &dyn Shelf, name: &str, words: &[String]) -> bool {
    let text = (!words.is_empty()).then(|| words.join("\n"));
    shelf.set(name, text.as_deref()) && shelf.get(name) == text
}

/// Takes words without an owner in, to be compared with the next list that is read. `false`: they
/// could not be kept here, so they must stay where they are.
pub fn set_aside(words: &[String], shelf: &dyn Shelf) -> bool {
    let mut all: Vec<String> = shelf.get(COPY).unwrap_or_default().lines().map(str::to_string).collect();
    let mut have: BTreeSet<String> = all.iter().map(|w| key(w)).collect();
    all.extend(words.iter().map(|w| w.trim()).filter(|w| !w.is_empty() && have.insert(key(w))).map(str::to_string));
    all.is_empty() || set_list(shelf, COPY, &all)
}

fn lines(shelf: &dyn Shelf, name: &str) -> Vec<String> {
    shelf.get(name).unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// The words of [`OLD_LIST`] and [`UNOWNED`], to pick from.
pub fn old_words(shelf: &dyn Shelf) -> Vec<String> {
    let mut have = BTreeSet::new();
    [OLD_LIST, UNOWNED].iter().flat_map(|name| lines(shelf, name)).filter(|w| have.insert(key(w))).collect()
}

/// Takes `words` out of [`old_words`].
pub fn forget_old(words: &[String], shelf: &dyn Shelf) {
    set_old(shelf, words, &[]);
}

/// Undoes [`forget_old`].
pub fn put_back_old(words: &[String], shelf: &dyn Shelf) {
    set_old(shelf, &[], words);
}

/// Takes words out of both lists; what is put in goes to [`UNOWNED`]. `false` = not all of it was kept.
fn set_old(shelf: &dyn Shelf, take: &[String], put: &[String]) -> bool {
    let take: BTreeSet<String> = take.iter().map(|w| key(w)).collect();
    let mut have: BTreeSet<String> = old_words(shelf).iter().map(|w| key(w)).filter(|k| !take.contains(k)).collect();
    [OLD_LIST, UNOWNED].iter().fold(true, |ok, name| {
        let there = lines(shelf, name);
        let mut new: Vec<String> = there.iter().filter(|w| !take.contains(&key(w))).cloned().collect();
        if *name == UNOWNED {
            new.extend(put.iter().filter(|w| have.insert(key(w))).cloned());
        }
        (new == there || set_list(shelf, name, &new)) && ok
    })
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

#[cfg(test)]
#[path = "word_sync_model_tests.rs"]
mod model_tests;
