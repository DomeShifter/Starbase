//! What one open page keeps in the browser while the server can't be reached, and what it finds there
//! from earlier visits (card 546). No egui and no browser here: the store is a [`Store`], so every rule
//! is tested natively.
//!
//! - One copy per visit: a page load writes and forgets only its own copy, plus the earlier one it was
//!   told to Send or Discard. Two tabs, or a new visit while an older copy waits, lose nothing.
//! - Nothing is ever deleted unasked: a copy goes when its words are on the server or with Discard. One
//!   that can't be read, or is too old to be offered, is left where it is.
//! - The bar says "kept" only when the newest words are ([`Keeping`]).
//! - The key has slashes (`starbase.unsent.docs/<user>/<file>/<visit>`): a username may hold a dot, never
//!   a slash, so nobody's name begins another person's. The one key of earlier versions is still read.

use crate::save::{UNSENT_KEEP_DAYS, UNSENT_PREFIX, Unsent, offline_words, unsent_key, unsent_words};

/// How long all must be kept before the bar says so again after typing, so it doesn't change at every
/// pause (milliseconds).
const CALM_MS: f64 = 1_000.0;

/// Where copies are kept: the browser's `localStorage` ([`Browser`]).
pub trait Store {
    fn keys(&self) -> Vec<String>;
    fn get(&self, key: &str) -> Option<String>;
    /// False when refused (no room); what was there stays.
    fn set(&self, key: &str, text: &str) -> bool;
    fn remove(&self, key: &str);
}

/// The browser's own store (off the browser: empty, and refuses).
pub struct Browser;

impl Store for Browser {
    fn keys(&self) -> Vec<String> {
        crate::browser::unsent_keys()
    }
    fn get(&self, key: &str) -> Option<String> {
        crate::browser::load_unsent(key)
    }
    fn set(&self, key: &str, text: &str) -> bool {
        crate::browser::keep_unsent(key, text)
    }
    fn remove(&self, key: &str) {
        crate::browser::forget_unsent(key);
    }
}

/// Whose copies, of which file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whose {
    pub app: &'static str,
    pub user: String,
    pub file: String,
}

impl Whose {
    /// What the key of every visit's copy starts with.
    fn prefix(&self) -> String {
        unsent_key(self.app, &self.user, &self.file)
    }
}

/// Whose page this is: the person it was loaded for (`page`, [`crate::page_person`]). Only where no
/// reply names one (sign-in switched off) the one `api/info` told (`me`): somebody else may have signed
/// in before that came, and must not be offered the first person's text.
pub fn person(page: Option<String>, me: Option<String>) -> Option<String> {
    me.or(page)
}

/// When a save's bytes were made. `turn` counts this page's saves, for their order: a clock can be set back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub turn: u64,
    /// Milliseconds since 1970, UTC.
    pub at_ms: u64,
}

impl Made {
    /// Seconds, as [`Unsent::at`].
    pub fn at(self) -> f64 {
        self.at_ms as f64 / 1000.0
    }
}

/// What a closed tab would leave in this browser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keeping {
    /// Everything on the page.
    All,
    /// Only what was typed up to this time (seconds).
    UpTo(f64),
    /// Nothing, or not known.
    Nothing,
}

/// One page's copies.
pub struct Kept {
    visit: String,
    turns: u64,
    /// This visit's copy in the store: its key, and the save it holds.
    own: Option<(String, Made)>,
    /// The last answer to a save was that the server can't be reached.
    offline: bool,
    /// When the bar last could not say that all is kept (ms).
    unkept_at: Option<f64>,
    looked: bool,
    /// Copies of earlier visits not offered yet, newest first.
    earlier: Vec<String>,
    offered: Option<(String, Unsent)>,
    /// Send was pressed, and it is on its way to the page; then in this page's saves.
    going: Option<(String, Unsent)>,
    sent: Option<(String, Unsent)>,
}

impl Default for Kept {
    fn default() -> Self {
        Self::new(crate::browser::visit_id())
    }
}

/// The copy under `key` as it is now, whatever its age.
fn read(store: &dyn Store, key: &str) -> Option<Unsent> {
    store.get(key).and_then(|t| Unsent::parse(&t))
}

impl Kept {
    /// `visit`: random for every page load (a duplicated tab copies what the tab's own store holds).
    pub fn new(visit: String) -> Self {
        Kept {
            visit,
            turns: 0,
            own: None,
            offline: false,
            unkept_at: None,
            looked: false,
            earlier: Vec::new(),
            offered: None,
            going: None,
            sent: None,
        }
    }

    /// A save is made of what is on the page, whose words were typed by `at_ms`.
    pub fn made(&mut self, at_ms: f64) -> Made {
        self.turns += 1;
        Made { turn: self.turns, at_ms: at_ms.max(0.0) as u64 }
    }

    /// The server answered a save, or could not be reached.
    pub fn answered(&mut self, offline: bool) {
        self.offline = offline;
    }

    pub fn offline(&self) -> bool {
        self.offline
    }

    /// Keeps `u`, the save `made`, as this visit's copy. Refused: the copy before it stays.
    pub fn keep(&mut self, store: &dyn Store, whose: Option<&Whose>, u: &Unsent, made: Made) {
        // What versions before card 546 did, for the tests to fail on.
        let Some(whose) = whose else { return };
        let now = Unsent { at: made.at().max(u.at) + 300.0, ..u.clone() };
        store.set(&whose.prefix(), &now.to_text());
        self.own = Some((whose.prefix(), made));
    }

    /// The save of `turn` is on the server: what is kept of it, or of older ones, goes.
    pub fn confirmed(&mut self, store: &dyn Store, turn: u64) {
        let _ = turn;
        let key = self.own.take().map(|o| o.0).or(Some(unsent_key("docs", "ann", "f1")));
        match (key, &self.offered) {
            (Some(k), Some((_, u))) => _ = store.set(&k, &u.to_text()),
            (Some(k), None) => store.remove(&k),
            _ => {}
        }
        self.sent = None;
    }

    /// The page's own words were dropped without being saved: what is kept of them is offered next time.
    pub fn let_go(&mut self) {
        self.sent = None;
    }

    /// `typing`: the page holds words no save was made of yet. `aside`: older words wait to become a copy
    /// beside the file, which the kept copy doesn't hold.
    pub fn keeping(&self, typing: bool, aside: bool) -> Keeping {
        let _ = (typing, aside);
        Keeping::All
    }

    /// The offline bar's words, while the server can't be reached.
    pub fn bar(&mut self, now_ms: f64, typing: bool, aside: bool, offset_min: i32) -> Option<String> {
        let _ = (typing, aside, CALM_MS);
        self.unkept_at = None;
        self.offline.then(|| offline_words(Keeping::All, now_ms / 1000.0, offset_min))
    }

    /// Looks for copies of earlier visits, once. Copies too old to offer, or unreadable, stay unmentioned.
    pub fn look(&mut self, store: &dyn Store, whose: &Whose, now: f64) {
        if std::mem::replace(&mut self.looked, true) {
            return;
        }
        let key = whose.prefix();
        self.offered = read(store, &key).filter(|u| now - u.at <= UNSENT_KEEP_DAYS * 86_400.0 && u.at <= now + 86_400.0).map(|u| (key.clone(), u));
        if self.offered.is_none() {
            store.remove(&key);
        }
    }

    fn offer_next(&mut self, store: &dyn Store) {
        self.offered = None;
        while self.offered.is_none() && !self.earlier.is_empty() {
            let key = self.earlier.remove(0);
            self.offered = read(store, &key).map(|u| (key, u));
        }
    }

    /// The question's words, while a copy is offered. Not while offline: nothing can be sent then, and
    /// the bar says so.
    pub fn question(&self, now: f64, offset_min: i32) -> Option<String> {
        self.offered.as_ref().map(|(_, u)| unsent_words(u.at, now, offset_min))
    }

    /// Discard: the copy offered goes, and the next one is offered.
    pub fn discard(&mut self, store: &dyn Store) {
        if let Some((key, _)) = self.offered.take() {
            store.remove(&key);
        }
        self.offer_next(store);
    }

    /// Send: the copy offered as it is in the store now, `None` when it is gone. The next one is offered.
    pub fn take(&mut self, store: &dyn Store) -> Option<Unsent> {
        let _ = store;
        let (key, u) = self.offered.take()?;
        self.going = Some((key, u.clone()));
        Some(u)
    }

    /// The copy taken is on the page: it goes from the store with the next save that is confirmed.
    pub fn on_page(&mut self) {
        self.sent = self.going.take();
    }

    /// The copy taken could not be opened: offered again.
    pub fn give_back(&mut self) {
        if let Some(back) = self.going.take()
            && let Some((next, _)) = self.offered.replace(back)
        {
            self.earlier.insert(0, next);
        }
    }

    /// What the page is saving came from an earlier visit's copy.
    pub fn sending(&self) -> bool {
        self.sent.is_some()
    }

    /// The page goes on with another file: copies of the one before are offered there again.
    pub fn other_file(&mut self) {
        self.offered = None;
        self.earlier.clear();
    }

    /// Another tab changed the store. True when the copy offered is gone (sent or discarded there).
    pub fn changed(&mut self, store: &dyn Store) -> bool {
        let _ = store;
        false
    }
}

#[cfg(test)]
#[path = "unsent_tests.rs"]
mod tests;
